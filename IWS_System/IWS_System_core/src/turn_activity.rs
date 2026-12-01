use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use iws_agent_core::control_loop::{TurnControl, TurnObserver};
use iws_ipp_runtime::ports::ObjectFault;
use iws_llm::turns::ToolCall;
use iws_ui_connection::{PermissionMode, UiApplicationError};
use serde_json::{Value, json};
use tokio::sync::oneshot;
use uuid::Uuid;

#[derive(Default)]
pub(crate) struct TurnActivities(Mutex<BTreeMap<String, Arc<TurnActivity>>>);

pub(crate) struct ActiveTurn(pub Arc<TurnActivity>);

impl Drop for ActiveTurn {
    fn drop(&mut self) {
        let mut state = self.0.state.lock().expect("turn activity lock");
        state.active = false;
        state.approval = None;
        for event in &mut state.events {
            if event["status"] == "running" {
                event["status"] = json!("interrupted");
            }
        }
    }
}

impl TurnActivities {
    pub fn begin(
        &self,
        session: &str,
        mode: PermissionMode,
        id: Uuid,
        max_tool_calls: u32, //DeepSeek-V4-flash
        max_rounds: u32,     //DeepSeek-V4-flash
    ) -> Result<ActiveTurn, UiApplicationError> {
        self.begin_with_tool_policy(session, mode, id, max_tool_calls, max_rounds, true)
    }

    pub fn begin_with_tool_policy(
        &self,
        session: &str,
        mode: PermissionMode,
        id: Uuid,
        max_tool_calls: u32,
        max_rounds: u32,
        allow_tool_calls: bool,
    ) -> Result<ActiveTurn, UiApplicationError> {
        //DeepSeek-V4-flash
        let mut turns = self.0.lock().expect("turn registry lock");
        if turns.get(session).is_some_and(|turn| turn.active()) {
            return Err(UiApplicationError::Unavailable);
        }
        if !turns.contains_key(session) && turns.len() >= 32 {
            let oldest = turns
                .iter()
                .filter(|(_, turn)| !turn.active())
                .min_by_key(|(_, turn)| turn.started_at)
                .map(|(session, _)| session.clone());
            turns.remove(&oldest.ok_or(UiApplicationError::Unavailable)?);
        }
        let turn = Arc::new(TurnActivity {
            id,
            control: TurnControl::default(),
            max_tool_calls, //DeepSeek-V4-flash
            max_rounds,     //DeepSeek-V4-flash
            mode,           //DeepSeek-V4-flash
            allow_tool_calls,
            started_at: Instant::now(),
            state: Mutex::new(ActivityState {
                active: true,
                approval: None,
                events: VecDeque::new(),
                rounds: 0,
                tool_calls: 0,
                notes: VecDeque::new(),
            }),
        });
        turns.insert(session.to_owned(), turn.clone());
        Ok(ActiveTurn(turn))
    }

    pub fn cancel(&self, session: &str, id: Uuid) -> Result<(), UiApplicationError> {
        let turn = self
            .get(session)
            .filter(|turn| turn.id == id && turn.active())
            .ok_or(UiApplicationError::NotFound)?;
        turn.control.cancel();
        Ok(())
    }

    fn get(&self, session: &str) -> Option<Arc<TurnActivity>> {
        self.0
            .lock()
            .expect("turn registry lock")
            .get(session)
            .cloned()
    }

    pub fn snapshot(&self, session: &str) -> Value {
        let Some(turn) = self.get(session) else {
            return json!({"active": false, "approval": null, "events": []});
        };
        let state = turn.state.lock().expect("turn activity lock");
        json!({"active": state.active, "turn_id": turn.id.to_string(), "events": state.events,
            "model_round": state.rounds, "max_tool_calls": turn.max_tool_calls, "tool_calls": state.tool_calls,
            "max_rounds": turn.max_rounds, //DeepSeek-V4-flash
            "notes": state.notes, //DeepSeek-V4-flash
            "approval": state.approval.as_ref().map(|approval| &approval.info)})
    }

