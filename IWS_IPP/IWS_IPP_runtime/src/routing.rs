use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, Mutex, RwLock, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use iws_ipp::definition::NodeDefinition;
use iws_ipp::flow::FlowMode;
use iws_ipp::topology::{InternalEdge, PortDirection};
use serde_json::Value;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use crate::executor::{ACTIVE_OBJECT_CALL, ExecuteFault, Executor, ExecutorConfig};
use crate::ports::{
    AuditEvent, AuditStage, AuditStore, DispatchFault, OutputDispatcher, PolicyGuard,
    ProcessingObject,
};
use crate::records::{
    DispatchMessage, DispatchReceipt, ExecutionResult, IncidenceId, InputOrigin, InvocationContext,
    InvocationInput,
};

pub struct ChannelBinding {
    pub object: Arc<dyn ProcessingObject>,
    pub policy: Arc<dyn PolicyGuard>,
}

pub struct ServiceCaller {
    node: String,
    channel: String,
}

impl ServiceCaller {
    pub fn new(node: String, channel: String) -> Self { Self { node, channel } }

    pub async fn invoke(&self, target: &RuntimeNode, channel: &str, invocation_id: String, correlation_id: Option<String>, payload: Value) -> Result<ExecutionResult, ExecuteFault> {
        let caller = ACTIVE_OBJECT_CALL.try_with(|active| {
            (active.node == self.node && active.channel == self.channel).then(|| active.clone())
        }).ok().flatten().ok_or(ExecuteFault::Policy(crate::ports::PolicyFault::Denied))?;
        let executor = target.executors.get(channel).ok_or(ExecuteFault::ForeignChannel)?;
        executor.execute_bound_service(InvocationInput {
            context: InvocationContext { node_id: target.node_id.clone(), channel_id: channel.to_owned(), invocation_id,
                correlation_id, source: InputOrigin::External, source_node_id: Some(caller.node.clone()),
                source_channel_id: Some(caller.channel.clone()), edge_id: None },
            payload, expected_digest: None,
        }, caller).await
    }
}

#[derive(Clone, Copy)]
pub struct RoutingLimits {
    pub max_pending: usize,
    pub timeout: Duration,
}

#[derive(Debug, thiserror::Error)]
pub enum ConstructionError {
    #[error("node declaration is invalid or has unresolved construction obligations")]
    InvalidDeclaration,
    #[error("invalid node declaration at {path}: {message}")]
    DeclarationIssue { path: String, message: String },
    #[error("channel Object/policy bindings must exactly match the declared channels")]
    MissingBinding,
    #[error("routing limits must be positive")]
    InvalidLimits,
    #[error("cyclic internal payload routes require a separately supervised deployment")]
    Cycle,
    #[error("Executor construction failed")]
    Executor,
}

#[derive(Clone)]
pub struct RuntimeNode {
    node_id: String,
    executors: Arc<BTreeMap<String, Arc<Executor>>>,
    router: Arc<RouterState>,
}

impl RuntimeNode {
    pub fn bind_local(
        declaration: &str,
        node_id: &str,
        channel_id: &str,
        binding: ChannelBinding,
        audit: Arc<dyn AuditStore>,
        timeout: Duration,
    ) -> Result<Self, ConstructionError> {
        let definition = iws_ipp::validation::validate_json(declaration.as_bytes())
            .map_err(|_| ConstructionError::InvalidDeclaration)?
            .definition;
        if definition.node_id != node_id
            || definition.channels.len() != 1
            || definition.channels[0].channel_id != channel_id
            || definition.internal_topology.as_ref().is_some_and(|topology| !topology.edges.is_empty())
            || !definition.channels[0].ipp_executor.edge_capabilities.upstream_compatible.is_empty()
            || !definition.channels[0].ipp_executor.edge_capabilities.downstream_compatible.is_empty()
        {
            return Err(ConstructionError::InvalidDeclaration);
        }
        Self::build(
            &definition,
            BTreeMap::from([(channel_id.to_owned(), binding)]),
            audit,
            RoutingLimits { max_pending: 1, timeout },
        )
    }

