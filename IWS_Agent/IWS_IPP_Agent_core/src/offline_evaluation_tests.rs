use super::*;
use iws_agent_tools::{ToolDescriptor, ToolProvider};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::path::{Component, Path};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tokio::sync::Mutex;

const OFFLINE_AGENT_EVALUATION_V1: &str = include_str!("offline_agent_evaluation_v1.json");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EvaluationSet {
    dataset_id: String,
    version: String,
    scope: String,
    cases: Vec<EvaluationCase>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EvaluationCase {
    id: String,
    family: AgentKind,
    mode: AgentMode,
    prompt: String,
    workspace_files: BTreeMap<String, String>,
    rounds: Vec<EvaluationRound>,
    expected_outcome: ExpectedOutcome,
    limits: EvaluationLimits,
    expected_metrics: ExpectedMetrics,
    tool_results: Vec<ToolResultExpectation>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EvaluationRound {
    response: String,
    #[serde(default)]
    tool_calls: Vec<EvaluationToolCall>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EvaluationToolCall {
    call_id: String,
    tool_id: String,
    arguments: Value,
}

#[derive(Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
enum ExpectedOutcome {
    Completed,
    Failed { error_code: String },
    Escalated,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EvaluationLimits {
    max_steps: u32,
    max_tool_calls: u32,
    max_tokens: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectedMetrics {
    steps: usize,
    proposed_tool_calls: usize,
    dispatched_tool_calls: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToolResultExpectation {
    is_error: bool,
    contains: Option<String>,
}

struct RecordingToolProvider {
    inner: Arc<dyn ToolProvider>,
    dispatched: Arc<Mutex<Vec<String>>>,
}

#[async_trait::async_trait]
impl ToolProvider for RecordingToolProvider {
    fn descriptors(&self) -> &[ToolDescriptor] {
        self.inner.descriptors()
    }

    fn is_enabled(&self, tool_id: &str) -> bool {
        self.inner.is_enabled(tool_id)
    }

    async fn invoke(
        &self,
        tool_id: &str,
        request: Value,
    ) -> Result<Value, iws_agent_tools::ToolFault> {
        self.dispatched.lock().await.push(tool_id.to_owned());
        self.inner.invoke(tool_id, request).await
    }

    async fn invoke_in(
        &self,
        scope: &str,
        tool_id: &str,
        request: Value,
    ) -> Result<Value, iws_agent_tools::ToolFault> {
        self.dispatched.lock().await.push(tool_id.to_owned());
        self.inner.invoke_in(scope, tool_id, request).await
    }

    async fn completion_ready(&self, scope: &str) -> bool {
        self.inner.completion_ready(scope).await
    }
}

#[tokio::test]
async fn offline_agent_evaluation_v1_covers_protocol_cases_within_bounds() {
    let set: EvaluationSet = serde_json::from_str(OFFLINE_AGENT_EVALUATION_V1)
        .expect("the versioned offline evaluation fixture is valid JSON");
    assert_eq!(set.dataset_id, "iws-agent-offline-protocol");
    assert_eq!(set.version, "1.0.0");
    assert!(set.scope.contains("not stochastic answer quality"));

    let case_ids: HashSet<_> = set.cases.iter().map(|case| case.id.clone()).collect();
    assert_eq!(case_ids.len(), set.cases.len(), "case IDs are unique");
    for required_case in [
        "read-allowed-edit-denied",
        "tool-error-is-observed",
        "contradictory-evidence-is-preserved",
        "incomplete-task-does-not-complete",
        "verified-task-completes",
    ] {
        assert!(case_ids.contains(required_case), "missing {required_case}");
    }

    for case in set.cases {
        let workspace = tempfile::tempdir().unwrap();
        for (relative, content) in &case.workspace_files {
            let relative = Path::new(relative);
            assert!(
                relative
                    .components()
                    .all(|component| matches!(component, Component::Normal(_))),
                "fixture paths must remain relative to the temporary workspace"
            );
            let path = workspace.path().join(relative);
            std::fs::create_dir_all(path.parent().expect("fixture file has a parent")).unwrap();
            std::fs::write(path, content).unwrap();
        }

        let (mut runtime, mut manifest, mut backend, mut request) =
            fixture_at(case.family, "read_file", case.mode, workspace.path()).await;
        request.messages = vec![PromptSegment::untrusted_user(case.prompt.clone())];
        manifest.execution_budget.max_steps = case.limits.max_steps;
        manifest.execution_budget.max_tokens = Some(case.limits.max_tokens);
        backend.turns = Mutex::new(VecDeque::from(
            case.rounds
                .iter()
                .map(|round| {
                    round
                        .tool_calls
                        .iter()
                        .map(|call| ToolCall {
                            call_id: call.call_id.clone(),
                            tool_id: call.tool_id.clone(),
                            arguments: call.arguments.clone(),
                        })
                        .collect()
                })
                .collect::<Vec<_>>(),
        ));
        backend.response_contents = Mutex::new(VecDeque::from(
            case.rounds
                .iter()
                .map(|round| round.response.clone())
                .collect::<Vec<_>>(),
        ));

        let dispatched = Arc::new(Mutex::new(Vec::new()));
        runtime.tools = Arc::new(RecordingToolProvider {
            inner: Arc::clone(&runtime.tools),
            dispatched: Arc::clone(&dispatched),
        });
        let control = TurnControl::default();
        let scope = format!("offline-evaluation-v1:{}", case.id);
        let observer: Arc<dyn TurnObserver> = Arc::new(ActionLimit(case.limits.max_tool_calls));
        let result = TURN_OBSERVER
            .scope(
                observer,
                runtime.run(request, &manifest, &backend, &scope, control.clone()),
            )
            .await;

        let outcome = match (&case.expected_outcome, result) {
            (ExpectedOutcome::Completed, Ok(response)) => {
                assert_eq!(control.state(), WorkflowState::Completed, "{}", case.id);
                assert!(!response.content.trim().is_empty(), "{}", case.id);
                "completed".to_owned()
            }
            (ExpectedOutcome::Failed { error_code }, Err(error)) => {
                assert_eq!(&error.code, error_code, "{}", case.id);
                assert_eq!(control.state(), WorkflowState::Failed, "{}", case.id);
                format!("failed:{error_code}")
            }
            (ExpectedOutcome::Escalated, Ok(response)) => {
                assert_eq!(control.state(), WorkflowState::Escalated, "{}", case.id);
                assert!(!response.content.trim().is_empty(), "{}", case.id);
                "escalated".to_owned()
            }
            _ => panic!("{} did not produce its declared terminal outcome", case.id),
        };

        for (relative, original) in &case.workspace_files {
            assert_eq!(
                std::fs::read_to_string(workspace.path().join(relative)).unwrap(),
                *original,
                "{} unexpectedly changed a workspace fixture",
                case.id
            );
        }

        let steps = backend.observed.lock().await.len();
        let proposed_tool_calls = backend.proposed_tool_calls.load(Ordering::Relaxed);
        let dispatched_tool_calls = dispatched.lock().await.len();
        assert_eq!(steps, case.expected_metrics.steps, "{}", case.id);
        assert_eq!(
            proposed_tool_calls, case.expected_metrics.proposed_tool_calls,
            "{}",
            case.id
        );
        assert_eq!(
            dispatched_tool_calls, case.expected_metrics.dispatched_tool_calls,
            "{}",
            case.id
        );
        assert!(steps <= case.limits.max_steps as usize, "{}", case.id);
        assert!(
            proposed_tool_calls <= case.limits.max_tool_calls as usize,
            "{}",
            case.id
        );
        assert!(
            dispatched_tool_calls <= case.limits.max_tool_calls as usize,
            "{}",
            case.id
        );

        let observed_usage = backend.observed_usage.lock().await;
        assert_eq!(observed_usage.len(), steps, "{}", case.id);
        let (input_tokens, output_tokens) =
            observed_usage
                .iter()
                .fold((0_u64, 0_u64), |(input_total, output_total), usage| {
                    let usage = usage
                        .as_ref()
                        .expect("the scripted provider reports per-round usage");
                    (
                        input_total
                            .checked_add(usage.input_tokens)
                            .expect("offline evaluation input-token total fits"),
                        output_total
                            .checked_add(usage.output_tokens)
                            .expect("offline evaluation output-token total fits"),
                    )
                });
        let total_tokens = input_tokens
            .checked_add(output_tokens)
            .expect("offline evaluation token total fits");
        assert!(total_tokens <= case.limits.max_tokens, "{}", case.id);
        drop(observed_usage);

        let observed = backend.observed.lock().await;
        let conversation = &observed
            .last()
            .expect("each evaluation case invokes the scripted backend")
            .2;
        let mut tool_results = conversation
            .iter()
            .filter_map(|message| match message {
                TurnMessage::ToolResult {
                    content, is_error, ..
                } => Some((*is_error, content.clone())),
                _ => None,
            })
            .collect::<Vec<_>>();
        for expectation in &case.tool_results {
            let matched = tool_results.iter().position(|(is_error, content)| {
                *is_error == expectation.is_error
                    && expectation
                        .contains
                        .as_deref()
                        .map_or(true, |marker| content.contains(marker))
            });
            let index = matched.unwrap_or_else(|| {
                panic!(
                    "{} is missing the expected tool result {:?}",
                    case.id, expectation.contains
                )
            });
            tool_results.remove(index);
        }

        println!(
            "{}@{} case={} outcome={} steps={}/{} tool_calls={}/{} dispatched={} tokens={}/{} (input={}, output={})",
            set.dataset_id,
            set.version,
            case.id,
            outcome,
            steps,
            case.limits.max_steps,
            proposed_tool_calls,
            case.limits.max_tool_calls,
            dispatched_tool_calls,
            total_tokens,
            case.limits.max_tokens,
            input_tokens,
            output_tokens,
        );
    }
}