    /// Bounded, persisted snapshot of the turn for post-run inspection. Mirrors //DeepSeek-V4-flash
    /// the live activity shape so the UI can render it the same way. //DeepSeek-V4-flash
    pub fn diagnostics(&self, session: &str, id: Uuid) -> Value {
        //DeepSeek-V4-flash
        let Some(turn) = self.get(session).filter(|turn| turn.id == id) else {
            //DeepSeek-V4-flash
            return json!({"model_round": 0, "tool_calls": 0, "notes": [], "events": []}); //DeepSeek-V4-flash
        }; //DeepSeek-V4-flash
        let state = turn.state.lock().expect("turn activity lock"); //DeepSeek-V4-flash
        json!({ //DeepSeek-V4-flash
            "turn_id": turn.id.to_string(), //DeepSeek-V4-flash
            "model_round": state.rounds, //DeepSeek-V4-flash
            "max_rounds": turn.max_rounds, //DeepSeek-V4-flash
            "tool_calls": state.tool_calls, //DeepSeek-V4-flash
            "max_tool_calls": turn.max_tool_calls, //DeepSeek-V4-flash
            "notes": state.notes, //DeepSeek-V4-flash
            "events": state.events, //DeepSeek-V4-flash
        }) //DeepSeek-V4-flash
    } //DeepSeek-V4-flash

    pub fn decide(&self, session: &str, id: Uuid, allow: bool) -> Result<(), UiApplicationError> {
        let turn = self.get(session).ok_or(UiApplicationError::NotFound)?;
        let mut state = turn.state.lock().expect("turn activity lock");
        if state
            .approval
            .as_ref()
            .is_none_or(|approval| approval.id != id)
        {
            return Err(UiApplicationError::NotFound);
        }
        state
            .approval
            .take()
            .expect("matched approval")
            .decision
            .send(allow)
            .map_err(|_| UiApplicationError::NotFound)
    }
}

struct Approval {
    id: Uuid,
    info: Value,
    decision: oneshot::Sender<bool>,
}

struct ActivityState {
    active: bool,
    approval: Option<Approval>,
    events: VecDeque<Value>,
    rounds: u32,
    tool_calls: u32,
    notes: VecDeque<Value>,
}

pub(crate) struct TurnActivity {
    id: Uuid,
    pub control: TurnControl,
    max_tool_calls: u32,  //DeepSeek-V4-flash
    max_rounds: u32,      //DeepSeek-V4-flash
    mode: PermissionMode, //DeepSeek-V4-flash
    allow_tool_calls: bool,
    started_at: Instant,
    state: Mutex<ActivityState>,
}

impl TurnActivity {
    fn active(&self) -> bool {
        self.state.lock().expect("turn activity lock").active
    }

    fn add_event(&self, call: &ToolCall, status: &str) {
        let mut state = self.state.lock().expect("turn activity lock");
        if state.events.len() == 12 {
            state.events.pop_front();
        }
        state.events.push_back(
            json!({"id": call.call_id, "tool": call.tool_id, "status": status,
            "input": capability_input(call)}),
        );
    }
}

fn capability_input(call: &ToolCall) -> Option<&str> {
    match call.tool_id.as_str() {
        "arsenal_ocr" => call.arguments["filename"].as_str(),
        "spear_catalog" => call.arguments["catalog"].as_str(),
        _ => None,
    }
}

#[async_trait::async_trait]
impl TurnObserver for TurnActivity {
    fn max_tool_calls(&self) -> Option<u32> {
        Some(self.max_tool_calls)
    }

    fn max_model_rounds(&self) -> Option<u32> {
        //DeepSeek-V4-flash
        Some(self.max_rounds) //DeepSeek-V4-flash
    } //DeepSeek-V4-flash

    fn model_round(&self, round: u32) {
        self.state.lock().expect("turn activity lock").rounds = round;
    }

    fn model_note(&self, round: u32, content: &str) {
        if content.trim().is_empty() {
            return;
        }
        let mut state = self.state.lock().expect("turn activity lock");
        if state.notes.len() == 12 {
            state.notes.pop_front();
        }
        state.notes.push_back(
            json!({"round": round, "text": content.trim().chars().take(512).collect::<String>()}),
        );
    }