    pub fn build(
        definition: &NodeDefinition,
        mut bindings: BTreeMap<String, ChannelBinding>,
        audit: Arc<dyn AuditStore>,
        limits: RoutingLimits,
    ) -> Result<Self, ConstructionError> {
        if limits.max_pending == 0 || limits.timeout.is_zero() {
            return Err(ConstructionError::InvalidLimits);
        }
        let encoded =
            serde_json::to_vec(definition).map_err(|_| ConstructionError::InvalidDeclaration)?;
        let validated = iws_ipp::validation::validate_json(&encoded).map_err(|issues| {
            issues.into_iter().next().map_or(ConstructionError::InvalidDeclaration, |issue| {
                ConstructionError::DeclarationIssue { path: issue.path, message: issue.message }
            })
        })?;
        if validated
            .obligations
            .iter()
            .any(|obligation| obligation.status != iws_ipp::obligation::ObligationStatus::Satisfied)
        {
            return Err(ConstructionError::InvalidDeclaration);
        }
        if bindings.len() != definition.channels.len()
            || definition
                .channels
                .iter()
                .any(|channel| !bindings.contains_key(&channel.channel_id))
        {
            return Err(ConstructionError::MissingBinding);
        }
        let edges = definition
            .internal_topology
            .as_ref()
            .map(|topology| topology.edges.clone())
            .unwrap_or_default();
        for edge in edges.iter().filter(|edge| edge.mode == FlowMode::Callback) {
            let source = definition
                .channels
                .iter()
                .find(|channel| channel.channel_id == edge.from.channel_id)
                .ok_or(ConstructionError::MissingBinding)?;
            let target = definition
                .channels
                .iter()
                .find(|channel| channel.channel_id == edge.to.channel_id)
                .ok_or(ConstructionError::MissingBinding)?;
            if source.ipp_object.input.template.schema != target.ipp_object.output.template.schema {
                return Err(ConstructionError::InvalidDeclaration);
            }
        }
        validate_acyclic(definition, &edges)?;
        let installed_graph = Arc::new(iws_ipp_incidence::InstalledGraph::bounded(
            &definition.node_id,
            &definition.channels.iter().map(|channel| channel.channel_id.as_str()).collect::<Vec<_>>(),
            &edges.iter().map(|edge| {
                let mode = match edge.mode {
                    FlowMode::Blocking => "blocking",
                    FlowMode::NonBlocking => "non_blocking",
                    FlowMode::Callback => "callback",
                    FlowMode::RequestScoped => "request_scoped",
                };
                (edge.from.channel_id.as_str(), edge.to.channel_id.as_str(), edge.edge_id.as_str(), mode)
            }).collect::<Vec<_>>(),
        ));
        let router = Arc::new(RouterState {
            node_id: definition.node_id.clone(),
            executors: RwLock::new(BTreeMap::new()),
            audit: Arc::clone(&audit),
            capacity: Arc::new(Semaphore::new(limits.max_pending)),
            pending: Mutex::new(HashSet::new()),
            tasks: tokio::sync::Mutex::new(JoinSet::new()),
            background_faults: std::sync::atomic::AtomicU64::new(0),
            limits,
        });
        let mut executors = BTreeMap::new();
        for channel in &definition.channels {
            let binding = bindings
                .remove(&channel.channel_id)
                .ok_or(ConstructionError::MissingBinding)?;
            let dispatcher = Arc::new(RoutingDispatcher {
                router: Arc::clone(&router),
                source_channel: channel.channel_id.clone(),
                routes: edges
                    .iter()
                    .filter(|edge| edge.from.channel_id == channel.channel_id)
                    .cloned()
                    .collect(),
            });
            let executor = Arc::new(
                Executor::new(
                    ExecutorConfig {
                        node_id: definition.node_id.clone(),
                        channel_id: channel.channel_id.clone(),
                        input_schema: channel.ipp_object.input.template.schema.clone(),
                        output_schema: channel.ipp_object.output.template.schema.clone(),
                        checksum_algorithm: channel.ipp_executor.integrity.checksum_algorithm,
                        max_latency: Duration::from_millis(
                            channel.ipp_executor.policy.max_latency_ms,
                        )
                        .min(limits.timeout),
                    },
                    binding.object,
                    binding.policy,
                    Arc::clone(&audit),
                    dispatcher,
                )
                .map_err(|_| ConstructionError::Executor)?
                .with_installed_graph(installed_graph.clone()),
            );
            executors.insert(channel.channel_id.clone(), executor);
        }
        *router
            .executors
            .write()
            .map_err(|_| ConstructionError::Executor)? = executors
            .iter()
            .map(|(id, executor)| (id.clone(), Arc::downgrade(executor)))
            .collect();
        Ok(Self {
            node_id: definition.node_id.clone(),
            executors: Arc::new(executors),
            router,
        })
    }

    pub fn executor(&self, channel: &str) -> Option<Arc<Executor>> {
        self.executors.get(channel).cloned()
    }

    pub fn channel_ids(&self) -> Vec<String> {
        self.executors.keys().cloned().collect()
    }

    pub async fn invoke(
        &self,
        channel: &str,
        invocation_id: String,
        correlation_id: Option<String>,
        payload: Value,
    ) -> Result<ExecutionResult, ExecuteFault> {
        let executor = self
            .executors
            .get(channel)
            .ok_or(ExecuteFault::ForeignChannel)?;
        executor
            .execute(InvocationInput {
                context: InvocationContext {
                    node_id: self.node_id.clone(),
                    channel_id: channel.to_owned(),
                    invocation_id,
                    correlation_id,
                    source: InputOrigin::Local,
                    source_node_id: None,
                    source_channel_id: None,
                    edge_id: None,
                },
                payload,
                expected_digest: None,
            })
            .await
    }

    pub async fn drain(&self) -> Result<(), DispatchFault> {
        loop {
            let mut tasks = {
                let mut queued = self.router.tasks.lock().await;
                std::mem::take(&mut *queued)
            };
            if tasks.is_empty() {
                break;
            }
            while let Some(outcome) = tasks.join_next().await {
                if outcome.is_err() {
                    self.router
                        .background_faults
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            }
        }
        if self
            .router
            .background_faults
            .load(std::sync::atomic::Ordering::Relaxed)
            != 0
        {
            Err(DispatchFault::Unavailable)
        } else {
            Ok(())
        }
    }
}

struct RouterState {
    node_id: String,
    executors: RwLock<BTreeMap<String, Weak<Executor>>>,
    audit: Arc<dyn AuditStore>,
    capacity: Arc<Semaphore>,
    pending: Mutex<HashSet<RouteKey>>,
    tasks: tokio::sync::Mutex<JoinSet<()>>,
    background_faults: std::sync::atomic::AtomicU64,
    limits: RoutingLimits,
}

struct PendingRoute {
    router: Arc<RouterState>,
    key: RouteKey,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct RouteKey {
    incidence: IncidenceId,
    channel_id: String,
    invocation_id: String,
    edge_id: String,
    correlation_id: Option<String>,
}
impl Drop for PendingRoute {
    fn drop(&mut self) {
        if let Ok(mut pending) = self.router.pending.lock() {
            pending.remove(&self.key);
        }
    }
}

struct RoutingDispatcher {
    router: Arc<RouterState>,
    source_channel: String,
    routes: Vec<InternalEdge>,
}

#[async_trait]
impl OutputDispatcher for RoutingDispatcher {
    async fn dispatch(
        &self,
        message: DispatchMessage,
    ) -> Result<Vec<DispatchReceipt>, DispatchFault> {
        if message.context.node_id != self.router.node_id
            || message.context.channel_id != self.source_channel
        {
            return Err(DispatchFault::Rejected);
        }
        let mut receipts = Vec::new();
        for edge in &self.routes {
            if edge.mode == FlowMode::Callback
                && message.context.source == InputOrigin::Internal
                && message.context.edge_id.as_deref() == Some(&edge.edge_id)
                && message.context.source_channel_id.as_deref() == Some(&edge.to.channel_id)
            {
                continue;
            }
            let permit = Arc::clone(&self.router.capacity)
                .try_acquire_owned()
                .map_err(|_| DispatchFault::Rejected)?;
            let key = RouteKey {
                incidence: message.incidence.id(),
                channel_id: message.context.channel_id.clone(),
                invocation_id: message.context.invocation_id.clone(),
                edge_id: edge.edge_id.clone(),
                correlation_id: message.context.correlation_id.clone(),
            };
            if !self
                .router
                .pending
                .lock()
                .map_err(|_| DispatchFault::Unavailable)?
                .insert(key.clone())
            {
                return Err(DispatchFault::Rejected);
            }
            let pending = PendingRoute {
                router: Arc::clone(&self.router),
                key,
            };
            self.router
                .event(&message.context, message.incidence.id(), edge, AuditStage::RouteAccepted) // iws-incidence route audit 2026-12-01-22-16
                .await?;
            if matches!(edge.mode, FlowMode::NonBlocking | FlowMode::Callback) {
                let router = Arc::clone(&self.router);
                let edge = edge.clone();
                let message = message.clone();
                let mut tasks = self.router.tasks.lock().await;
                while let Some(outcome) = tasks.try_join_next() {
                    if outcome.is_err() {
                        self.router
                            .background_faults
                            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                }
                tasks.spawn(async move {
                    let _permit = permit;
                    let _pending = pending;
                    if router.deliver(edge, message).await.is_err() {
                        router
                            .background_faults
                            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                });
            } else {
                self.router.deliver(edge.clone(), message.clone()).await?;
                drop(pending);
                drop(permit);
            }
            receipts.push(DispatchReceipt {
                target_node_id: self.router.node_id.clone(),
                target_channel_id: edge.to.channel_id.clone(),
                edge_id: Some(edge.edge_id.clone()),
                accepted: true,
            });
        }
        Ok(receipts)
    }
}

impl RouterState {
    fn executor(&self, channel: &str) -> Result<Arc<Executor>, DispatchFault> {
        self.executors
            .read()
            .map_err(|_| DispatchFault::Unavailable)?
            .get(channel)
            .and_then(Weak::upgrade)
            .ok_or(DispatchFault::Unavailable)
    }

    async fn deliver(
        &self,
        edge: InternalEdge,
        message: DispatchMessage,
    ) -> Result<(), DispatchFault> {
        let timeout = edge
            .timeout_ms
            .map(Duration::from_millis)
            .unwrap_or(self.limits.timeout)
            .min(self.limits.timeout);
        let context = InvocationContext {
            node_id: self.node_id.clone(),
            channel_id: edge.to.channel_id.clone(),
            invocation_id: format!("{}:{}", message.context.invocation_id, edge.edge_id),
            correlation_id: Some(
                message
                    .context
                    .correlation_id
                    .clone()
                    .unwrap_or_else(|| message.context.invocation_id.clone()),
            ),
            source: InputOrigin::Internal,
            source_node_id: Some(self.node_id.clone()),
            source_channel_id: Some(edge.from.channel_id.clone()),
            edge_id: Some(edge.edge_id.clone()),
        };
        let executor = self.executor(&edge.to.channel_id)?;
        let outcome = tokio::time::timeout(
            timeout,
            executor.execute_continuation(
                InvocationInput {
                    context,
                    payload: message.payload,
                    expected_digest: None,
                },
                message.incidence.clone(),
            ),
        )
        .await;
        let result = match outcome {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => {
                self.event(&message.context, message.incidence.id(), &edge, AuditStage::RouteFailed) // iws-incidence route audit 2026-12-01-22-16
                    .await?;
                return Err(DispatchFault::Rejected);
            }
            Err(_) => {
                self.event(&message.context, message.incidence.id(), &edge, AuditStage::RouteTimedOut) // iws-incidence route audit 2026-12-01-22-16
                    .await?;
                return Err(DispatchFault::Unavailable);
            }
        };
        if edge.mode == FlowMode::Callback {
            let endpoint = edge.return_to.as_ref().ok_or(DispatchFault::Rejected)?;
            let callback = self.executor(&endpoint.channel_id)?;
            let context = InvocationContext {
                node_id: self.node_id.clone(),
                channel_id: endpoint.channel_id.clone(),
                invocation_id: format!(
                    "{}:callback:{}",
                    message.context.invocation_id, edge.edge_id
                ),
                correlation_id: Some(
                    message
                        .context
                        .correlation_id
                        .clone()
                        .unwrap_or_else(|| message.context.invocation_id.clone()),
                ),
                source: InputOrigin::Internal,
                source_node_id: Some(self.node_id.clone()),
                source_channel_id: Some(edge.to.channel_id.clone()),
                edge_id: Some(edge.edge_id.clone()),
            };
            if !matches!(
                tokio::time::timeout(
                    timeout,
                    callback.execute_continuation(
                        InvocationInput {
                            context,
                            payload: result.output,
                            expected_digest: None,
                        },
                        message.incidence.clone(),
                    )
                )
                .await,
                Ok(Ok(_))
            ) {
                self.event(&message.context, message.incidence.id(), &edge, AuditStage::RouteFailed) // iws-incidence route audit 2026-12-01-22-16
                    .await?;
                return Err(DispatchFault::Rejected);
            }
        }
        self.event(&message.context, message.incidence.id(), &edge, AuditStage::RouteCompleted) // iws-incidence route audit 2026-12-01-22-16
            .await
    }

    async fn event(
        &self,
        context: &InvocationContext,
        incidence: IncidenceId, // iws-incidence route audit 2026-12-01-22-16
        edge: &InternalEdge,
        stage: AuditStage,
    ) -> Result<(), DispatchFault> {
        static SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let timestamp_unix_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| DispatchFault::Unavailable)?
            .as_millis() as u64;
        self.audit
            .append(AuditEvent {
                incidence_number: Some(incidence.number()), // iws-incidence route audit 2026-12-01-22-16
                event_id: format!(
                    "route:{timestamp_unix_ms}:{}",
                    SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                ),
                node_id: self.node_id.clone(),
                channel_id: context.channel_id.clone(),
                invocation_id: context.invocation_id.clone(),
                correlation_id: context.correlation_id.clone(),
                origin: "internal-routing".to_owned(),
                source_node_id: Some(self.node_id.clone()),
                source_channel_id: Some(edge.from.channel_id.clone()),
                edge_id: Some(edge.edge_id.clone()),
                stage,
                input_digest: None,
                output_digest: None,
                detail_code: None,
                timestamp_unix_ms,
            })
            .await
            .map_err(|_| DispatchFault::Unavailable)?;
        Ok(())
    }
}

fn validate_acyclic(
    definition: &NodeDefinition,
    edges: &[InternalEdge],
) -> Result<(), ConstructionError> {
    let mut incoming: BTreeMap<_, usize> = definition
        .channels
        .iter()
        .map(|channel| (channel.channel_id.as_str(), 0))
        .collect();
    for edge in edges {
        if edge.from.port != PortDirection::Output || edge.to.port != PortDirection::Input {
            return Err(ConstructionError::InvalidDeclaration);
        }
        *incoming
            .get_mut(edge.to.channel_id.as_str())
            .ok_or(ConstructionError::InvalidDeclaration)? += 1;
    }
    let mut ready: Vec<_> = incoming
        .iter()
        .filter(|(_, degree)| **degree == 0)
        .map(|(channel, _)| *channel)
        .collect();
    let mut visited = 0;
    while let Some(channel) = ready.pop() {
        visited += 1;
        for edge in edges.iter().filter(|edge| edge.from.channel_id == channel) {
            let degree = incoming.get_mut(edge.to.channel_id.as_str()).unwrap();
            *degree -= 1;
            if *degree == 0 {
                ready.push(edge.to.channel_id.as_str());
            }
        }
    }
    if visited != definition.channels.len() {
        Err(ConstructionError::Cycle)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::{AuditFault, AuditReceipt, ObjectFault, PolicyFault};
    use crate::records::ObjectRequest;
    use iws_ipp::topology::Endpoint;
    use serde_json::json;

    #[derive(Default)]
    struct Log(Mutex<Vec<AuditStage>>);
    #[async_trait]
    impl AuditStore for Log {
        async fn append(&self, event: AuditEvent) -> Result<AuditReceipt, AuditFault> {
            let mut log = self.0.lock().unwrap();
            log.push(event.stage);
            Ok(AuditReceipt {
                sequence: log.len() as u64,
                event_digest: "fixture".to_owned(),
                previous_digest: None,
            })
        }
    }
    struct Allow;
    #[async_trait]
    impl PolicyGuard for Allow {
        async fn authorize(&self, _: &InvocationContext) -> Result<(), PolicyFault> {
            Ok(())
        }
    }
    struct Echo(Arc<Mutex<Vec<String>>>);
    #[async_trait]
    impl ProcessingObject for Echo {
        async fn process(&self, request: ObjectRequest) -> Result<Value, ObjectFault> {
            self.0.lock().unwrap().push(request.context.channel_id);
            Ok(request.payload)
        }
    }

    fn definition(mode: FlowMode) -> NodeDefinition {
        let mut definition: NodeDefinition =
            serde_json::from_str(include_str!("../../../examples/ipp.offline.json")).unwrap();
        definition.system_engineering = None;
        let mut source = definition.channels[0].clone();
        source.channel_id = "source".to_owned();
        source.ipp_object.input.template.schema = json!({"type": "object"});
        source.ipp_object.output.template.schema = json!({"type": "object"});
        let mut target = source.clone();
        target.channel_id = "target".to_owned();
        definition.channels = vec![source, target];
        definition.internal_topology = Some(iws_ipp::definition::InternalTopology {
            edges: vec![InternalEdge {
                edge_id: "source-target".to_owned(),
                from: Endpoint {
                    channel_id: "source".to_owned(),
                    port: PortDirection::Output,
                },
                to: Endpoint {
                    channel_id: "target".to_owned(),
                    port: PortDirection::Input,
                },
                mode,
                timeout_ms: Some(1000),
                return_to: (mode == FlowMode::Callback).then(|| Endpoint {
                    channel_id: "source".to_owned(),
                    port: PortDirection::Input,
                }),
            }],
        });
        definition
    }

    #[tokio::test]
    async fn all_four_modes_reenter_target_guards_and_audit_routing() {
        for mode in [
            FlowMode::Blocking,
            FlowMode::NonBlocking,
            FlowMode::Callback,
            FlowMode::RequestScoped,
        ] {
            let log = Arc::new(Log::default());
            let calls = Arc::new(Mutex::new(Vec::new()));
            let bindings = ["source", "target"]
                .into_iter()
                .map(|channel| {
                    (
                        channel.to_owned(),
                        ChannelBinding {
                            object: Arc::new(Echo(Arc::clone(&calls))),
                            policy: Arc::new(Allow),
                        },
                    )
                })
                .collect();
            let node = RuntimeNode::build(
                &definition(mode),
                bindings,
                log.clone(),
                RoutingLimits {
                    max_pending: 8,
                    timeout: Duration::from_secs(2),
                },
            )
            .unwrap();
            let result = node
                .invoke("source", "turn-1".to_owned(), None, json!({"value": 1}))
                .await
                .unwrap();
            assert_eq!(result.dispatch_receipts.len(), 1);
            node.drain().await.unwrap();
            assert_eq!(
                *calls.lock().unwrap(),
                if mode == FlowMode::Callback {
                    vec!["source", "target", "source"]
                } else {
                    vec!["source", "target"]
                }
            );
            let log = log.0.lock().unwrap();
            assert!(
                log.iter()
                    .position(|stage| *stage == AuditStage::PreparedForDispatch)
                    .unwrap()
                    < log
                        .iter()
                        .position(|stage| *stage == AuditStage::RouteAccepted)
                        .unwrap()
            );
            assert!(log.contains(&AuditStage::RouteCompleted));
        }
    }

    struct Controlled {
        started: Arc<tokio::sync::Notify>,
        release: Arc<tokio::sync::Notify>,
    }

    #[async_trait]
    impl ProcessingObject for Controlled {
        async fn process(&self, request: ObjectRequest) -> Result<Value, ObjectFault> {
            if request.payload["wait"] == true {
                self.started.notify_one();
                self.release.notified().await;
            }
            Ok(request.payload)
        }
    }

    #[tokio::test]
    async fn request_scoped_roots_with_reused_ids_complete_independently() {
        let started = Arc::new(tokio::sync::Notify::new());
        let release = Arc::new(tokio::sync::Notify::new());
        let mut bindings = BTreeMap::new();
        bindings.insert(
            "source".to_owned(),
            ChannelBinding {
                object: Arc::new(Echo(Arc::new(Mutex::new(Vec::new())))),
                policy: Arc::new(Allow),
            },
        );
        bindings.insert(
            "target".to_owned(),
            ChannelBinding {
                object: Arc::new(Controlled {
                    started: started.clone(),
                    release: release.clone(),
                }),
                policy: Arc::new(Allow),
            },
        );
        let node = RuntimeNode::build(
            &definition(FlowMode::RequestScoped),
            bindings,
            Arc::new(Log::default()),
            RoutingLimits {
                max_pending: 8,
                timeout: Duration::from_secs(2),
            },
        )
        .unwrap();
        let waiting_node = node.clone();
        let waiting = tokio::spawn(async move {
            waiting_node
                .invoke(
                    "source",
                    "same:turn".to_owned(),
                    Some("same:conversation".to_owned()),
                    json!({"wait": true}),
                )
                .await
        });
        tokio::time::timeout(Duration::from_secs(1), started.notified())
            .await
            .unwrap();
        let fast = tokio::time::timeout(
            Duration::from_secs(1),
            node.invoke(
                "source",
                "same:turn".to_owned(),
                Some("same:conversation".to_owned()),
                json!({"wait": false}),
            ),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(fast.dispatch_receipts.len(), 1);
        assert_eq!(fast.output, json!({"wait": false}));
        assert!(!waiting.is_finished());
        release.notify_one();
        assert_eq!(waiting.await.unwrap().unwrap().output, json!({"wait": true}));
        assert!(node.router.pending.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn input_rejection_never_invokes_or_routes_an_object() {
        let mut definition = definition(FlowMode::RequestScoped);
        definition.channels[0].ipp_object.input.template.schema =
            json!({"type": "object", "required": ["required"]});
        let calls = Arc::new(Mutex::new(Vec::new()));
        let bindings = ["source", "target"]
            .into_iter()
            .map(|channel| {
                (
                    channel.to_owned(),
                    ChannelBinding {
                        object: Arc::new(Echo(Arc::clone(&calls))),
                        policy: Arc::new(Allow),
                    },
                )
            })
            .collect();
        let node = RuntimeNode::build(
            &definition,
            bindings,
            Arc::new(Log::default()),
            RoutingLimits {
                max_pending: 8,
                timeout: Duration::from_secs(2),
            },
        )
        .unwrap();
        assert!(
            node.invoke("source", "invalid".to_owned(), None, json!({}))
                .await
                .is_err()
        );
        assert!(calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn traced_root_separates_installed_graph_from_actual_route_events() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let bindings = ["source", "target"].into_iter().map(|channel| (channel.to_owned(), ChannelBinding {
            object: Arc::new(Echo(calls.clone())), policy: Arc::new(Allow),
        })).collect();
        let definition = definition(FlowMode::RequestScoped);
        let node = RuntimeNode::build(&definition, bindings, Arc::new(Log::default()), RoutingLimits {
            max_pending: 8, timeout: Duration::from_secs(2),
        }).unwrap();
        let (result, snapshot) = node.executor("source").unwrap().execute_traced(InvocationInput {
            context: InvocationContext { node_id: definition.node_id, channel_id: "source".into(), invocation_id: "root".into(),
                correlation_id: None, source: InputOrigin::Local, source_node_id: None, source_channel_id: None, edge_id: None },
            payload: json!({"value": 1}), expected_digest: None,
        }).await;
        assert!(result.is_ok());
        let snapshot = snapshot.unwrap();
        assert_eq!(snapshot.graph.unwrap().routes[0].to, "target");
        assert!(snapshot.events.iter().any(|event| event.channel == "target" && event.from_channel.as_deref() == Some("source")));
    }
}