    async fn authorize(
        &self,
        call: &ToolCall,
        authority: &str,
        read_only: bool,
    ) -> Result<(), ObjectFault> {
        if !self.allow_tool_calls {
            self.add_event(call, "denied");
            return Err(ObjectFault {
                code: "AGENT_PLAN_ONLY".to_owned(),
            });
        }
        if matches!(self.mode, PermissionMode::AllowAll)
            || matches!(self.mode, PermissionMode::Assisted) && read_only
        {
            return Ok(());
        }
        let id = Uuid::new_v4();
        let (decision, pending) = oneshot::channel();
        self.state.lock().expect("turn activity lock").approval = Some(Approval {
            id,
            info: json!({"id": id.to_string(), "tool": call.tool_id, "authority": authority,
                "input": capability_input(call), "arguments": call.arguments}),
            decision,
        });
        if pending.await == Ok(true) {
            Ok(())
        } else {
            self.add_event(call, "denied");
            Err(ObjectFault {
                code: "AGENT_TOOL_NOT_AUTHORIZED".to_owned(),
            })
        }
    }

    fn started(&self, call: &ToolCall) {
        self.state.lock().expect("turn activity lock").tool_calls += 1;
        self.add_event(call, "running");
    }

    fn finished(&self, call_id: &str, tool_id: &str, result: &Value, failed: bool) {
        let mut state = self.state.lock().expect("turn activity lock");
        if let Some(event) = state
            .events
            .iter_mut()
            .rev()
            .find(|event| event["id"] == call_id)
        {
            event["status"] = json!(if failed { "failed" } else { "completed" });
            if matches!(tool_id, "arsenal_ocr" | "spear_catalog") {
                event["result"] = result.clone();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn assisted_allows_arsenal_read_and_awaits_a_matching_write_decision() {
        let activities = TurnActivities::default();
        let turn = activities
            .begin("first", PermissionMode::Assisted, Uuid::new_v4(), 16, 50) //DeepSeek-V4-flash
            .unwrap();
        let ocr = ToolCall {
            call_id: "read".into(),
            tool_id: "arsenal_ocr".into(),
            arguments: json!({"filename": "scan.png"}),
        };
        turn.0
            .authorize(&ocr, "workspace_read", true)
            .await
            .unwrap();
        assert!(activities.snapshot("first")["approval"].is_null());

        let write = ToolCall {
            call_id: "write".into(),
            tool_id: "create_file".into(),
            arguments: json!({"path": "note.txt", "content": "approved"}),
        };
        let approval = turn.0.authorize(&write, "workspace_write", false);
        tokio::pin!(approval);
        assert!(
            std::future::poll_fn(|context| std::task::Poll::Ready(
                approval.as_mut().poll(context).is_pending()
            ))
            .await
        );
        let snapshot = activities.snapshot("first");
        assert_eq!(snapshot["approval"]["tool"], write.tool_id);
        assert_eq!(snapshot["approval"]["arguments"], write.arguments);
        let id = Uuid::parse_str(snapshot["approval"]["id"].as_str().unwrap()).unwrap();
        assert!(activities.decide("other", id, true).is_err());
        activities.decide("first", id, true).unwrap();
        approval.await.unwrap();
        assert!(activities.decide("first", id, true).is_err());
        assert!(activities.snapshot("first")["approval"].is_null());
    }

    #[tokio::test]
    async fn manual_decision_is_single_use_and_bound_to_its_session() {
        let activities = TurnActivities::default();
        let turn = activities
            .begin("first", PermissionMode::Manual, Uuid::new_v4(), 16, 50) //DeepSeek-V4-flash
            .unwrap();
        let call = ToolCall {
            call_id: "call-1".into(),
            tool_id: "spear_catalog".into(),
            arguments: json!({"catalog": "global"}),
        };
        let approval = turn.0.authorize(&call, "workspace_read", true);
        tokio::pin!(approval);
        assert!(
            std::future::poll_fn(|context| std::task::Poll::Ready(
                approval.as_mut().poll(context).is_pending()
            ))
            .await
        );
        let snapshot = activities.snapshot("first");
        let id = Uuid::parse_str(snapshot["approval"]["id"].as_str().unwrap()).unwrap();
        assert!(activities.decide("other", id, true).is_err());
        activities.decide("first", id, false).unwrap();
        assert!(activities.decide("first", id, true).is_err());
        assert!(approval.await.is_err());
        assert_eq!(
            activities.snapshot("first")["events"][0]["status"],
            "denied"
        );
    }
}
