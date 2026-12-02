use std::collections::{BTreeMap, HashMap, VecDeque}; // iws-ipp retain bounded terminal route outcomes 2026-12-02-18-53
use std::sync::{Arc, Mutex, RwLock, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use iws_ipp::definition::NodeDefinition;
use iws_ipp::flow::FlowMode;
use iws_ipp::topology::{InternalEdge, PortDirection};
use serde_json::Value;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use crate::authorization::IncidencePin; // iws-ipp retain grant authority through asynchronous route settlement 2026-12-02-15-41
use crate::executor::{ACTIVE_OBJECT_CALL, ExecuteFault, Executor, ExecutorConfig};
use crate::ports::{
    AuditEvent, AuditStage, AuditStore, DispatchFault, OutputDispatcher, PolicyFault, PolicyGuard, // iws-ipp map pin failures at route admission 2026-12-02-15-41
    ProcessingObject,
};
use crate::records::{
    AttemptIdentity, BindingVersion, DispatchMessage, DispatchReceipt, ExecutionResult, // iws-ipp use typed per-route attempt and binding identity 2026-12-02-17-44
    FlowIdentity, IncidenceId, InputOrigin, InvocationContext, InvocationInput, RequestKey, // iws-ipp keep the full request contract in runtime state 2026-12-02-17-44
    RouteReturnIdentity, // iws-ipp retain trusted return identity until route settlement 2026-12-02-17-44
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
    #[error("blocking flow mode is not supported by this runtime")] // iws-ipp reject executor-scoped waits this async runtime cannot provide 2026-12-02-06-52
    UnsupportedBlockingFlowMode, // iws-ipp expose unsupported blocking semantics during construction 2026-12-02-06-52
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
        if edges.iter().any(|edge| edge.mode == FlowMode::Blocking) { // iws-ipp reject executor-scoped waits before installing routes 2026-12-02-06-52
            return Err(ConstructionError::UnsupportedBlockingFlowMode); // iws-ipp fail closed instead of treating blocking as request scoped 2026-12-02-06-52
        } // iws-ipp finish explicit blocking-mode construction gate 2026-12-02-06-52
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
            pending: Mutex::new(RouteAttemptLedger::new(limits.max_pending)), // iws-ipp bound active attempts and terminal tombstones 2026-12-02-18-53
            next_attempt_id: Mutex::new(1), // iws-ipp allocate a unique attempt within this router 2026-12-02-17-41
            tasks: tokio::sync::Mutex::new(JoinSet::new()),
            audit_tasks: Mutex::new(Vec::new()), // iws-ipp retain asynchronously persisted drop outcomes 2026-12-02-18-53
            background_faults: std::sync::atomic::AtomicU64::new(0),
            limits,
        });
        let mut executors = BTreeMap::new();
        for channel in &definition.channels {
            let binding = bindings
                .remove(&channel.channel_id)
                .ok_or(ConstructionError::MissingBinding)?;
            let route_policy = Arc::clone(&binding.policy); // iws-ipp pin each route with its source Executor policy 2026-12-02-15-41
            let dispatcher = Arc::new(RoutingDispatcher {
                router: Arc::clone(&router),
                source_channel: channel.channel_id.clone(),
                policy: route_policy, // iws-ipp keep grant lifecycle bound to the dispatching channel 2026-12-02-15-41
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
            let audit_tasks = { // iws-ipp take ownership of pending cancellation audit writes 2026-12-02-18-53
                let mut queued = self.router.audit_tasks.lock().map_err(|_| DispatchFault::Unavailable)?; // iws-ipp surface poisoned audit-task ownership 2026-12-02-18-53
                std::mem::take(&mut *queued) // iws-ipp keep all spawned audit writes joinable 2026-12-02-18-53
            }; // iws-ipp finish audit-task collection 2026-12-02-18-53
            if tasks.is_empty() && audit_tasks.is_empty() { // iws-ipp drain both route and cancellation audit work 2026-12-02-18-53
                break;
            }
            while let Some(outcome) = tasks.join_next().await {
                if outcome.is_err() {
                    self.router.note_background_fault(); // iws-ipp expose supervised route task failure 2026-12-02-18-53
                }
            }
            for task in audit_tasks { // iws-ipp join terminal audit tasks before declaring drain complete 2026-12-02-18-53
                if task.await.is_err() { // iws-ipp detect an aborted or panicked audit writer task 2026-12-02-18-53
                    self.router.note_background_fault(); // iws-ipp report missing audit through the drain result 2026-12-02-18-53
                } // iws-ipp finish audit task join check 2026-12-02-18-53
            } // iws-ipp finish cancellation-audit drain 2026-12-02-18-53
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

#[derive(Clone, Copy, Debug, Eq, PartialEq)] // iws-ipp represent each route attempt's one terminal outcome 2026-12-02-18-53
enum RouteAttemptState { // iws-ipp distinguish live attempts from settled outcomes 2026-12-02-18-53
    Pending, // iws-ipp allow one active settlement for this attempt 2026-12-02-18-53
    Completed, // iws-ipp retain successful local completion evidence 2026-12-02-18-53
    Failed, // iws-ipp retain known local failure evidence 2026-12-02-18-53
    TimedOut, // iws-ipp distinguish deadline expiry from other failures 2026-12-02-18-53
    Cancelled, // iws-ipp distinguish local future cancellation from success 2026-12-02-18-53
} // iws-ipp finish route attempt state definitions 2026-12-02-18-53

impl RouteAttemptState { // iws-ipp map terminal state to its append-only route event 2026-12-02-18-53
    fn is_terminal(self) -> bool { // iws-ipp identify states that cannot be resumed 2026-12-02-18-53
        self != Self::Pending // iws-ipp keep pending as the sole nonterminal state 2026-12-02-18-53
    } // iws-ipp finish terminal-state predicate 2026-12-02-18-53

    fn audit_stage(self) -> AuditStage { // iws-ipp associate terminal outcomes with explicit audit stages 2026-12-02-18-53
        match self { // iws-ipp select the stable route outcome stage 2026-12-02-18-53
            Self::Pending => AuditStage::RouteAccepted, // iws-ipp retain acceptance as the pre-settlement stage 2026-12-02-18-53
            Self::Completed => AuditStage::RouteCompleted, // iws-ipp audit successful route settlement 2026-12-02-18-53
            Self::Failed => AuditStage::RouteFailed, // iws-ipp audit failed route settlement 2026-12-02-18-53
            Self::TimedOut => AuditStage::RouteTimedOut, // iws-ipp audit deadline settlement 2026-12-02-18-53
            Self::Cancelled => AuditStage::RouteCancelled, // iws-ipp audit cancellation-on-drop settlement 2026-12-02-18-53
        } // iws-ipp finish outcome-to-stage mapping 2026-12-02-18-53
    } // iws-ipp finish route audit-stage mapping 2026-12-02-18-53
} // iws-ipp finish route attempt state helpers 2026-12-02-18-53

#[derive(Clone, Copy, Debug, Eq, PartialEq)] // iws-ipp classify invalid state transitions without changing state 2026-12-02-18-53
enum RouteStateError { // iws-ipp distinguish duplicate, stale, and saturated attempt registration 2026-12-02-18-53
    AlreadyRegistered, // iws-ipp reject a reused live or retained attempt identity 2026-12-02-18-53
    AlreadySettled, // iws-ipp reject duplicate or late terminal events 2026-12-02-18-53
    UnknownAttempt, // iws-ipp reject foreign attempts without touching another waiter 2026-12-02-18-53
    CapacityExceeded, // iws-ipp bound pending attempt records independently of tombstones 2026-12-02-18-53
    InvalidTerminal, // iws-ipp reject any attempted transition back to pending 2026-12-02-18-53
} // iws-ipp finish route transition errors 2026-12-02-18-53

struct RouteAttemptLedger { // iws-ipp own pending and bounded terminal attempt states 2026-12-02-18-53
    states: HashMap<RouteReturnIdentity, RouteAttemptState>, // iws-ipp retain active attempts and recent terminal tombstones 2026-12-02-18-53
    terminal_order: VecDeque<RouteReturnIdentity>, // iws-ipp bound duplicate-detection history 2026-12-02-18-53
    terminal_limit: usize, // iws-ipp cap retained terminal identities to route capacity 2026-12-02-18-53
} // iws-ipp finish attempt ledger state 2026-12-02-18-53

impl RouteAttemptLedger { // iws-ipp enforce one transition from pending to terminal 2026-12-02-18-53
    fn new(terminal_limit: usize) -> Self { // iws-ipp size terminal history from validated route capacity 2026-12-02-18-53
        Self { // iws-ipp initialize an empty bounded settlement ledger 2026-12-02-18-53
            states: HashMap::new(), // iws-ipp begin with no admitted attempts 2026-12-02-18-53
            terminal_order: VecDeque::new(), // iws-ipp retain no unused terminal history 2026-12-02-18-53
            terminal_limit: terminal_limit.max(1), // iws-ipp keep at least the latest terminal identity 2026-12-02-18-53
        } // iws-ipp finish bounded ledger initialization 2026-12-02-18-53
    } // iws-ipp finish attempt ledger constructor 2026-12-02-18-53

    fn register(&mut self, key: RouteReturnIdentity) -> Result<(), RouteStateError> { // iws-ipp publish one unique pending attempt 2026-12-02-18-53
        if self.states.contains_key(&key) { // iws-ipp reject duplicate active or retained identities 2026-12-02-18-53
            return Err(RouteStateError::AlreadyRegistered); // iws-ipp preserve the existing attempt without replacement 2026-12-02-18-53
        } // iws-ipp finish duplicate registration check 2026-12-02-18-53
        if self.pending_count() >= self.terminal_limit { // iws-ipp keep active records within the configured bound 2026-12-02-18-53
            return Err(RouteStateError::CapacityExceeded); // iws-ipp reject rather than queue unbounded work 2026-12-02-18-53
        } // iws-ipp finish active capacity check 2026-12-02-18-53
        self.states.insert(key, RouteAttemptState::Pending); // iws-ipp admit only a nonterminal attempt state 2026-12-02-18-53
        Ok(()) // iws-ipp acknowledge local pending registration 2026-12-02-18-53
    } // iws-ipp finish route attempt registration 2026-12-02-18-53

    fn settle( // iws-ipp atomically accept at most one terminal state 2026-12-02-18-53
        &mut self, // iws-ipp mutate only this router-owned ledger 2026-12-02-18-53
        key: &RouteReturnIdentity, // iws-ipp require the exact saved attempt identity 2026-12-02-18-53
        terminal: RouteAttemptState, // iws-ipp receive one proposed terminal result 2026-12-02-18-53
    ) -> Result<(), RouteStateError> { // iws-ipp reject foreign and repeated returns explicitly 2026-12-02-18-53
        if !terminal.is_terminal() { // iws-ipp forbid transitions back to pending 2026-12-02-18-53
            return Err(RouteStateError::InvalidTerminal); // iws-ipp fail closed on invalid transition shape 2026-12-02-18-53
        } // iws-ipp finish terminal-value check 2026-12-02-18-53
        match self.states.get(key) { // iws-ipp inspect only the exact attempt record 2026-12-02-18-53
            Some(RouteAttemptState::Pending) => {} // iws-ipp allow the first terminal transition 2026-12-02-18-53
            Some(_) => return Err(RouteStateError::AlreadySettled), // iws-ipp reject duplicate or late terminal events 2026-12-02-18-53
            None => return Err(RouteStateError::UnknownAttempt), // iws-ipp reject foreign events without selecting by correlation 2026-12-02-18-53
        } // iws-ipp finish pending-attempt ownership check 2026-12-02-18-53
        self.states.insert(key.clone(), terminal); // iws-ipp commit one terminal state under the ledger lock 2026-12-02-18-53
        self.terminal_order.push_back(key.clone()); // iws-ipp remember the identity for bounded duplicate detection 2026-12-02-18-53
        while self.terminal_order.len() > self.terminal_limit { // iws-ipp bound retained terminal identities 2026-12-02-18-53
            if let Some(expired) = self.terminal_order.pop_front() { // iws-ipp evict the oldest terminal tombstone 2026-12-02-18-53
                self.states.remove(&expired); // iws-ipp retain no expired terminal capacity 2026-12-02-18-53
            } // iws-ipp finish oldest terminal eviction 2026-12-02-18-53
        } // iws-ipp finish terminal-history bound 2026-12-02-18-53
        Ok(()) // iws-ipp acknowledge exactly one accepted transition 2026-12-02-18-53
    } // iws-ipp finish atomic settlement transition 2026-12-02-18-53

    #[cfg(test)] // iws-ipp compile only the local state inspection helper in tests 2026-12-02-18-53
    fn state(&self, key: &RouteReturnIdentity) -> Option<RouteAttemptState> { // iws-ipp expose bounded state for local verification 2026-12-02-18-53
        self.states.get(key).copied() // iws-ipp return no authority or state for unknown identities 2026-12-02-18-53
    } // iws-ipp finish exact attempt state lookup 2026-12-02-18-53

    fn pending_count(&self) -> usize { // iws-ipp count only active records against route capacity 2026-12-02-18-53
        self.states.values().filter(|state| **state == RouteAttemptState::Pending).count() // iws-ipp exclude bounded terminal tombstones 2026-12-02-18-53
    } // iws-ipp finish active attempt count 2026-12-02-18-53

    #[cfg(test)] // iws-ipp preserve existing tests' active-pending view 2026-12-02-18-53
    fn len(&self) -> usize { // iws-ipp preserve existing tests' active-pending view 2026-12-02-18-53
        self.pending_count() // iws-ipp report active requests, not terminal history 2026-12-02-18-53
    } // iws-ipp finish active ledger length 2026-12-02-18-53

    #[cfg(test)] // iws-ipp preserve existing tests' settled-pending view 2026-12-02-18-53
    fn is_empty(&self) -> bool { // iws-ipp preserve existing tests' settled-pending view 2026-12-02-18-53
        self.pending_count() == 0 // iws-ipp ignore retained terminal tombstones 2026-12-02-18-53
    } // iws-ipp finish active ledger emptiness check 2026-12-02-18-53

    #[cfg(test)] // iws-ipp enumerate only active identities in test fixtures 2026-12-02-18-53
    fn iter(&self) -> impl Iterator<Item = &RouteReturnIdentity> { // iws-ipp expose only active routes to local assertions 2026-12-02-18-53
        self.states.iter().filter_map(|(key, state)| (*state == RouteAttemptState::Pending).then_some(key)) // iws-ipp keep terminal tombstones out of pending-route enumeration 2026-12-02-18-53
    } // iws-ipp finish active route iterator 2026-12-02-18-53
} // iws-ipp finish bounded attempt state machine 2026-12-02-18-53

struct RouterState {
    node_id: String,
    executors: RwLock<BTreeMap<String, Weak<Executor>>>,
    audit: Arc<dyn AuditStore>,
    capacity: Arc<Semaphore>,
    pending: Mutex<RouteAttemptLedger>, // iws-ipp track one terminal outcome per full attempt identity 2026-12-02-18-53
    next_attempt_id: Mutex<u64>, // iws-ipp separate retries of one stable operation without wrapping 2026-12-02-17-41
    tasks: tokio::sync::Mutex<JoinSet<()>>,
    audit_tasks: Mutex<Vec<tokio::task::JoinHandle<()>>>, // iws-ipp retain cancellation audit tasks until drain 2026-12-02-18-53
    background_faults: std::sync::atomic::AtomicU64,
    limits: RoutingLimits,
}

struct PendingRoute {
    router: Arc<RouterState>,
    key: RouteReturnIdentity, // iws-ipp retain request, branch, attempt, and binding identity until settlement 2026-12-02-17-41
    context: InvocationContext, // iws-ipp retain bounded source identity for terminal audit 2026-12-02-18-53
    incidence: IncidenceId, // iws-ipp bind terminal evidence to the admitted root 2026-12-02-18-53
    edge: InternalEdge, // iws-ipp retain the exact installed route for terminal evidence 2026-12-02-18-53
    deadline: tokio::time::Instant, // iws-ipp select timeout over completions at or after expiry 2026-12-02-18-53
    settled: bool, // iws-ipp prevent drop cleanup from replacing a terminal outcome 2026-12-02-18-53
    _incidence_pin: Option<IncidencePin>, // iws-ipp hold grant authority until this route settles 2026-12-02-15-41
}

impl PendingRoute { // iws-ipp commit terminal state before recording its append-only audit event 2026-12-02-18-53
    fn settle_state( // iws-ipp perform one synchronous local terminal transition 2026-12-02-18-53
        &mut self, // iws-ipp retain drop ownership until transition succeeds 2026-12-02-18-53
        proposed: RouteAttemptState, // iws-ipp accept the observed terminal outcome 2026-12-02-18-53
    ) -> Result<RouteAttemptState, DispatchFault> { // iws-ipp return the deadline-winning outcome 2026-12-02-18-53
        let mut ledger = self.router.pending.lock().map_err(|_| DispatchFault::Unavailable)?; // iws-ipp serialize the expiry check with terminal commit 2026-12-02-18-53
        let terminal = if tokio::time::Instant::now() >= self.deadline { // iws-ipp make expiry win at the exact boundary while holding the ledger 2026-12-02-18-53
            RouteAttemptState::TimedOut // iws-ipp reject completions committed at or after expiry 2026-12-02-18-53
        } else { // iws-ipp retain a terminal result committed before expiry 2026-12-02-18-53
            proposed // iws-ipp preserve completed, failed, or cancelled state 2026-12-02-18-53
        }; // iws-ipp finish deadline race selection 2026-12-02-18-53
        ledger // iws-ipp settle through the owning RouterState's locked ledger 2026-12-02-18-53
            .settle(&self.key, terminal) // iws-ipp require the exact pending attempt identity 2026-12-02-18-53
            .map_err(|_| DispatchFault::Rejected)?; // iws-ipp reject duplicate, late, and foreign transitions 2026-12-02-18-53
        self.settled = true; // iws-ipp stop Drop from recording a second terminal outcome 2026-12-02-18-53
        Ok(terminal) // iws-ipp return the state selected by the local deadline 2026-12-02-18-53
    } // iws-ipp finish local terminal transition 2026-12-02-18-53

    async fn finish(&mut self, proposed: RouteAttemptState) -> Result<RouteAttemptState, DispatchFault> { // iws-ipp persist one outcome after committing its local state 2026-12-02-18-53
        let terminal = self.settle_state(proposed)?; // iws-ipp make duplicate settlement impossible before awaiting storage 2026-12-02-18-53
        self.router // iws-ipp append evidence through the owning audit store 2026-12-02-18-53
            .event(&self.context, self.incidence, &self.edge, terminal.audit_stage()) // iws-ipp identify the exact route outcome 2026-12-02-18-53
            .await?; // iws-ipp surface missing terminal audit instead of success-shaped fallback 2026-12-02-18-53
        Ok(terminal) // iws-ipp return the persisted local settlement 2026-12-02-18-53
    } // iws-ipp finish audited route settlement 2026-12-02-18-53
} // iws-ipp finish pending-route settlement guard 2026-12-02-18-53

impl Drop for PendingRoute {
    fn drop(&mut self) {
        if self.settled { // iws-ipp retain a previously committed terminal state 2026-12-02-18-53
            return; // iws-ipp prevent duplicate terminal cleanup 2026-12-02-18-53
        } // iws-ipp finish settled-drop guard 2026-12-02-18-53
        match self.settle_state(RouteAttemptState::Cancelled) { // iws-ipp turn future drop into one local terminal state 2026-12-02-18-53
            Ok(terminal) => self.router.schedule_event( // iws-ipp persist cancellation or deadline evidence asynchronously 2026-12-02-18-53
                self.context.clone(), // iws-ipp retain only bounded source metadata for audit 2026-12-02-18-53
                self.incidence, // iws-ipp preserve the admitted flow identity 2026-12-02-18-53
                self.edge.clone(), // iws-ipp bind evidence to the selected edge 2026-12-02-18-53
                terminal.audit_stage(), // iws-ipp choose timeout when expiry won, otherwise cancellation 2026-12-02-18-53
            ), // iws-ipp finish cancellation audit scheduling 2026-12-02-18-53
            Err(_) => self.router.note_background_fault(), // iws-ipp expose a missed terminal transition to drain 2026-12-02-18-53
        }
    }
}

struct RoutingDispatcher {
    router: Arc<RouterState>,
    source_channel: String,
    policy: Arc<dyn PolicyGuard>, // iws-ipp retain the source policy for route lifetime checks 2026-12-02-15-41
    routes: Vec<InternalEdge>,
}

fn is_callback_reentry(edge: &InternalEdge, context: &InvocationContext) -> bool { // iws-ipp identify the callback edge returning through its guarded source 2026-12-02-17-44
    edge.mode == FlowMode::Callback // iws-ipp restrict callback suppression to declared callback routes 2026-12-02-17-44
        && context.source == InputOrigin::Internal // iws-ipp require an internal callback invocation 2026-12-02-17-44
        && context.edge_id.as_deref() == Some(edge.edge_id.as_str()) // iws-ipp match the exact callback edge identity 2026-12-02-17-44
        && context.source_channel_id.as_deref() == Some(edge.to.channel_id.as_str()) // iws-ipp match the callback target channel 2026-12-02-17-44
} // iws-ipp finish guarded callback re-entry detection 2026-12-02-17-44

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
        if message.routing.incidence_id != message.incidence.id() { // iws-ipp reject a foreign peer header against the saved admission 2026-12-02-05-05
            return Err(DispatchFault::Rejected); // iws-ipp prevent unbound outflow from reaching any route 2026-12-02-05-05
        } // iws-ipp finish saved-admission comparison 2026-12-02-05-05
        let mut receipts = Vec::new();
        let route_count = self.routes.iter().filter(|edge| !is_callback_reentry(edge, &message.context)).count(); // iws-ipp determine actual fan-out without counting a returning callback 2026-12-02-17-44
        let is_fan_out = route_count > 1; // iws-ipp create child branches only for delegated fan-out 2026-12-02-17-44
        for edge in &self.routes {
            if is_callback_reentry(edge, &message.context) { // iws-ipp avoid dispatching a callback back onto its same route 2026-12-02-17-44
                continue;
            }
            let route_timeout = edge.timeout_ms.map(Duration::from_millis).unwrap_or(self.router.limits.timeout).min(self.router.limits.timeout); // iws-ipp cap each attempt by its declared and runtime timeout 2026-12-02-18-53
            let route_deadline = tokio::time::Instant::now().checked_add(route_timeout).ok_or(DispatchFault::Unavailable)?; // iws-ipp establish one monotonic attempt deadline before admission work 2026-12-02-18-53
            let deadline = if edge.mode == FlowMode::RequestScoped { // iws-ipp let the stricter admitted request deadline win 2026-12-02-18-53
                route_deadline.min(message.deadline) // iws-ipp preserve the source Executor's existing budget 2026-12-02-18-53
            } else { // iws-ipp keep detached routes independent of source wait completion 2026-12-02-18-53
                route_deadline // iws-ipp retain their existing bounded background lifetime 2026-12-02-18-53
            }; // iws-ipp finish attempt deadline selection 2026-12-02-18-53
            let target_branch = if is_fan_out { // iws-ipp fork the current branch only when this invocation fans out 2026-12-02-17-44
                message.flow.branch.child(edge.edge_id.clone()).map_err(|_| DispatchFault::Rejected)? // iws-ipp bind each sibling to its exact declared edge 2026-12-02-17-44
            } else { // iws-ipp preserve branch identity through a linear route 2026-12-02-17-44
                message.flow.branch.clone() // iws-ipp avoid consuming branch depth on ordinary chaining 2026-12-02-17-44
            }; // iws-ipp finish route-specific branch selection 2026-12-02-17-44
            let permit = Arc::clone(&self.router.capacity)
                .try_acquire_owned()
                .map_err(|_| DispatchFault::Rejected)?;
            let incidence_pin = self.policy.pin_incidence(message.incidence.id()).map_err(|fault| match fault { // iws-ipp pin admitted authority before scheduling a route 2026-12-02-15-41
                PolicyFault::Unavailable => DispatchFault::Unavailable, // iws-ipp surface unavailable grant state as a dispatch failure 2026-12-02-15-41
                PolicyFault::Denied | PolicyFault::GrantDenied(_) => DispatchFault::Rejected, // iws-ipp reject routing without a live incidence grant 2026-12-02-15-41
            })?; // iws-ipp require the route pin before pending-state publication 2026-12-02-15-41
            let request_key = RequestKey { // iws-ipp retain the exact Section 5.8 request tuple 2026-12-02-17-41
                node_id: message.context.node_id.clone(), // iws-ipp bind the router-owned request node 2026-12-02-17-41
                channel_id: message.context.channel_id.clone(), // iws-ipp retain the originating channel 2026-12-02-17-41
                invocation_id: message.context.invocation_id.clone(), // iws-ipp retain the exact invocation string 2026-12-02-17-41
                edge_id: edge.edge_id.clone(), // iws-ipp bind the selected edge without delimiter encoding 2026-12-02-17-41
                correlation_id: message.context.correlation_id.clone(), // iws-ipp preserve the exact optional correlation 2026-12-02-17-41
            }; // iws-ipp finish the exact Section 5.8 request key 2026-12-02-17-41
            let binding_version = BindingVersion::for_edge(edge).map_err(|_| DispatchFault::Rejected)?; // iws-ipp pin identity to the canonical installed edge version 2026-12-02-17-41
            let attempt_id = self.router.allocate_attempt_id()?; // iws-ipp assign every dispatch attempt a distinct runtime ID 2026-12-02-17-41
            let key = RouteReturnIdentity::new( // iws-ipp bind root, branch, operation, attempt, and edge version 2026-12-02-17-44
                message.incidence.id(), // iws-ipp preserve the Executor-admitted incidence 2026-12-02-17-44
                message.flow.branch.clone(), // iws-ipp retain the source branch owning the request 2026-12-02-17-44
                target_branch, // iws-ipp retain the selected continuation branch 2026-12-02-17-44
                request_key, // iws-ipp preserve the exact Section 5.8 request tuple 2026-12-02-17-44
                attempt_id, // iws-ipp bind this unique dispatch attempt 2026-12-02-17-44
                binding_version, // iws-ipp bind the installed edge version 2026-12-02-17-44
            ); // iws-ipp finish the complete route return contract 2026-12-02-17-44
            self.router.register_attempt(key.clone())?; // iws-ipp record the attempt before any awaited route operation 2026-12-02-18-53
            let mut pending = PendingRoute { // iws-ipp retain mutable state for exactly-one settlement 2026-12-02-18-53
                router: Arc::clone(&self.router),
                key: key.clone(), // iws-ipp retain the complete contract until the route task drops 2026-12-02-17-41
                context: message.context.clone(), // iws-ipp preserve bounded identity for terminal settlement audit 2026-12-02-18-53
                incidence: message.incidence.id(), // iws-ipp bind the attempt to the admitted root 2026-12-02-18-53
                edge: edge.clone(), // iws-ipp retain the selected route for terminal evidence 2026-12-02-18-53
                deadline, // iws-ipp retain the monotonic deadline for all terminal races 2026-12-02-18-53
                settled: false, // iws-ipp arm cancellation cleanup until a terminal transition 2026-12-02-18-53
                _incidence_pin: incidence_pin, // iws-ipp transfer route lifetime to the pending attempt 2026-12-02-15-41
            };
            if let Err(fault) = self.router.event(&message.context, message.incidence.id(), edge, AuditStage::RouteAccepted).await { // iws-ipp keep route admission audit mandatory 2026-12-02-18-53
                if pending.settle_state(RouteAttemptState::Failed).is_err() { // iws-ipp detect an unavailable terminal-state transition 2026-12-02-18-53
                    self.router.note_background_fault(); // iws-ipp expose missing settlement state to the caller's drain check 2026-12-02-18-53
                } // iws-ipp finish route-acceptance audit failure cleanup 2026-12-02-18-53
                return Err(fault); // iws-ipp withhold target delivery when admission evidence fails 2026-12-02-18-53
            } // iws-ipp finish mandatory route acceptance evidence 2026-12-02-18-53
            if matches!(edge.mode, FlowMode::NonBlocking | FlowMode::Callback) {
                let router = Arc::clone(&self.router);
                let edge = edge.clone();
                let message = message.clone();
                let identity = key.clone(); // iws-ipp pass the saved return contract into supervised delivery 2026-12-02-17-41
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
                    if router.deliver(edge, message, identity, pending, deadline).await.is_err() { // iws-ipp settle the exact route attempt captured at admission 2026-12-02-18-53
                        router.note_background_fault(); // iws-ipp expose failed detached route handling to drain 2026-12-02-18-53
                    }
                });
            } else {
                self.router.deliver(edge.clone(), message.clone(), key.clone(), pending, deadline).await?; // iws-ipp retain exact identity through request-scoped terminal settlement 2026-12-02-18-53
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
    fn register_attempt(&self, key: RouteReturnIdentity) -> Result<(), DispatchFault> { // iws-ipp admit only unique attempts within configured capacity 2026-12-02-18-53
        self.pending // iws-ipp serialize registration with terminal settlement 2026-12-02-18-53
            .lock() // iws-ipp hold the ledger only for a synchronous transition 2026-12-02-18-53
            .map_err(|_| DispatchFault::Unavailable)? // iws-ipp surface poisoned route state 2026-12-02-18-53
            .register(key) // iws-ipp reject duplicate or over-capacity attempts 2026-12-02-18-53
            .map_err(|_| DispatchFault::Rejected) // iws-ipp return explicit fail-closed admission 2026-12-02-18-53
    } // iws-ipp finish route attempt admission 2026-12-02-18-53

    fn note_background_fault(&self) { // iws-ipp expose audit or task-ownership failures to drain 2026-12-02-18-53
        self.background_faults.fetch_add(1, std::sync::atomic::Ordering::Relaxed); // iws-ipp retain an observable non-success state 2026-12-02-18-53
    } // iws-ipp finish background-fault accounting 2026-12-02-18-53

    fn schedule_event( // iws-ipp audit cancellation discovered during synchronous Drop 2026-12-02-18-53
        self: &Arc<Self>, // iws-ipp retain the router until the append attempt settles 2026-12-02-18-53
        context: InvocationContext, // iws-ipp carry bounded origin fields into route audit 2026-12-02-18-53
        incidence: IncidenceId, // iws-ipp retain trusted flow identity for audit 2026-12-02-18-53
        edge: InternalEdge, // iws-ipp retain the exact route declaration for audit 2026-12-02-18-53
        stage: AuditStage, // iws-ipp record cancellation or deadline winner explicitly 2026-12-02-18-53
    ) { // iws-ipp finish scheduled route-audit parameters 2026-12-02-18-53
        let runtime = match tokio::runtime::Handle::try_current() { // iws-ipp use only the active runtime to process Drop evidence 2026-12-02-18-53
            Ok(runtime) => runtime, // iws-ipp bind the audit task to the current executor runtime 2026-12-02-18-53
            Err(_) => { // iws-ipp fail visibly when Drop has no runtime to persist evidence 2026-12-02-18-53
                self.note_background_fault(); // iws-ipp prevent missing audit from appearing successful 2026-12-02-18-53
                return; // iws-ipp avoid an untracked detached task 2026-12-02-18-53
            } // iws-ipp finish no-runtime failure handling 2026-12-02-18-53
        }; // iws-ipp finish runtime handle selection 2026-12-02-18-53
        let router = Arc::clone(self); // iws-ipp own router state through asynchronous audit append 2026-12-02-18-53
        let task = runtime.spawn(async move { // iws-ipp append terminal evidence outside Drop 2026-12-02-18-53
            if router.event(&context, incidence, &edge, stage).await.is_err() { // iws-ipp persist the drop-selected terminal outcome 2026-12-02-18-53
                router.note_background_fault(); // iws-ipp report an audit gap through RuntimeNode::drain 2026-12-02-18-53
            } // iws-ipp finish append failure handling 2026-12-02-18-53
        }); // iws-ipp finish the bounded audit task future 2026-12-02-18-53
        match self.audit_tasks.lock() { // iws-ipp retain the join handle for explicit drain 2026-12-02-18-53
            Ok(mut tasks) => tasks.push(task), // iws-ipp keep cancellation audit work owned by RuntimeNode 2026-12-02-18-53
            Err(_) => { // iws-ipp handle poisoned task ownership explicitly 2026-12-02-18-53
                task.abort(); // iws-ipp avoid leaving untracked work on a broken registry 2026-12-02-18-53
                self.note_background_fault(); // iws-ipp report unavailable terminal audit cleanup 2026-12-02-18-53
            } // iws-ipp finish task-ownership failure handling 2026-12-02-18-53
        } // iws-ipp finish audit-task ownership 2026-12-02-18-53
    } // iws-ipp finish Drop-safe terminal audit scheduling 2026-12-02-18-53

    fn allocate_attempt_id(&self) -> Result<AttemptIdentity, DispatchFault> { // iws-ipp allocate non-reused route attempt IDs without wraparound 2026-12-02-17-41
        let mut next = self.next_attempt_id.lock().map_err(|_| DispatchFault::Unavailable)?; // iws-ipp serialize only the bounded local attempt allocation 2026-12-02-17-41
        let value = *next; // iws-ipp read the next unused attempt number 2026-12-02-17-41
        let following = value.checked_add(1).ok_or(DispatchFault::Unavailable)?; // iws-ipp fail closed instead of wrapping attempt identity 2026-12-02-17-41
        let identity = AttemptIdentity::new(value).ok_or(DispatchFault::Unavailable)?; // iws-ipp reject zero if allocator state is invalid 2026-12-02-17-41
        *next = following; // iws-ipp commit the next number only after successful validation 2026-12-02-17-41
        Ok(identity) // iws-ipp return one unique nonzero route attempt 2026-12-02-17-41
    } // iws-ipp finish route attempt allocation 2026-12-02-17-41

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
        identity: RouteReturnIdentity, // iws-ipp carry the exact saved return binding into target execution 2026-12-02-17-41
        mut pending: PendingRoute, // iws-ipp own the attempt until terminal settlement or drop 2026-12-02-18-53
        deadline: tokio::time::Instant, // iws-ipp retain one monotonic deadline across target and callback 2026-12-02-18-53
    ) -> Result<(), DispatchFault> {
        let context = InvocationContext {
            node_id: self.node_id.clone(),
            channel_id: edge.to.channel_id.clone(),
            invocation_id: child_invocation_id(&message.context.invocation_id, "target", &edge.edge_id), // iws-ipp bind target invocation identity without delimiter ambiguity 2026-12-02-11-27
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
        let target_flow = FlowIdentity { branch: identity.target_branch.clone(), parent_return: Some(identity.clone()) }; // iws-ipp run the target under its derived branch and saved parent contract 2026-12-02-17-41
        let executor = match self.executor(&edge.to.channel_id) { // iws-ipp resolve the target peer before invocation 2026-12-02-18-53
            Ok(executor) => executor, // iws-ipp retain the bound target Executor 2026-12-02-18-53
            Err(fault) => { // iws-ipp treat a missing target as failed route work, not caller cancellation 2026-12-02-18-53
                let terminal = pending.finish(RouteAttemptState::Failed).await?; // iws-ipp settle and audit the unavailable target 2026-12-02-18-53
                return Err(if terminal == RouteAttemptState::TimedOut { DispatchFault::Unavailable } else { fault }); // iws-ipp preserve deadline precedence 2026-12-02-18-53
            } // iws-ipp finish target lookup failure 2026-12-02-18-53
        }; // iws-ipp finish target Executor resolution 2026-12-02-18-53
        let outcome = tokio::time::timeout_at( // iws-ipp use the route's absolute monotonic deadline 2026-12-02-18-53
            deadline, // iws-ipp keep one deadline across target settlement 2026-12-02-18-53
            executor.execute_continuation(
                InvocationInput {
                    context,
                    payload: message.payload,
                    expected_digest: None,
                },
                message.incidence.clone(),
                target_flow, // iws-ipp prevent target continuation from resetting branch or request identity 2026-12-02-17-41
            ),
        )
        .await;
        let result = match outcome { // iws-ipp distinguish target completion from terminal failure 2026-12-02-18-53
            Ok(Ok(result)) if tokio::time::Instant::now() < deadline => result, // iws-ipp accept only a result observed strictly before expiry 2026-12-02-18-53
            Ok(Ok(_)) | Err(_) => { // iws-ipp treat equal/late success and timer expiry as timeout 2026-12-02-18-53
                pending.finish(RouteAttemptState::TimedOut).await?; // iws-ipp commit and audit timeout once 2026-12-02-18-53
                return Err(DispatchFault::Unavailable); // iws-ipp withhold a post-deadline route result 2026-12-02-18-53
            } // iws-ipp finish target timeout outcome 2026-12-02-18-53
            Ok(Err(_)) => { // iws-ipp classify a target fault under the same deadline 2026-12-02-18-53
                let terminal = pending.finish(RouteAttemptState::Failed).await?; // iws-ipp record failure unless expiry already won 2026-12-02-18-53
                return Err(if terminal == RouteAttemptState::TimedOut { DispatchFault::Unavailable } else { DispatchFault::Rejected }); // iws-ipp preserve timeout precedence over target failure 2026-12-02-18-53
            } // iws-ipp finish target fault outcome 2026-12-02-18-53
        }; // iws-ipp finish target result classification 2026-12-02-18-53
        if edge.mode == FlowMode::Callback { // iws-ipp keep callback delivery as a guarded continuation 2026-12-02-18-53
            let endpoint = match edge.return_to.as_ref() { // iws-ipp resolve only the statically validated callback endpoint 2026-12-02-18-53
                Some(endpoint) => endpoint, // iws-ipp retain the declared source input endpoint 2026-12-02-18-53
                None => { // iws-ipp fail closed if an impossible unbound callback reaches runtime 2026-12-02-18-53
                    let terminal = pending.finish(RouteAttemptState::Failed).await?; // iws-ipp settle the route before returning its fault 2026-12-02-18-53
                    return Err(if terminal == RouteAttemptState::TimedOut { DispatchFault::Unavailable } else { DispatchFault::Rejected }); // iws-ipp preserve deadline precedence 2026-12-02-18-53
                } // iws-ipp finish missing callback endpoint handling 2026-12-02-18-53
            }; // iws-ipp finish callback endpoint resolution 2026-12-02-18-53
            let callback = match self.executor(&endpoint.channel_id) { // iws-ipp resolve the callback's owning Executor 2026-12-02-18-53
                Ok(callback) => callback, // iws-ipp retain the guarded callback peer 2026-12-02-18-53
                Err(fault) => { // iws-ipp settle an unavailable callback peer explicitly 2026-12-02-18-53
                    let terminal = pending.finish(RouteAttemptState::Failed).await?; // iws-ipp audit one terminal failure for the route 2026-12-02-18-53
                    return Err(if terminal == RouteAttemptState::TimedOut { DispatchFault::Unavailable } else { fault }); // iws-ipp preserve deadline precedence or peer fault 2026-12-02-18-53
                } // iws-ipp finish callback peer failure handling 2026-12-02-18-53
            }; // iws-ipp finish callback Executor resolution 2026-12-02-18-53
            let context = InvocationContext { // iws-ipp construct a new guarded callback invocation 2026-12-02-18-53
                node_id: self.node_id.clone(), // iws-ipp retain the installed node identity 2026-12-02-18-53
                channel_id: endpoint.channel_id.clone(), // iws-ipp address the declared callback channel 2026-12-02-18-53
                invocation_id: child_invocation_id(&message.context.invocation_id, "callback", &edge.edge_id), // iws-ipp bind callback identity without delimiter ambiguity 2026-12-02-18-53
                correlation_id: Some(message.context.correlation_id.clone().unwrap_or_else(|| message.context.invocation_id.clone())), // iws-ipp preserve the originating request correlation 2026-12-02-18-53
                source: InputOrigin::Internal, // iws-ipp retain internal-origin guard semantics 2026-12-02-18-53
                source_node_id: Some(self.node_id.clone()), // iws-ipp identify the actual callback source node 2026-12-02-18-53
                source_channel_id: Some(edge.to.channel_id.clone()), // iws-ipp identify the completed target channel 2026-12-02-18-53
                edge_id: Some(edge.edge_id.clone()), // iws-ipp bind callback re-entry to the declared edge 2026-12-02-18-53
            }; // iws-ipp finish callback invocation context 2026-12-02-18-53
            let callback_flow = FlowIdentity { branch: identity.source_branch.clone(), parent_return: Some(identity.clone()) }; // iws-ipp return to the saved source branch and attempt 2026-12-02-18-53
            let callback_outcome = tokio::time::timeout_at( // iws-ipp keep callback completion under the same attempt deadline 2026-12-02-18-53
                deadline, // iws-ipp do not restart the route's wait duration 2026-12-02-18-53
                callback.execute_continuation( // iws-ipp enter the callback through its own Executor 2026-12-02-18-53
                    InvocationInput { // iws-ipp carry only declared callback business data 2026-12-02-18-53
                        context, // iws-ipp supply trusted callback origin qualifiers 2026-12-02-18-53
                        payload: result.output, // iws-ipp pass the validated target output 2026-12-02-18-53
                        expected_digest: None, // iws-ipp let the callback Executor validate its input 2026-12-02-18-53
                    }, // iws-ipp finish guarded callback input 2026-12-02-18-53
                    message.incidence.clone(), // iws-ipp preserve the admitted incidence 2026-12-02-18-53
                    callback_flow, // iws-ipp retain the original branch and return contract 2026-12-02-18-53
                ), // iws-ipp finish guarded callback invocation future 2026-12-02-18-53
            ).await; // iws-ipp await callback settlement under the existing deadline 2026-12-02-18-53
            match callback_outcome { // iws-ipp distinguish callback completion, failure, and expiry 2026-12-02-18-53
                Ok(Ok(_)) if tokio::time::Instant::now() < deadline => {} // iws-ipp accept callback only before expiry 2026-12-02-18-53
                Ok(Ok(_)) | Err(_) => { // iws-ipp let timeout win at or after the boundary 2026-12-02-18-53
                    pending.finish(RouteAttemptState::TimedOut).await?; // iws-ipp commit and audit the timeout once 2026-12-02-18-53
                    return Err(DispatchFault::Unavailable); // iws-ipp do not report late callback as success 2026-12-02-18-53
                } // iws-ipp finish callback timeout handling 2026-12-02-18-53
                Ok(Err(_)) => { // iws-ipp record a callback Executor failure 2026-12-02-18-53
                    let terminal = pending.finish(RouteAttemptState::Failed).await?; // iws-ipp let deadline expiry supersede the failure 2026-12-02-18-53
                    return Err(if terminal == RouteAttemptState::TimedOut { DispatchFault::Unavailable } else { DispatchFault::Rejected }); // iws-ipp retain explicit terminal error semantics 2026-12-02-18-53
                } // iws-ipp finish callback failure handling 2026-12-02-18-53
            } // iws-ipp finish callback result classification 2026-12-02-18-53
        } // iws-ipp finish guarded callback re-entry 2026-12-02-18-53
        let terminal = pending.finish(RouteAttemptState::Completed).await?; // iws-ipp atomically settle successful output before return 2026-12-02-18-53
        if terminal == RouteAttemptState::TimedOut { // iws-ipp reject a success that lost the deadline race 2026-12-02-18-53
            return Err(DispatchFault::Unavailable); // iws-ipp distinguish local timeout from completed delivery 2026-12-02-18-53
        } // iws-ipp finish deadline-winning terminal check 2026-12-02-18-53
        Ok(()) // iws-ipp return only after one audited terminal state 2026-12-02-18-53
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
                policy_evidence: None, // iws-ipp initialize optional evidence on route audit records 2026-12-02-12-27
                timestamp_unix_ms,
            })
            .await
            .map_err(|_| DispatchFault::Unavailable)?;
        Ok(())
    }
}

fn child_invocation_id(parent: &str, role: &str, edge_id: &str) -> String { // iws-ipp build an injective nested invocation identity 2026-12-02-11-27
    let mut identity = String::from("ipp-route-v1:"); // iws-ipp namespace the structured runtime-only encoding 2026-12-02-11-27
    for component in [parent, role, edge_id] { // iws-ipp retain each exact string as a separate identity component 2026-12-02-11-27
        identity.push_str(&component.len().to_string()); // iws-ipp encode the UTF-8 byte length before each component 2026-12-02-11-27
        identity.push(':'); // iws-ipp separate length metadata from the component bytes 2026-12-02-11-27
        identity.push_str(component); // iws-ipp preserve delimiters inside the original component 2026-12-02-11-27
    } // iws-ipp finish all length-prefixed identity components 2026-12-02-11-27
    identity // iws-ipp return the unique encoded child invocation identifier 2026-12-02-11-27
} // iws-ipp finish nested invocation identity construction 2026-12-02-11-27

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
    use crate::authorization::{BranchPath, GrantLevel, GrantOperation, GrantPolicyGuard, GrantSpec, ResourcePath}; // iws-ipp exercise grant lifetime through routed continuations 2026-12-02-15-41
    use crate::ports::{AuditEvent, AuditFault, AuditReceipt, ObjectFault, PolicyFault}; // iws-ipp record offline route provenance 2026-12-02-03-53
    use crate::records::{IncidenceRoutingMetadata, ObjectRequest}; // iws-ipp exercise typed peer routing headers in local tests 2026-12-02-05-13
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

    fn lifecycle_policy() -> Arc<GrantPolicyGuard> { // iws-ipp build one shared local grant policy for both route endpoints 2026-12-02-15-41
        let policy = GrantSpec::new( // iws-ipp authorize the two declared channels and their route continuations 2026-12-02-15-41
            GrantLevel::Manage, // iws-ipp allow only the locally declared invocation/dispatch operations 2026-12-02-15-41
            [GrantOperation::View, GrantOperation::Invoke, GrantOperation::Dispatch, GrantOperation::SetRoutes, GrantOperation::Delegate], // iws-ipp keep all authority explicit 2026-12-02-15-41
            [ResourcePath::new(["channel"]).unwrap()], // iws-ipp scope the fixture to its channels 2026-12-02-15-41
            BranchPath::root(), // iws-ipp keep this offline route in the root branch 2026-12-02-15-41
            None, // iws-ipp omit an unnecessary test expiry 2026-12-02-15-41
            None, // iws-ipp omit an unnecessary test budget 2026-12-02-15-41
        ).unwrap(); // iws-ipp require a valid bounded local policy 2026-12-02-15-41
        Arc::new(GrantPolicyGuard::new(policy.clone(), policy).unwrap()) // iws-ipp share root grants across the two route Executors 2026-12-02-15-41
    } // iws-ipp finish shared lifecycle policy fixture 2026-12-02-15-41
    struct Echo(Arc<Mutex<Vec<String>>>);
    #[async_trait]
    impl ProcessingObject for Echo {
        async fn process(&self, request: ObjectRequest) -> Result<Value, ObjectFault> {
            self.0.lock().unwrap().push(request.context.channel_id);
            Ok(request.payload)
        }
    }

    #[derive(Default)] // iws-ipp collect offline admission evidence 2026-12-02-03-53
    struct AdmissionTrace { // iws-ipp collect offline admission evidence 2026-12-02-03-53
        events: Mutex<Vec<AuditEvent>>, // iws-ipp capture typed Executor and route audit 2026-12-02-03-53
        order: Mutex<Vec<String>>, // iws-ipp capture policy, Object, and audit order 2026-12-02-03-53
    } // iws-ipp finish offline admission evidence state 2026-12-02-03-53

    struct TraceAudit(Arc<AdmissionTrace>); // iws-ipp record offline route audit events 2026-12-02-03-53

    #[async_trait] // iws-ipp instrument the audit boundary for the baseline test 2026-12-02-03-53
    impl AuditStore for TraceAudit { // iws-ipp record actual Executor audit appends 2026-12-02-03-53
        async fn append(&self, event: AuditEvent) -> Result<AuditReceipt, AuditFault> { // iws-ipp capture audit fields and order 2026-12-02-03-53
            let marker = format!("audit:{}:{:?}", event.channel_id, event.stage); // iws-ipp name each ordered audit transition 2026-12-02-03-53
            self.0.order.lock().unwrap().push(marker); // iws-ipp retain audit order with guard and Object calls 2026-12-02-03-53
            let mut events = self.0.events.lock().unwrap(); // iws-ipp store the exact typed audit event 2026-12-02-03-53
            events.push(event); // iws-ipp persist the event in the deterministic fixture 2026-12-02-03-53
            let sequence = events.len() as u64; // iws-ipp provide a deterministic fixture receipt 2026-12-02-03-53
            Ok(AuditReceipt { // iws-ipp acknowledge successful fixture audit storage 2026-12-02-03-53
                sequence, // iws-ipp return the local append sequence 2026-12-02-03-53
                event_digest: format!("event-{sequence}"), // iws-ipp return a stable fixture digest 2026-12-02-03-53
                previous_digest: sequence.checked_sub(1).map(|previous| format!("event-{previous}")), // iws-ipp retain fixture chain linkage 2026-12-02-03-53
            }) // iws-ipp finish the fixture audit receipt 2026-12-02-03-53
        } // iws-ipp finish recording audit appends 2026-12-02-03-53
    } // iws-ipp finish the recording audit implementation 2026-12-02-03-53

    struct TracePolicy(Arc<AdmissionTrace>); // iws-ipp record offline policy guard order 2026-12-02-03-53

    #[async_trait] // iws-ipp instrument the guard boundary for the baseline test 2026-12-02-03-53
    impl PolicyGuard for TracePolicy { // iws-ipp record each local authorization 2026-12-02-03-53
        async fn authorize(&self, context: &InvocationContext) -> Result<(), PolicyFault> { // iws-ipp identify authorization order by channel 2026-12-02-03-53
            self.0.order.lock().unwrap().push(format!("policy:{}", context.channel_id)); // iws-ipp record guard entry before Object processing 2026-12-02-03-53
            Ok(()) // iws-ipp allow only this deterministic local fixture 2026-12-02-03-53
        } // iws-ipp finish the recording policy method 2026-12-02-03-53
    } // iws-ipp finish the recording policy implementation 2026-12-02-03-53

    struct TraceObject { // iws-ipp capture ObjectRequest context for both channels 2026-12-02-03-53
        trace: Arc<AdmissionTrace>, // iws-ipp share ordered execution evidence 2026-12-02-03-53
        requests: Arc<Mutex<Vec<ObjectRequest>>>, // iws-ipp retain exact ObjectRequest envelopes 2026-12-02-03-53
    } // iws-ipp finish the recording Object structure 2026-12-02-03-53

    #[async_trait] // iws-ipp instrument Object invocation for the baseline test 2026-12-02-03-53
    impl ProcessingObject for TraceObject { // iws-ipp capture Object entry context and payload 2026-12-02-03-53
        async fn process(&self, request: ObjectRequest) -> Result<Value, ObjectFault> { // iws-ipp inspect guarded Object input 2026-12-02-03-53
            let channel = request.context.channel_id.clone(); // iws-ipp retain the current Object channel label 2026-12-02-03-53
            self.trace.order.lock().unwrap().push(format!("object:{channel}")); // iws-ipp record Object entry after policy 2026-12-02-03-53
            self.requests.lock().unwrap().push(request.clone()); // iws-ipp preserve the ObjectRequest for assertions 2026-12-02-03-53
            Ok(request.payload) // iws-ipp preserve ordinary offline echo output 2026-12-02-03-53
        } // iws-ipp finish the recording Object method 2026-12-02-03-53
    } // iws-ipp finish the recording Object implementation 2026-12-02-03-53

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
    async fn supported_modes_reenter_target_guards_and_audit_routing() { // iws-ipp keep guard and audit coverage for modes this runtime accepts 2026-12-02-06-52
        for mode in [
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

    #[test] // iws-ipp verify unsupported blocking mode is rejected at construction 2026-12-02-06-52
    fn blocking_mode_is_rejected_at_construction() { // iws-ipp prevent request-local await from claiming executor-scoped behavior 2026-12-02-06-52
        let definition = definition(FlowMode::Blocking); // iws-ipp use a valid declaration with the unsupported mode 2026-12-02-06-52
        let calls = Arc::new(Mutex::new(Vec::<String>::new())); // iws-ipp provide complete deterministic channel bindings 2026-12-02-06-52
        let bindings = ["source", "target"] // iws-ipp bind every declared channel before checking its mode 2026-12-02-06-52
            .into_iter() // iws-ipp enumerate the declared source and target 2026-12-02-06-52
            .map(|channel| (channel.to_owned(), ChannelBinding { // iws-ipp construct one valid runtime binding 2026-12-02-06-52
                object: Arc::new(Echo(Arc::clone(&calls))), // iws-ipp supply deterministic processing behavior 2026-12-02-06-52
                policy: Arc::new(Allow), // iws-ipp supply a deterministic local policy 2026-12-02-06-52
            })) // iws-ipp finish one channel binding 2026-12-02-06-52
            .collect(); // iws-ipp provide the complete binding map 2026-12-02-06-52
        let result = RuntimeNode::build( // iws-ipp exercise the normal construction gate 2026-12-02-06-52
            &definition, // iws-ipp validate the declared blocking edge 2026-12-02-06-52
            bindings, // iws-ipp supply both valid channel peers 2026-12-02-06-52
            Arc::new(Log::default()), // iws-ipp isolate construction audit state 2026-12-02-06-52
            RoutingLimits { max_pending: 8, timeout: Duration::from_secs(2) }, // iws-ipp provide valid bounded runtime limits 2026-12-02-06-52
        ); // iws-ipp finish blocking-mode construction attempt 2026-12-02-06-52
        assert!(matches!(result, Err(ConstructionError::UnsupportedBlockingFlowMode))); // iws-ipp require an explicit unsupported-mode result 2026-12-02-06-52
    } // iws-ipp finish blocking-mode construction regression 2026-12-02-06-52

    #[tokio::test] // iws-ipp verify detached modes distinguish acceptance from target completion 2026-12-02-06-52
    async fn nonblocking_and_callback_return_before_target_settlement() { // iws-ipp exercise actual pending target waits 2026-12-02-06-52
        for mode in [FlowMode::NonBlocking, FlowMode::Callback] { // iws-ipp test both detached routing modes 2026-12-02-06-52
            let started = Arc::new(tokio::sync::Notify::new()); // iws-ipp observe target admission without polling 2026-12-02-06-52
            let release = Arc::new(tokio::sync::Notify::new()); // iws-ipp hold target completion until assertions finish 2026-12-02-06-52
            let calls = Arc::new(Mutex::new(Vec::<String>::new())); // iws-ipp count guarded source and callback invocations 2026-12-02-06-52
            let policy = lifecycle_policy(); // iws-ipp share the same root grant across routed channels 2026-12-02-15-41
            let bindings = BTreeMap::from([ // iws-ipp build fresh isolated bindings for each mode 2026-12-02-06-52
                ("source".to_owned(), ChannelBinding { // iws-ipp bind the source channel 2026-12-02-06-52
                    object: Arc::new(Echo(Arc::clone(&calls))), // iws-ipp record source and guarded callback calls 2026-12-02-06-52
                    policy: policy.clone(), // iws-ipp keep source authorization and route pinning on one manager 2026-12-02-15-41
                }), // iws-ipp finish source binding 2026-12-02-06-52
                ("target".to_owned(), ChannelBinding { // iws-ipp bind the delayed target channel 2026-12-02-06-52
                    object: Arc::new(Controlled { started: started.clone(), release: release.clone() }), // iws-ipp hold target completion under test control 2026-12-02-06-52
                    policy: policy.clone(), // iws-ipp keep the routed continuation in the same grant domain 2026-12-02-15-41
                }), // iws-ipp finish target binding 2026-12-02-06-52
            ]); // iws-ipp finish the mode-specific binding map 2026-12-02-06-52
            let audit = Arc::new(Log::default()); // iws-ipp observe route terminal stages for this mode 2026-12-02-06-52
            let node = RuntimeNode::build( // iws-ipp construct the selected supported route mode 2026-12-02-06-52
                &definition(mode), // iws-ipp use the existing validated route fixture 2026-12-02-06-52
                bindings, // iws-ipp install both deterministic channel bindings 2026-12-02-06-52
                audit.clone(), // iws-ipp retain audit evidence across dispatch and settlement 2026-12-02-06-52
                RoutingLimits { max_pending: 8, timeout: Duration::from_secs(2) }, // iws-ipp bound pending work and the test deadline 2026-12-02-06-52
            ) // iws-ipp finish runtime construction 2026-12-02-06-52
            .unwrap(); // iws-ipp require the supported mode to construct 2026-12-02-06-52
            let source = node.executor("source").unwrap(); // iws-ipp inspect root grant lifetime after dispatch acceptance 2026-12-02-15-41
            let (result, snapshot) = tokio::time::timeout( // iws-ipp require source admission to return before target release 2026-12-02-06-52
                Duration::from_secs(1), // iws-ipp bound the detached-return assertion 2026-12-02-06-52
                source.execute_traced(InvocationInput { // iws-ipp capture the admitted root identity without putting it in the payload 2026-12-02-15-41
                    context: InvocationContext { // iws-ipp construct only the local root's public invocation context 2026-12-02-15-41
                        node_id: node.node_id.clone(), // iws-ipp use the validated RuntimeNode identity 2026-12-02-15-41
                        channel_id: "source".to_owned(), // iws-ipp address the source Executor 2026-12-02-15-41
                        invocation_id: format!("root:{mode:?}"), // iws-ipp keep local test invocation IDs distinct per mode 2026-12-02-15-41
                        correlation_id: None, // iws-ipp avoid unrelated correlation state 2026-12-02-15-41
                        source: InputOrigin::Local, // iws-ipp admit a local test root 2026-12-02-15-41
                        source_node_id: None, // iws-ipp avoid claiming a foreign node 2026-12-02-15-41
                        source_channel_id: None, // iws-ipp avoid claiming a foreign channel 2026-12-02-15-41
                        edge_id: None, // iws-ipp avoid claiming an internal edge at root admission 2026-12-02-15-41
                    }, // iws-ipp finish root invocation context 2026-12-02-15-41
                    payload: json!({"wait": true}), // iws-ipp send the same route payload as the existing acceptance test 2026-12-02-15-41
                    expected_digest: None, // iws-ipp let the Executor compute input integrity 2026-12-02-15-41
                }), // iws-ipp finish traced route invocation 2026-12-02-15-41
            ) // iws-ipp finish the bounded invocation 2026-12-02-06-52
            .await // iws-ipp await only the source invocation's completion 2026-12-02-06-52
            .unwrap(); // iws-ipp fail if a detached mode waits for target settlement 2026-12-02-15-41
            let result = result.unwrap(); // iws-ipp require successful source completion 2026-12-02-15-41
            let snapshot = snapshot.unwrap(); // iws-ipp recover the root ID for grant lifetime assertions 2026-12-02-15-41
            assert!(result.dispatch_receipts[0].accepted); // iws-ipp interpret the receipt as dispatch acceptance only 2026-12-02-06-52
            assert!(policy.root_handle(snapshot.id).is_ok()); // iws-ipp keep grant authority alive while the accepted route is pending 2026-12-02-15-41
            tokio::time::timeout(Duration::from_secs(1), started.notified()).await.unwrap(); // iws-ipp confirm the target is active and still held 2026-12-02-06-52
            assert!(!audit.0.lock().unwrap().contains(&AuditStage::RouteCompleted)); // iws-ipp prove acceptance preceded target completion 2026-12-02-06-52
            assert_eq!(node.router.pending.lock().unwrap().len(), 1); // iws-ipp retain bounded route state until the attempt settles 2026-12-02-06-52
            release.notify_one(); // iws-ipp permit the target and any callback to finish 2026-12-02-06-52
            node.drain().await.unwrap(); // iws-ipp join supervised route tasks before inspecting outcomes 2026-12-02-06-52
            assert_eq!(policy.root_handle(snapshot.id).err(), Some(crate::authorization::GrantFault::UnknownGrant)); // iws-ipp reclaim the root only after the detached route settles 2026-12-02-15-41
            let expected_source_calls = if mode == FlowMode::Callback { 2 } else { 1 }; // iws-ipp count callback only after target completion 2026-12-02-06-52
            assert_eq!(calls.lock().unwrap().len(), expected_source_calls); // iws-ipp prove callback re-entry is a distinct guarded source invocation 2026-12-02-06-52
            assert!(audit.0.lock().unwrap().contains(&AuditStage::RouteCompleted)); // iws-ipp observe terminal route evidence after release 2026-12-02-06-52
        } // iws-ipp finish detached mode wait-scope coverage 2026-12-02-06-52
    } // iws-ipp finish acceptance-versus-settlement regression 2026-12-02-06-52

    #[tokio::test] // iws-ipp characterize local and internal admission provenance 2026-12-02-03-53
    async fn runtime_root_preserves_source_qualifiers_and_guard_audit_order() { // iws-ipp verify the offline RuntimeNode entry contract 2026-12-02-03-53
        let trace = Arc::new(AdmissionTrace::default()); // iws-ipp create isolated policy and audit observations 2026-12-02-03-53
        let requests = Arc::new(Mutex::new(Vec::new())); // iws-ipp capture root and routed ObjectRequest values 2026-12-02-03-53
        let definition = definition(FlowMode::RequestScoped); // iws-ipp use the existing offline two-channel fixture 2026-12-02-03-53
        let bindings = ["source", "target"] // iws-ipp bind a deterministic source and target 2026-12-02-03-53
            .into_iter() // iws-ipp create one binding per declared channel 2026-12-02-03-53
            .map(|channel| { // iws-ipp share recording objects and guards across both channels 2026-12-02-03-53
                ( // iws-ipp construct one offline channel binding 2026-12-02-03-53
                    channel.to_owned(), // iws-ipp use the declared channel identity 2026-12-02-03-53
                    ChannelBinding { // iws-ipp provide the processing and policy peers 2026-12-02-03-53
                        object: Arc::new(TraceObject { trace: trace.clone(), requests: requests.clone() }), // iws-ipp record each Object request 2026-12-02-03-53
                        policy: Arc::new(TracePolicy(trace.clone())), // iws-ipp record each policy check 2026-12-02-03-53
                    }, // iws-ipp finish the channel binding 2026-12-02-03-53
                ) // iws-ipp finish the channel pair 2026-12-02-03-53
            }) // iws-ipp finish binding construction 2026-12-02-03-53
            .collect(); // iws-ipp collect bindings for RuntimeNode construction 2026-12-02-03-53
        let node_id = definition.node_id.clone(); // iws-ipp retain the trusted local node identity 2026-12-02-03-53
        let node = RuntimeNode::build( // iws-ipp construct the offline request-scoped route 2026-12-02-03-53
            &definition, // iws-ipp use the validated offline declaration 2026-12-02-03-53
            bindings, // iws-ipp install both recording channel bindings 2026-12-02-03-53
            Arc::new(TraceAudit(trace.clone())), // iws-ipp capture actual audit events and order 2026-12-02-03-53
            RoutingLimits { max_pending: 8, timeout: Duration::from_secs(2) }, // iws-ipp use bounded offline routing capacity 2026-12-02-03-53
        ) // iws-ipp finish RuntimeNode construction 2026-12-02-03-53
        .unwrap(); // iws-ipp require the offline declaration to bind 2026-12-02-03-53
        let payload = json!({"value": 1}); // iws-ipp define an ordinary user payload 2026-12-02-03-53
        let result = node // iws-ipp exercise the public local RuntimeNode admission 2026-12-02-03-53
            .invoke("source", "root:one".to_owned(), Some("session:one".to_owned()), payload.clone()) // iws-ipp admit one local root with explicit correlation 2026-12-02-03-53
            .await // iws-ipp wait for the request-scoped child route to settle 2026-12-02-03-53
            .unwrap(); // iws-ipp require successful ordinary output 2026-12-02-03-53
        assert_eq!(result.output, payload); // iws-ipp preserve the public root output 2026-12-02-03-53
        assert_eq!(result.dispatch_receipts.len(), 1); // iws-ipp expose the accepted internal route 2026-12-02-03-53
        assert_eq!(result.dispatch_receipts[0].target_channel_id, "target"); // iws-ipp identify the declared target 2026-12-02-03-53
        assert!(result.dispatch_receipts[0].accepted); // iws-ipp record that routing accepted the message 2026-12-02-03-53
        node.drain().await.unwrap(); // iws-ipp ensure the route supervisor has no unfinished work 2026-12-02-03-53
        let requests = requests.lock().unwrap().clone(); // iws-ipp snapshot the ObjectRequest envelopes 2026-12-02-03-53
        assert_eq!(requests.len(), 2); // iws-ipp require one root and one internal Object invocation 2026-12-02-03-53
        assert_eq!(requests[0].payload, payload); // iws-ipp confirm the root Object receives business input 2026-12-02-03-53
        assert_eq!(requests[0].context, InvocationContext { // iws-ipp verify root context supplied to ObjectRequest 2026-12-02-03-53
            node_id: node_id.clone(), // iws-ipp retain the node's local identity 2026-12-02-03-53
            channel_id: "source".to_owned(), // iws-ipp identify the root channel 2026-12-02-03-53
            invocation_id: "root:one".to_owned(), // iws-ipp retain the root invocation identifier 2026-12-02-03-53
            correlation_id: Some("session:one".to_owned()), // iws-ipp retain the root's application correlation 2026-12-02-03-53
            source: InputOrigin::Local, // iws-ipp qualify the admitted root as local 2026-12-02-03-53
            source_node_id: None, // iws-ipp forbid an invented upstream node 2026-12-02-03-53
            source_channel_id: None, // iws-ipp forbid an invented upstream channel 2026-12-02-03-53
            edge_id: None, // iws-ipp forbid an invented internal edge 2026-12-02-03-53
        }); // iws-ipp finish root context assertion 2026-12-02-03-53
        assert_eq!(requests[1].payload, payload); // iws-ipp preserve payload on the declared internal route 2026-12-02-03-53
        assert_eq!(requests[1].context, InvocationContext { // iws-ipp verify trusted internal source qualifiers 2026-12-02-03-53
            node_id: node_id.clone(), // iws-ipp retain the same node identity 2026-12-02-03-53
            channel_id: "target".to_owned(), // iws-ipp identify the destination channel 2026-12-02-03-53
            invocation_id: child_invocation_id("root:one", "target", "source-target"), // iws-ipp assert the length-prefixed target invocation identity 2026-12-02-11-27
            correlation_id: Some("session:one".to_owned()), // iws-ipp preserve the admitted request correlation 2026-12-02-03-53
            source: InputOrigin::Internal, // iws-ipp qualify the routed request as internal 2026-12-02-03-53
            source_node_id: Some(node_id.clone()), // iws-ipp bind the actual source node 2026-12-02-03-53
            source_channel_id: Some("source".to_owned()), // iws-ipp bind the actual source channel 2026-12-02-03-53
            edge_id: Some("source-target".to_owned()), // iws-ipp bind the declared internal edge 2026-12-02-03-53
        }); // iws-ipp finish internal context assertion 2026-12-02-03-53
        let events = trace.events.lock().unwrap().clone(); // iws-ipp inspect persisted Executor and route events 2026-12-02-03-53
        assert_eq!(events.iter().map(|event| (event.channel_id.as_str(), event.stage)).collect::<Vec<_>>(), vec![("source", AuditStage::PreparedForDispatch), ("source", AuditStage::RouteAccepted), ("target", AuditStage::PreparedForDispatch), ("target", AuditStage::DispatchCompleted), ("source", AuditStage::RouteCompleted), ("source", AuditStage::DispatchCompleted)]); // iws-ipp verify pre-dispatch audit and target settlement ordering 2026-12-02-03-53
        let root_event = events.iter().find(|event| event.channel_id == "source" && event.stage == AuditStage::PreparedForDispatch).unwrap(); // iws-ipp select the root invocation evidence 2026-12-02-03-53
        assert_eq!(root_event.origin, "local"); // iws-ipp preserve local root provenance in audit 2026-12-02-03-53
        assert_eq!(root_event.source_node_id, None); // iws-ipp omit an upstream node for the root 2026-12-02-03-53
        assert_eq!(root_event.source_channel_id, None); // iws-ipp omit an upstream channel for the root 2026-12-02-03-53
        assert_eq!(root_event.edge_id, None); // iws-ipp omit an internal edge for the root 2026-12-02-03-53
        let target_event = events.iter().find(|event| event.channel_id == "target" && event.stage == AuditStage::PreparedForDispatch).unwrap(); // iws-ipp select the internal invocation evidence 2026-12-02-03-53
        assert_eq!(target_event.origin, "internal"); // iws-ipp preserve internal source provenance in audit 2026-12-02-03-53
        assert_eq!(target_event.source_node_id.as_deref(), Some(node_id.as_str())); // iws-ipp bind audit to the actual source node 2026-12-02-03-53
        assert_eq!(target_event.source_channel_id.as_deref(), Some("source")); // iws-ipp bind audit to the actual source channel 2026-12-02-03-53
        assert_eq!(target_event.edge_id.as_deref(), Some("source-target")); // iws-ipp bind audit to the declared edge 2026-12-02-03-53
        assert_eq!(root_event.incidence_number, target_event.incidence_number); // iws-ipp retain one trusted incidence through internal routing 2026-12-02-03-53
        assert!(node.router.pending.lock().unwrap().is_empty()); // iws-ipp confirm settled route keys are removed 2026-12-02-03-53
        let order = trace.order.lock().unwrap().clone(); // iws-ipp inspect policy, Object, and audit order 2026-12-02-03-53
        let position = |marker: &str| order.iter().position(|event| event == marker).unwrap(); // iws-ipp locate deterministic boundary transitions 2026-12-02-03-53
        assert!(position("policy:source") < position("object:source")); // iws-ipp require root policy before Object invocation 2026-12-02-03-53
        assert!(position("object:source") < position("audit:source:PreparedForDispatch")); // iws-ipp require Object completion before prepared audit 2026-12-02-03-53
        assert!(position("audit:source:PreparedForDispatch") < position("audit:source:RouteAccepted")); // iws-ipp require mandatory audit before route acceptance 2026-12-02-03-53
        assert!(position("audit:source:RouteAccepted") < position("policy:target")); // iws-ipp require route admission before target policy 2026-12-02-03-53
        assert!(position("policy:target") < position("object:target")); // iws-ipp require target policy before Object invocation 2026-12-02-03-53
        assert!(position("object:target") < position("audit:target:PreparedForDispatch")); // iws-ipp require target Object completion before audit 2026-12-02-03-53
        assert!(position("audit:target:PreparedForDispatch") < position("audit:target:DispatchCompleted")); // iws-ipp require target pre-dispatch audit before settlement 2026-12-02-03-53
        assert!(position("audit:target:DispatchCompleted") < position("audit:source:RouteCompleted")); // iws-ipp require target settlement before route completion 2026-12-02-03-53
        assert!(position("audit:source:RouteCompleted") < position("audit:source:DispatchCompleted")); // iws-ipp require route completion before root settlement 2026-12-02-03-53
    } // iws-ipp finish local and internal provenance characterization 2026-12-02-03-53

    #[tokio::test] // iws-ipp reject foreign routed incidence metadata before target dispatch 2026-12-02-05-05
    async fn foreign_incidence_header_is_rejected_before_target_dispatch() { // iws-ipp protect the local peer continuation boundary 2026-12-02-05-05
        let audit = Arc::new(Log::default()); // iws-ipp capture any route or dispatch audit attempt 2026-12-02-05-05
        let calls = Arc::new(Mutex::new(Vec::new())); // iws-ipp capture whether any Object receives the foreign continuation 2026-12-02-05-05
        let definition = definition(FlowMode::RequestScoped); // iws-ipp use the existing offline internal-route fixture 2026-12-02-05-05
        let bindings = ["source", "target"].into_iter().map(|channel| (channel.to_owned(), ChannelBinding { // iws-ipp bind deterministic source and target Objects 2026-12-02-05-05
            object: Arc::new(Echo(calls.clone())), policy: Arc::new(Allow), // iws-ipp record only actual Object dispatches 2026-12-02-05-05
        })).collect(); // iws-ipp finish offline route bindings 2026-12-02-05-05
        let node = RuntimeNode::build(&definition, bindings, audit.clone(), RoutingLimits { max_pending: 8, timeout: Duration::from_secs(2) }).unwrap(); // iws-ipp construct a bounded local peer route 2026-12-02-05-05
        let dispatcher = RoutingDispatcher { // iws-ipp exercise the real internal dispatch boundary 2026-12-02-05-05
            router: node.router.clone(), // iws-ipp use the node's installed route state 2026-12-02-05-05
            source_channel: "source".to_owned(), // iws-ipp bind the declared route source 2026-12-02-05-05
            policy: Arc::new(Allow), // iws-ipp keep this foreign-header test on the legacy policy fixture 2026-12-02-15-41
            routes: definition.internal_topology.as_ref().unwrap().edges.clone(), // iws-ipp preserve the installed internal edge 2026-12-02-05-05
        }; // iws-ipp finish the routing boundary fixture 2026-12-02-05-05
        let admitted = iws_ipp_incidence::Incidence::allocate().unwrap(); // iws-ipp create the trusted saved admission 2026-12-02-05-05
        let foreign = iws_ipp_incidence::Incidence::allocate().unwrap(); // iws-ipp create a distinct wire claim 2026-12-02-05-05
        let message = DispatchMessage { // iws-ipp model a peer envelope with a foreign incidence claim 2026-12-02-05-05
            incidence: admitted, // iws-ipp retain the Executor-owned admission privately 2026-12-02-05-05
            routing: serde_json::from_value::<IncidenceRoutingMetadata>(json!({"IPP_incidence": foreign.id().number()})).unwrap(), // iws-ipp decode the foreign wire claim before admission validation 2026-12-02-05-46
            flow: FlowIdentity::root(), // iws-ipp provide trusted local branch state without Object payload fields 2026-12-02-17-41
            context: InvocationContext { // iws-ipp keep the original Object-facing context free of flow identity 2026-12-02-05-05
                node_id: definition.node_id.clone(), // iws-ipp identify the local routing node 2026-12-02-05-05
                channel_id: "source".to_owned(), // iws-ipp identify the route's declared source channel 2026-12-02-05-05
                invocation_id: "root".to_owned(), // iws-ipp supply an ordinary invocation identifier 2026-12-02-05-05
                correlation_id: None, // iws-ipp avoid using correlation as flow identity 2026-12-02-05-05
                source: InputOrigin::Local, // iws-ipp mark the saved flow as a local root 2026-12-02-05-05
                source_node_id: None, // iws-ipp omit an upstream node for the root 2026-12-02-05-05
                source_channel_id: None, // iws-ipp omit an upstream channel for the root 2026-12-02-05-05
                edge_id: None, // iws-ipp omit an internal edge for the root 2026-12-02-05-05
            }, // iws-ipp finish the root invocation context 2026-12-02-05-05
            payload: json!({"value": 1}), // iws-ipp provide unchanged business output 2026-12-02-05-05
            encoded_payload: Vec::new(), // iws-ipp leave transport encoding outside this admission check 2026-12-02-05-05
            digest_algorithm: iws_ipp::definition::ChecksumAlgorithm::Sha256, // iws-ipp provide the declared offline checksum mode 2026-12-02-05-05
            output_digest: "fixture".to_owned(), // iws-ipp provide a bounded fixture digest 2026-12-02-05-05
            deadline: tokio::time::Instant::now() + Duration::from_secs(2), // iws-ipp bound the synthetic peer envelope's local wait 2026-12-02-18-53
        }; // iws-ipp finish the deliberately mismatched routed message 2026-12-02-05-05
        assert!(matches!(dispatcher.dispatch(message).await, Err(DispatchFault::Rejected))); // iws-ipp reject mismatch before route acceptance 2026-12-02-05-05
        assert!(calls.lock().unwrap().is_empty()); // iws-ipp prove no Object receives the foreign continuation 2026-12-02-05-05
        assert!(node.router.pending.lock().unwrap().is_empty()); // iws-ipp prove rejected identity reserves no route state 2026-12-02-05-05
        assert!(audit.0.lock().unwrap().is_empty()); // iws-ipp prove rejection occurs before dispatch audit 2026-12-02-05-05
    } // iws-ipp finish foreign continuation rejection regression 2026-12-02-05-05

    #[tokio::test] // iws-ipp reject a continuation bound to a foreign saved incidence 2026-12-02-17-44
    async fn foreign_return_identity_is_rejected_before_object_processing() { // iws-ipp verify the saved return contract guards the Object boundary 2026-12-02-17-44
        let definition = definition(FlowMode::RequestScoped); // iws-ipp use the existing bounded two-channel declaration 2026-12-02-17-44
        let calls = Arc::new(Mutex::new(Vec::<String>::new())); // iws-ipp observe any forbidden Object invocation 2026-12-02-17-44
        let bindings = ["source", "target"].into_iter().map(|channel| (channel.to_owned(), ChannelBinding { object: Arc::new(Echo(calls.clone())), policy: Arc::new(Allow) })).collect(); // iws-ipp bind deterministic offline channel handlers 2026-12-02-17-44
        let node = RuntimeNode::build(&definition, bindings, Arc::new(Log::default()), RoutingLimits { max_pending: 8, timeout: Duration::from_secs(2) }).unwrap(); // iws-ipp construct an isolated runtime without external services 2026-12-02-17-44
        let edge = definition.internal_topology.as_ref().unwrap().edges[0].clone(); // iws-ipp retain the exact installed route binding 2026-12-02-17-44
        let admitted = crate::records::Incidence::allocate().unwrap(); // iws-ipp supply the continuation's trusted incidence 2026-12-02-17-44
        let foreign = crate::records::Incidence::allocate().unwrap(); // iws-ipp bind the saved return contract to a different flow 2026-12-02-17-44
        let request_key = RequestKey { node_id: definition.node_id.clone(), channel_id: "source".to_owned(), invocation_id: "root".to_owned(), edge_id: edge.edge_id.clone(), correlation_id: Some("correlation".to_owned()) }; // iws-ipp keep the full request key in trusted state 2026-12-02-17-44
        let return_identity = RouteReturnIdentity::new(foreign.id(), BranchPath::root(), BranchPath::root(), request_key, AttemptIdentity::new(1).unwrap(), BindingVersion::for_edge(&edge).unwrap()); // iws-ipp model a foreign return with otherwise valid fields 2026-12-02-17-44
        let branch = return_identity.target_branch.clone(); // iws-ipp preserve the correct branch while isolating the incidence mismatch 2026-12-02-17-44
        let result = node.executor("target").unwrap().execute_continuation( // iws-ipp enter the real internal continuation guard 2026-12-02-17-44
            InvocationInput { // iws-ipp provide an ordinary internal Object request 2026-12-02-17-44
                context: InvocationContext { node_id: definition.node_id.clone(), channel_id: "target".to_owned(), invocation_id: "child".to_owned(), correlation_id: Some("correlation".to_owned()), source: InputOrigin::Internal, source_node_id: Some(definition.node_id.clone()), source_channel_id: Some("source".to_owned()), edge_id: Some(edge.edge_id.clone()) }, // iws-ipp preserve the declared source and edge qualifiers 2026-12-02-17-44
                payload: json!({"value": 1}), // iws-ipp provide unchanged business input 2026-12-02-17-44
                expected_digest: None, // iws-ipp let the Executor validate the ordinary payload 2026-12-02-17-44
            }, // iws-ipp finish internal continuation input 2026-12-02-17-44
            admitted, // iws-ipp bind the execution to the actual trusted flow 2026-12-02-17-44
            FlowIdentity { branch, parent_return: Some(return_identity) }, // iws-ipp retain the deliberately foreign return contract 2026-12-02-17-44
        ).await; // iws-ipp wait for return identity validation 2026-12-02-17-44
        assert!(matches!(result, Err(ExecuteFault::InvalidContext(detail)) if detail == "return_identity_mismatch")); // iws-ipp require an explicit typed rejection 2026-12-02-17-44
        assert!(calls.lock().unwrap().is_empty()); // iws-ipp prove foreign return state never reaches the Object 2026-12-02-17-44
    } // iws-ipp finish foreign return identity regression 2026-12-02-17-44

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

    struct DeadlineTarget { // iws-ipp finish an Object exactly when the test route deadline expires 2026-12-02-18-53
        started: Arc<tokio::sync::Notify>, // iws-ipp synchronize test time advancement with target admission 2026-12-02-18-53
        delay: Duration, // iws-ipp schedule target completion at the exact virtual deadline 2026-12-02-18-53
    } // iws-ipp finish exact-deadline Object fixture 2026-12-02-18-53

    #[async_trait] // iws-ipp implement deterministic target completion at expiry 2026-12-02-18-53
    impl ProcessingObject for DeadlineTarget { // iws-ipp exercise the runtime timeout race at the boundary 2026-12-02-18-53
        async fn process(&self, request: ObjectRequest) -> Result<Value, ObjectFault> { // iws-ipp expose a controlled local result 2026-12-02-18-53
            self.started.notify_one(); // iws-ipp signal that the route deadline is armed 2026-12-02-18-53
            tokio::time::sleep(self.delay).await; // iws-ipp make the target ready at the exact expiry 2026-12-02-18-53
            Ok(request.payload) // iws-ipp return ordinary business output without external effects 2026-12-02-18-53
        } // iws-ipp finish exact-deadline target processing 2026-12-02-18-53
    } // iws-ipp finish deadline target implementation 2026-12-02-18-53

    struct PausedTarget { // iws-ipp hold parallel route returns for an identity regression 2026-12-02-10-09
        arrivals: Arc<Semaphore>, // iws-ipp count independently admitted target calls 2026-12-02-10-09
        release: Arc<Semaphore>, // iws-ipp release held route calls after both arrive 2026-12-02-10-09
        invocation_ids: Arc<Mutex<Vec<String>>>, // iws-ipp capture generated child identities 2026-12-02-10-09
    } // iws-ipp finish the held target fixture 2026-12-02-10-09

    #[async_trait] // iws-ipp implement a deterministic held route target 2026-12-02-10-09
    impl ProcessingObject for PausedTarget { // iws-ipp capture request identities and hold completion 2026-12-02-10-09
        async fn process(&self, request: ObjectRequest) -> Result<Value, ObjectFault> { // iws-ipp pause each target until the test releases it 2026-12-02-10-09
            self.invocation_ids.lock().unwrap().push(request.context.invocation_id); // iws-ipp record each exact child invocation identity 2026-12-02-10-09
            self.arrivals.add_permits(1); // iws-ipp signal that one target request is pending 2026-12-02-10-09
            let permit = self.release.acquire().await.map_err(|_| ObjectFault { code: "TEST_RELEASE_CLOSED".to_owned() })?; // iws-ipp await controlled completion without a lost notification 2026-12-02-10-09
            permit.forget(); // iws-ipp consume exactly one test release permit 2026-12-02-10-09
            Ok(request.payload) // iws-ipp preserve the ordinary bounded test output 2026-12-02-10-09
        } // iws-ipp finish the held target request 2026-12-02-10-09
    } // iws-ipp finish the held target implementation 2026-12-02-10-09

    #[tokio::test] // iws-ipp reject delimiter aliasing across nested route identities 2026-12-02-10-09
    async fn nested_delimiter_ids_keep_parallel_route_returns_distinct() { // iws-ipp keep same-incidence fan-in requests independently addressable 2026-12-02-10-09
        let mut definition = definition(FlowMode::NonBlocking); // iws-ipp reuse the deterministic offline node declaration 2026-12-02-10-09
        let mut root = definition.channels[0].clone(); // iws-ipp create a shared fan-out source 2026-12-02-10-09
        root.channel_id = "root".to_owned(); // iws-ipp name the flow root channel 2026-12-02-10-09
        let mut left = root.clone(); // iws-ipp create the left branch channel 2026-12-02-10-09
        left.channel_id = "left".to_owned(); // iws-ipp bind the left branch identity 2026-12-02-10-09
        let mut right = root.clone(); // iws-ipp create the right branch channel 2026-12-02-10-09
        right.channel_id = "right".to_owned(); // iws-ipp bind the right branch identity 2026-12-02-10-09
        let mut middle = root.clone(); // iws-ipp create a common fan-in channel 2026-12-02-10-09
        middle.channel_id = "middle".to_owned(); // iws-ipp bind the common fan-in identity 2026-12-02-10-09
        let mut sink_channel = root.clone(); // iws-ipp create the held result channel 2026-12-02-10-09
        sink_channel.channel_id = "sink".to_owned(); // iws-ipp bind the held target identity 2026-12-02-10-09
        definition.channels = vec![root, left, right, middle, sink_channel]; // iws-ipp install a bounded acyclic fan-out/fan-in graph 2026-12-02-10-09
        let edge = |from: &str, to: &str, edge_id: &str| InternalEdge { // iws-ipp construct exact route identifiers for the regression 2026-12-02-10-09
            edge_id: edge_id.to_owned(), // iws-ipp preserve caller-selected route bytes exactly 2026-12-02-10-09
            from: Endpoint { channel_id: from.to_owned(), port: PortDirection::Output }, // iws-ipp bind the source channel endpoint 2026-12-02-10-09
            to: Endpoint { channel_id: to.to_owned(), port: PortDirection::Input }, // iws-ipp bind the target channel endpoint 2026-12-02-10-09
            mode: FlowMode::NonBlocking, // iws-ipp keep both same-incidence return attempts outstanding 2026-12-02-10-09
            timeout_ms: Some(1000), // iws-ipp bound each test route wait 2026-12-02-10-09
            return_to: None, // iws-ipp avoid callback behavior in this request-key regression 2026-12-02-10-09
        }; // iws-ipp finish the test route constructor 2026-12-02-10-09
        definition.internal_topology = Some(iws_ipp::definition::InternalTopology { // iws-ipp replace the single fixture edge with a fan-in path 2026-12-02-10-09
            edges: vec![ // iws-ipp define a deterministic acyclic path with colon-bearing identifiers 2026-12-02-10-09
                edge("root", "left", "a"), // iws-ipp create the first route prefix 2026-12-02-10-09
                edge("root", "right", "a:b"), // iws-ipp create the delimiter-bearing second prefix 2026-12-02-10-09
                edge("left", "middle", "b:c"), // iws-ipp make the first nested invocation concatenate to root:a:b:c 2026-12-02-10-09
                edge("right", "middle", "c"), // iws-ipp make the second nested invocation concatenate to the same legacy string 2026-12-02-10-09
                edge("middle", "sink", "middle-sink"), // iws-ipp hold both matching downstream request keys 2026-12-02-10-09
            ], // iws-ipp finish the fan-in route declarations 2026-12-02-10-09
        }); // iws-ipp finish the regression graph 2026-12-02-10-09
        let calls = Arc::new(Mutex::new(Vec::new())); // iws-ipp isolate ordinary echo-object observations 2026-12-02-10-09
        let mut bindings = ["root", "left", "right", "middle"].into_iter().map(|channel| (channel.to_owned(), ChannelBinding { object: Arc::new(Echo(calls.clone())), policy: Arc::new(Allow) })).collect::<BTreeMap<_, _>>(); // iws-ipp bind all unblocked channels to deterministic echo handlers 2026-12-02-10-09
        let sink = Arc::new(PausedTarget { arrivals: Arc::new(Semaphore::new(0)), release: Arc::new(Semaphore::new(0)), invocation_ids: Arc::new(Mutex::new(Vec::new())) }); // iws-ipp observe and hold both sink attempts 2026-12-02-10-09
        bindings.insert("sink".to_owned(), ChannelBinding { object: sink.clone(), policy: Arc::new(Allow) }); // iws-ipp install the controlled final target 2026-12-02-10-09
        let node = RuntimeNode::build(&definition, bindings, Arc::new(Log::default()), RoutingLimits { max_pending: 8, timeout: Duration::from_secs(2) }).unwrap(); // iws-ipp construct enough bounded capacity for the fan-in 2026-12-02-10-09
        let result = node.invoke("root", "root:request".to_owned(), Some("conversation:one".to_owned()), json!({"value": 1})).await.unwrap(); // iws-ipp begin one incidence with delimiter-bearing IDs 2026-12-02-10-09
        assert_eq!(result.dispatch_receipts.len(), 2); // iws-ipp confirm both root routes were accepted 2026-12-02-10-09
        let arrivals = tokio::time::timeout(Duration::from_secs(1), sink.arrivals.acquire_many(2)).await; // iws-ipp wait for both same-incidence results to reach the sink 2026-12-02-10-09
        let both_reached = match arrivals { // iws-ipp retain whether the pending return contracts stayed distinct 2026-12-02-10-09
            Ok(Ok(permits)) => { permits.forget(); true }, // iws-ipp consume both arrival signals only after success 2026-12-02-10-09
            _ => false, // iws-ipp keep the regression bounded when an alias rejects a route 2026-12-02-10-09
        }; // iws-ipp finish the bounded arrival observation 2026-12-02-10-09
        let sink_contracts = node.router.pending.lock().unwrap().iter().filter(|identity| identity.request_key.edge_id == "middle-sink").cloned().collect::<Vec<_>>(); // iws-ipp inspect the two live fan-out return contracts 2026-12-02-17-44
        let distinct_fanout_branches = sink_contracts.len() == 2 && sink_contracts[0].target_branch != sink_contracts[1].target_branch; // iws-ipp require each delegated sibling to retain its own branch 2026-12-02-17-44
        sink.release.add_permits(2); // iws-ipp unblock any accepted target before joining tasks 2026-12-02-10-09
        let drained = node.drain().await; // iws-ipp join all supervised route work and surface failures 2026-12-02-10-09
        assert!(both_reached, "both nested routes must retain distinct request identities"); // iws-ipp detect delimiter-based return-key aliasing 2026-12-02-10-09
        assert!(distinct_fanout_branches, "fan-out routes must retain distinct delegated branches"); // iws-ipp verify branch identity in live return state 2026-12-02-17-44
        assert!(drained.is_ok(), "an aliased return key must not fail the sibling route"); // iws-ipp require both bounded route tasks to settle 2026-12-02-10-09
        assert!(node.router.pending.lock().unwrap().is_empty()); // iws-ipp prove both return reservations were cleaned 2026-12-02-10-09
        let ids = sink.invocation_ids.lock().unwrap(); // iws-ipp inspect generated target request identifiers 2026-12-02-10-09
        assert_eq!(ids.len(), 2); // iws-ipp require both branches to execute the target 2026-12-02-10-09
        assert_ne!(ids[0], ids[1]); // iws-ipp forbid delimiter-joined child IDs from aliasing 2026-12-02-10-09
    } // iws-ipp finish the nested route identity regression 2026-12-02-10-09

    #[tokio::test] // iws-ipp verify identical request retries retain separate pending attempts 2026-12-02-17-41
    async fn same_request_attempts_do_not_alias_pending_routes() { // iws-ipp distinguish concurrent attempts for one exact request key 2026-12-02-17-41
        let definition = definition(FlowMode::NonBlocking); // iws-ipp use the existing bounded offline routing fixture 2026-12-02-17-41
        let arrivals = Arc::new(Semaphore::new(0)); // iws-ipp observe each pending target attempt 2026-12-02-17-41
        let release = Arc::new(Semaphore::new(0)); // iws-ipp hold both attempts until identity assertions finish 2026-12-02-17-41
        let calls = Arc::new(Mutex::new(Vec::<String>::new())); // iws-ipp keep the source Object deterministic 2026-12-02-17-41
        let bindings = BTreeMap::from([ // iws-ipp bind a source and a controlled route target 2026-12-02-17-41
            ("source".to_owned(), ChannelBinding { object: Arc::new(Echo(calls.clone())), policy: Arc::new(Allow) }), // iws-ipp provide the request-producing source 2026-12-02-17-41
            ("target".to_owned(), ChannelBinding { object: Arc::new(PausedTarget { arrivals: arrivals.clone(), release: release.clone(), invocation_ids: Arc::new(Mutex::new(Vec::new())) }), policy: Arc::new(Allow) }), // iws-ipp keep route attempts pending for observation 2026-12-02-17-41
        ]); // iws-ipp finish deterministic route bindings 2026-12-02-17-41
        let node = RuntimeNode::build(&definition, bindings, Arc::new(Log::default()), RoutingLimits { max_pending: 8, timeout: Duration::from_secs(2) }).unwrap(); // iws-ipp construct an isolated bounded router 2026-12-02-17-41
        let dispatcher = RoutingDispatcher { router: node.router.clone(), source_channel: "source".to_owned(), policy: Arc::new(Allow), routes: definition.internal_topology.as_ref().unwrap().edges.clone() }; // iws-ipp exercise the real dispatcher with the same request twice 2026-12-02-17-41
        let incidence = crate::records::Incidence::allocate().unwrap(); // iws-ipp bind both attempts to one trusted root admission 2026-12-02-17-41
        let message = DispatchMessage { // iws-ipp model two deliveries of one exact outgoing request 2026-12-02-17-41
            incidence: incidence.clone(), // iws-ipp preserve the same Executor-owned incidence 2026-12-02-17-41
            routing: IncidenceRoutingMetadata { incidence_id: incidence.id() }, // iws-ipp derive the peer header from the saved admission 2026-12-02-17-41
            flow: FlowIdentity::root(), // iws-ipp assign the root branch outside caller-controlled input 2026-12-02-17-41
            context: InvocationContext { node_id: definition.node_id.clone(), channel_id: "source".to_owned(), invocation_id: "same-invocation".to_owned(), correlation_id: Some("same-correlation".to_owned()), source: InputOrigin::Local, source_node_id: None, source_channel_id: None, edge_id: None }, // iws-ipp reuse every Section 5.8 request-key field exactly 2026-12-02-17-41
            payload: json!({"wait": true}), // iws-ipp provide unchanged Object business data 2026-12-02-17-41
            encoded_payload: Vec::new(), // iws-ipp leave transport encoding outside identity assertions 2026-12-02-17-41
            digest_algorithm: iws_ipp::definition::ChecksumAlgorithm::Sha256, // iws-ipp use the declaration's offline checksum mode 2026-12-02-17-41
            output_digest: "fixture".to_owned(), // iws-ipp use a non-sensitive deterministic test digest 2026-12-02-17-41
            deadline: tokio::time::Instant::now() + Duration::from_secs(2), // iws-ipp bound synthetic attempt settlement 2026-12-02-18-53
        }; // iws-ipp finish the identical request fixture 2026-12-02-17-41
        let first = dispatcher.dispatch(message.clone()).await.unwrap(); // iws-ipp admit the first attempt 2026-12-02-17-41
        assert!(first[0].accepted); // iws-ipp distinguish accepted delivery from target completion 2026-12-02-17-41
        let second = dispatcher.dispatch(message).await.unwrap(); // iws-ipp admit a retry without changing its request identity 2026-12-02-17-41
        assert!(second[0].accepted); // iws-ipp require attempt identity to prevent false duplicate rejection 2026-12-02-17-41
        let pending = node.router.pending.lock().unwrap().iter().cloned().collect::<Vec<_>>(); // iws-ipp inspect both saved return contracts before target completion 2026-12-02-17-41
        assert_eq!(pending.len(), 2); // iws-ipp keep both attempts independently addressable 2026-12-02-17-41
        assert_eq!(pending[0].request_key, pending[1].request_key); // iws-ipp preserve the complete Section 5.8 key across retries 2026-12-02-17-41
        assert_eq!(pending[0].operation_id, pending[1].operation_id); // iws-ipp keep logical operation identity stable across attempts 2026-12-02-17-41
        assert_ne!(pending[0].attempt_id, pending[1].attempt_id); // iws-ipp distinguish every individual dispatch attempt 2026-12-02-17-41
        assert_eq!(pending[0].source_branch, BranchPath::root()); // iws-ipp preserve the branch that owns the request 2026-12-02-17-41
        assert_eq!(pending[0].target_branch, BranchPath::root()); // iws-ipp preserve the root branch through one linear route 2026-12-02-17-44
        assert_eq!(pending[0].binding_version, pending[1].binding_version); // iws-ipp pin retries to the same installed edge revision 2026-12-02-17-41
        let arrivals = tokio::time::timeout(Duration::from_secs(1), arrivals.acquire_many(2)).await.unwrap().unwrap(); // iws-ipp verify both attempts reached the controlled target 2026-12-02-17-41
        arrivals.forget(); // iws-ipp consume only the two observed arrival permits 2026-12-02-17-41
        release.add_permits(2); // iws-ipp release both target attempts for supervised cleanup 2026-12-02-17-41
        node.drain().await.unwrap(); // iws-ipp require both dispatched tasks to settle and release capacity 2026-12-02-17-41
        assert!(node.router.pending.lock().unwrap().is_empty()); // iws-ipp verify settled attempt identities are removed 2026-12-02-17-41
        for identity in &pending { // iws-ipp inspect each retained terminal outcome after both route tasks settle 2026-12-02-18-53
            assert_eq!(node.router.pending.lock().unwrap().state(identity), Some(RouteAttemptState::Completed)); // iws-ipp verify each dispatched attempt completed at most once 2026-12-02-18-53
        } // iws-ipp finish normal route terminal-state assertions 2026-12-02-18-53
    } // iws-ipp finish identical-request attempt regression 2026-12-02-17-41

    #[test] // iws-ipp reject duplicate, foreign, and late route settlements 2026-12-02-18-53
    fn route_attempt_ledger_rejects_duplicate_foreign_and_late_returns() { // iws-ipp verify bounded one-time terminal transitions 2026-12-02-18-53
        let edge = definition(FlowMode::RequestScoped).internal_topology.unwrap().edges[0].clone(); // iws-ipp use one valid local route binding 2026-12-02-18-53
        let binding = BindingVersion::for_edge(&edge).unwrap(); // iws-ipp pin all test identities to the same installed edge 2026-12-02-18-53
        let incidence = crate::records::Incidence::allocate().unwrap(); // iws-ipp allocate the owning flow identity 2026-12-02-18-53
        let foreign_incidence = crate::records::Incidence::allocate().unwrap(); // iws-ipp model a return from another flow 2026-12-02-18-53
        let request_key = RequestKey { // iws-ipp preserve the complete Section 5.8 request tuple 2026-12-02-18-53
            node_id: "node".to_owned(), // iws-ipp identify the local router 2026-12-02-18-53
            channel_id: "source".to_owned(), // iws-ipp identify the request-owning channel 2026-12-02-18-53
            invocation_id: "invoke".to_owned(), // iws-ipp preserve the exact invocation identity 2026-12-02-18-53
            edge_id: edge.edge_id.clone(), // iws-ipp retain the selected route identity 2026-12-02-18-53
            correlation_id: Some("correlation".to_owned()), // iws-ipp preserve request correlation separately 2026-12-02-18-53
        }; // iws-ipp finish request key fixture 2026-12-02-18-53
        let first = RouteReturnIdentity::new(incidence.id(), BranchPath::root(), BranchPath::root(), request_key.clone(), AttemptIdentity::new(1).unwrap(), binding); // iws-ipp create the first route attempt 2026-12-02-18-53
        let retry = RouteReturnIdentity::new(incidence.id(), BranchPath::root(), BranchPath::root(), request_key.clone(), AttemptIdentity::new(2).unwrap(), binding); // iws-ipp create a distinct retry of the same operation 2026-12-02-18-53
        let foreign = RouteReturnIdentity::new(foreign_incidence.id(), BranchPath::root(), BranchPath::root(), request_key, AttemptIdentity::new(3).unwrap(), binding); // iws-ipp bind the foreign result to another incidence 2026-12-02-18-53
        let mut ledger = RouteAttemptLedger::new(1); // iws-ipp retain at most one terminal tombstone 2026-12-02-18-53
        ledger.register(first.clone()).unwrap(); // iws-ipp admit exactly one pending attempt 2026-12-02-18-53
        assert_eq!(ledger.register(first.clone()), Err(RouteStateError::AlreadyRegistered)); // iws-ipp reject a duplicate pending identity 2026-12-02-18-53
        assert_eq!(ledger.register(retry.clone()), Err(RouteStateError::CapacityExceeded)); // iws-ipp reject capacity overflow before settlement 2026-12-02-18-53
        assert_eq!(ledger.settle(&first, RouteAttemptState::Pending), Err(RouteStateError::InvalidTerminal)); // iws-ipp forbid reopening an admitted attempt 2026-12-02-18-53
        assert_eq!(ledger.settle(&foreign, RouteAttemptState::Completed), Err(RouteStateError::UnknownAttempt)); // iws-ipp reject foreign returns without selecting by matching request fields 2026-12-02-18-53
        assert_eq!(ledger.state(&first), Some(RouteAttemptState::Pending)); // iws-ipp keep the legitimate waiter unchanged after a foreign return 2026-12-02-18-53
        assert_eq!(ledger.pending_count(), 1); // iws-ipp preserve the legitimate attempt's capacity reservation 2026-12-02-18-53
        assert_eq!(ledger.settle(&first, RouteAttemptState::Completed), Ok(())); // iws-ipp commit the first terminal outcome 2026-12-02-18-53
        assert_eq!(ledger.state(&first), Some(RouteAttemptState::Completed)); // iws-ipp retain its bounded terminal tombstone 2026-12-02-18-53
        assert_eq!(ledger.settle(&first, RouteAttemptState::Failed), Err(RouteStateError::AlreadySettled)); // iws-ipp reject duplicate terminal settlement 2026-12-02-18-53
        ledger.register(retry.clone()).unwrap(); // iws-ipp reuse active capacity for a distinct attempt 2026-12-02-18-53
        assert_eq!(ledger.settle(&retry, RouteAttemptState::Failed), Ok(())); // iws-ipp record the retry's independent terminal outcome 2026-12-02-18-53
        assert_eq!(ledger.state(&first), None); // iws-ipp evict only the oldest bounded tombstone 2026-12-02-18-53
        assert_eq!(ledger.settle(&first, RouteAttemptState::Completed), Err(RouteStateError::UnknownAttempt)); // iws-ipp reject a late result after tombstone eviction 2026-12-02-18-53
        assert_eq!(ledger.len(), 0); // iws-ipp count no terminal tombstones as pending work 2026-12-02-18-53
        assert!(ledger.is_empty()); // iws-ipp prove all active capacity has been released 2026-12-02-18-53
    } // iws-ipp finish one-time settlement regression 2026-12-02-18-53

    #[test] // iws-ipp verify branch, attempt, and binding revisions remain distinct 2026-12-02-17-41
    fn route_return_identity_separates_branch_retry_and_binding_version() { // iws-ipp check stable operation and complete return identity 2026-12-02-17-41
        let edge = definition(FlowMode::RequestScoped).internal_topology.unwrap().edges[0].clone(); // iws-ipp use one canonical installed edge contract 2026-12-02-17-41
        let mut revised_edge = edge.clone(); // iws-ipp model one applicable binding revision 2026-12-02-17-41
        revised_edge.timeout_ms = Some(2_000); // iws-ipp change a bound field without editing static IPP data 2026-12-02-17-41
        let binding_version = BindingVersion::for_edge(&edge).unwrap(); // iws-ipp fingerprint the first exact edge binding 2026-12-02-17-41
        let revised_binding_version = BindingVersion::for_edge(&revised_edge).unwrap(); // iws-ipp fingerprint the changed edge binding 2026-12-02-17-41
        assert_ne!(binding_version, revised_binding_version); // iws-ipp require changed binding contracts to differ 2026-12-02-17-41
        let incidence = crate::records::Incidence::allocate().unwrap(); // iws-ipp allocate one trusted flow identity for comparisons 2026-12-02-17-41
        let request_key = RequestKey { node_id: "node".to_owned(), channel_id: "source".to_owned(), invocation_id: "invoke:1".to_owned(), edge_id: edge.edge_id.clone(), correlation_id: Some("corr:1".to_owned()) }; // iws-ipp preserve exact strings as separate key fields 2026-12-02-17-41
        let left_branch = BranchPath::root().child("left:review").unwrap(); // iws-ipp retain delimiter-bearing branch segments exactly 2026-12-02-17-41
        let right_branch = BranchPath::root().child("right").unwrap(); // iws-ipp create a sibling branch for collision checks 2026-12-02-17-41
        let left_target_branch = left_branch.child(edge.edge_id.clone()).unwrap(); // iws-ipp name the delegated branch from the exact route edge 2026-12-02-17-44
        let right_target_branch = right_branch.child(edge.edge_id.clone()).unwrap(); // iws-ipp retain a distinct sibling target branch 2026-12-02-17-44
        let first = RouteReturnIdentity::new(incidence.id(), left_branch.clone(), left_target_branch.clone(), request_key.clone(), AttemptIdentity::new(1).unwrap(), binding_version); // iws-ipp create the first saved attempt contract 2026-12-02-17-44
        let retry = RouteReturnIdentity::new(incidence.id(), left_branch.clone(), left_target_branch.clone(), request_key.clone(), AttemptIdentity::new(2).unwrap(), binding_version); // iws-ipp preserve operation identity while changing attempt 2026-12-02-17-44
        let rebound = RouteReturnIdentity::new(incidence.id(), left_branch, left_target_branch, request_key.clone(), AttemptIdentity::new(3).unwrap(), revised_binding_version); // iws-ipp retain the same operation across a binding change 2026-12-02-17-44
        let other_branch = RouteReturnIdentity::new(incidence.id(), right_branch, right_target_branch, request_key, AttemptIdentity::new(4).unwrap(), binding_version); // iws-ipp bind an otherwise identical request to a sibling branch 2026-12-02-17-44
        assert_eq!(first.operation_id, retry.operation_id); // iws-ipp keep operation identity stable across retries 2026-12-02-17-41
        assert_ne!(first, retry); // iws-ipp include attempt identity in the complete return contract 2026-12-02-17-41
        assert_eq!(first.operation_id, rebound.operation_id); // iws-ipp keep the logical operation separate from binding version 2026-12-02-17-41
        assert_ne!(first, rebound); // iws-ipp include the applicable binding version in return identity 2026-12-02-17-41
        assert_ne!(first.operation_id, other_branch.operation_id); // iws-ipp prevent sibling branches from sharing an operation ID 2026-12-02-17-41
        assert_ne!(first, other_branch); // iws-ipp keep complete branch return state distinct 2026-12-02-17-41
    } // iws-ipp finish branch, retry, and binding identity regression 2026-12-02-17-41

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

    #[tokio::test] // iws-ipp settle cancelled requests and release their route capacity 2026-12-02-18-53
    async fn request_scoped_cancel_on_drop_settles_and_releases_capacity() { // iws-ipp verify cancellation is local, terminal, and bounded 2026-12-02-18-53
        let started = Arc::new(tokio::sync::Notify::new()); // iws-ipp observe target admission before cancelling its source 2026-12-02-18-53
        let release = Arc::new(tokio::sync::Notify::new()); // iws-ipp hold the target until the source future is dropped 2026-12-02-18-53
        let audit = Arc::new(Log::default()); // iws-ipp inspect the terminal route audit outcome 2026-12-02-18-53
        let calls = Arc::new(Mutex::new(Vec::new())); // iws-ipp record local Object activity only 2026-12-02-18-53
        let bindings = BTreeMap::from([ // iws-ipp construct one request-scoped source and target 2026-12-02-18-53
            ("source".to_owned(), ChannelBinding { object: Arc::new(Echo(calls.clone())), policy: Arc::new(Allow) }), // iws-ipp keep source behavior deterministic 2026-12-02-18-53
            ("target".to_owned(), ChannelBinding { object: Arc::new(Controlled { started: started.clone(), release: release.clone() }), policy: Arc::new(Allow) }), // iws-ipp pause target completion for cancellation 2026-12-02-18-53
        ]); // iws-ipp finish route bindings 2026-12-02-18-53
        let node = RuntimeNode::build( // iws-ipp constrain the test to one active attempt 2026-12-02-18-53
            &definition(FlowMode::RequestScoped), // iws-ipp use the supported request-local wait mode 2026-12-02-18-53
            bindings, // iws-ipp install both local processing objects 2026-12-02-18-53
            audit.clone(), // iws-ipp retain route terminal evidence 2026-12-02-18-53
            RoutingLimits { max_pending: 1, timeout: Duration::from_secs(2) }, // iws-ipp bound active work and route lifetime 2026-12-02-18-53
        ).unwrap(); // iws-ipp require valid offline construction 2026-12-02-18-53
        let waiting_node = node.clone(); // iws-ipp retain the runtime while the source invocation is pending 2026-12-02-18-53
        let waiting = tokio::spawn(async move { // iws-ipp isolate the invocation future for deterministic cancellation 2026-12-02-18-53
            waiting_node.invoke("source", "cancelled".to_owned(), Some("session".to_owned()), json!({"wait": true})).await // iws-ipp admit one held local route 2026-12-02-18-53
        }); // iws-ipp start the request-scoped invocation 2026-12-02-18-53
        tokio::time::timeout(Duration::from_secs(1), started.notified()).await.unwrap(); // iws-ipp wait until the target is actually pending 2026-12-02-18-53
        let key = node.router.pending.lock().unwrap().iter().next().cloned().unwrap(); // iws-ipp capture the exact active attempt identity 2026-12-02-18-53
        assert_eq!(node.router.pending.lock().unwrap().state(&key), Some(RouteAttemptState::Pending)); // iws-ipp verify one pending state before cancellation 2026-12-02-18-53
        assert_eq!(node.router.capacity.available_permits(), 0); // iws-ipp prove the live route owns its capacity permit 2026-12-02-18-53
        waiting.abort(); // iws-ipp drop the caller's local wait without claiming remote rollback 2026-12-02-18-53
        assert!(waiting.await.unwrap_err().is_cancelled()); // iws-ipp confirm the local future was cancelled 2026-12-02-18-53
        node.drain().await.unwrap(); // iws-ipp join the asynchronous cancellation audit append 2026-12-02-18-53
        assert_eq!(node.router.pending.lock().unwrap().state(&key), Some(RouteAttemptState::Cancelled)); // iws-ipp retain one cancelled terminal outcome 2026-12-02-18-53
        assert_eq!(node.router.pending.lock().unwrap().len(), 0); // iws-ipp release pending capacity after drop 2026-12-02-18-53
        assert_eq!(node.router.capacity.available_permits(), 1); // iws-ipp verify the semaphore permit returned 2026-12-02-18-53
        assert!(audit.0.lock().unwrap().contains(&AuditStage::RouteCancelled)); // iws-ipp require cancellation to reach the audit boundary 2026-12-02-18-53
        let retry = node.invoke("source", "after-cancel".to_owned(), None, json!({"wait": false})).await.unwrap(); // iws-ipp prove capacity admits later work 2026-12-02-18-53
        assert_eq!(retry.output, json!({"wait": false})); // iws-ipp preserve the ordinary successful output 2026-12-02-18-53
        node.drain().await.unwrap(); // iws-ipp settle the retry's internal route 2026-12-02-18-53
        assert!(node.router.pending.lock().unwrap().is_empty()); // iws-ipp leave no active route records 2026-12-02-18-53
    } // iws-ipp finish cancellation-on-drop and capacity regression 2026-12-02-18-53

    #[tokio::test(start_paused = true)] // iws-ipp control the exact monotonic deadline boundary 2026-12-02-18-53
    async fn request_scoped_deadline_wins_at_exact_expiry() { // iws-ipp reject a result that becomes ready at expiry 2026-12-02-18-53
        let started = Arc::new(tokio::sync::Notify::new()); // iws-ipp observe the target before advancing virtual time 2026-12-02-18-53
        let audit = Arc::new(Log::default()); // iws-ipp inspect the terminal route stage 2026-12-02-18-53
        let calls = Arc::new(Mutex::new(Vec::new())); // iws-ipp record local source invocation only 2026-12-02-18-53
        let bindings = BTreeMap::from([ // iws-ipp construct a source and exact-deadline target 2026-12-02-18-53
            ("source".to_owned(), ChannelBinding { object: Arc::new(Echo(calls.clone())), policy: Arc::new(Allow) }), // iws-ipp retain deterministic source output 2026-12-02-18-53
            ("target".to_owned(), ChannelBinding { object: Arc::new(DeadlineTarget { started: started.clone(), delay: Duration::from_secs(1) }), policy: Arc::new(Allow) }), // iws-ipp complete target processing exactly at its declared deadline 2026-12-02-18-53
        ]); // iws-ipp finish deadline test bindings 2026-12-02-18-53
        let node = RuntimeNode::build( // iws-ipp construct a bounded request-scoped runtime 2026-12-02-18-53
            &definition(FlowMode::RequestScoped), // iws-ipp use a route declaring a one-second timeout 2026-12-02-18-53
            bindings, // iws-ipp install deterministic local Objects 2026-12-02-18-53
            audit.clone(), // iws-ipp preserve route audit evidence 2026-12-02-18-53
            RoutingLimits { max_pending: 1, timeout: Duration::from_secs(2) }, // iws-ipp keep runtime timeout looser than the edge timeout 2026-12-02-18-53
        ).unwrap(); // iws-ipp require valid offline construction 2026-12-02-18-53
        let waiting_node = node.clone(); // iws-ipp retain runtime state for the spawned invocation 2026-12-02-18-53
        let waiting = tokio::spawn(async move { // iws-ipp let target and route timer race at one virtual instant 2026-12-02-18-53
            waiting_node.invoke("source", "deadline".to_owned(), None, json!({"value": 1})).await // iws-ipp start one admitted request 2026-12-02-18-53
        }); // iws-ipp start deterministic route work 2026-12-02-18-53
        tokio::time::timeout(Duration::from_secs(10), started.notified()).await.unwrap(); // iws-ipp wait while virtual time remains before expiry 2026-12-02-18-53
        let key = node.router.pending.lock().unwrap().iter().next().cloned().unwrap(); // iws-ipp capture the live route attempt 2026-12-02-18-53
        tokio::time::advance(Duration::from_secs(1)).await; // iws-ipp move target readiness to exactly the route deadline 2026-12-02-18-53
        let result = waiting.await.unwrap(); // iws-ipp observe local request settlement at the boundary 2026-12-02-18-53
        assert!(matches!(result, Err(ExecuteFault::Dispatch(DispatchFault::Unavailable)))); // iws-ipp require timeout to win against equal-time completion 2026-12-02-18-53
        node.drain().await.unwrap(); // iws-ipp ensure any supervised audit work has settled 2026-12-02-18-53
        assert_eq!(node.router.pending.lock().unwrap().state(&key), Some(RouteAttemptState::TimedOut)); // iws-ipp retain explicit deadline settlement 2026-12-02-18-53
        assert_eq!(node.router.capacity.available_permits(), 1); // iws-ipp prove timeout releases the route permit 2026-12-02-18-53
        assert!(audit.0.lock().unwrap().contains(&AuditStage::RouteTimedOut)); // iws-ipp require a timeout audit stage 2026-12-02-18-53
    } // iws-ipp finish exact-expiry race regression 2026-12-02-18-53

    #[tokio::test] // iws-ipp characterize bounded request-scoped route saturation 2026-12-02-03-53
    async fn request_scoped_route_saturation_releases_pending_capacity() { // iws-ipp verify saturation and cleanup at RuntimeNode::invoke 2026-12-02-03-53
        let started = Arc::new(tokio::sync::Notify::new()); // iws-ipp signal when the held target begins 2026-12-02-03-53
        let release = Arc::new(tokio::sync::Notify::new()); // iws-ipp control completion of the held target 2026-12-02-03-53
        let calls = Arc::new(Mutex::new(Vec::new())); // iws-ipp record the source and target object calls 2026-12-02-03-53
        let bindings = BTreeMap::from([ // iws-ipp bind the source and request-scoped target 2026-12-02-03-53
            ("source".to_owned(), ChannelBinding { object: Arc::new(Echo(calls.clone())), policy: Arc::new(Allow) }), // iws-ipp keep the source deterministic 2026-12-02-03-53
            ("target".to_owned(), ChannelBinding { object: Arc::new(Controlled { started: started.clone(), release: release.clone() }), policy: Arc::new(Allow) }), // iws-ipp pause the active route target 2026-12-02-03-53
        ]); // iws-ipp finish the test bindings 2026-12-02-03-53
        let node = RuntimeNode::build( // iws-ipp construct a single-slot route queue 2026-12-02-03-53
            &definition(FlowMode::RequestScoped), // iws-ipp reuse the offline route declaration 2026-12-02-03-53
            bindings, // iws-ipp install the deterministic Object bindings 2026-12-02-03-53
            Arc::new(Log::default()), // iws-ipp keep audit storage isolated to this fixture 2026-12-02-03-53
            RoutingLimits { max_pending: 1, timeout: Duration::from_secs(2) }, // iws-ipp allow exactly one pending route 2026-12-02-03-53
        ) // iws-ipp finish bounded RuntimeNode construction 2026-12-02-03-53
        .unwrap(); // iws-ipp require valid offline construction 2026-12-02-03-53
        let waiting_node = node.clone(); // iws-ipp run the held request independently 2026-12-02-03-53
        let waiting = tokio::spawn(async move { // iws-ipp retain the first route while the target waits 2026-12-02-03-53
            waiting_node.invoke("source", "held".to_owned(), Some("session".to_owned()), json!({"wait": true})).await // iws-ipp occupy the only pending route slot 2026-12-02-03-53
        }); // iws-ipp start the first request-scoped route 2026-12-02-03-53
        tokio::time::timeout(Duration::from_secs(1), started.notified()).await.unwrap(); // iws-ipp wait until the route consumes capacity 2026-12-02-03-53
        let rejected = node.invoke("source", "overflow".to_owned(), Some("session".to_owned()), json!({"wait": false})).await; // iws-ipp attempt a second route while saturated 2026-12-02-03-53
        assert!(matches!(rejected, Err(ExecuteFault::Dispatch(DispatchFault::Rejected)))); // iws-ipp require an explicit capacity rejection 2026-12-02-03-53
        assert_eq!(node.router.pending.lock().unwrap().len(), 1); // iws-ipp ensure rejection adds no leaked pending key 2026-12-02-03-53
        release.notify_one(); // iws-ipp allow the first routed request to settle 2026-12-02-03-53
        let completed = waiting.await.unwrap().unwrap(); // iws-ipp require successful settlement of the held route 2026-12-02-03-53
        assert_eq!(completed.output, json!({"wait": true})); // iws-ipp preserve the held root's ordinary output 2026-12-02-03-53
        assert!(node.router.pending.lock().unwrap().is_empty()); // iws-ipp confirm settlement removes its pending route key 2026-12-02-03-53
        let retry = node.invoke("source", "retry".to_owned(), None, json!({"wait": false})).await.unwrap(); // iws-ipp prove route capacity is released after settlement 2026-12-02-03-53
        assert_eq!(retry.output, json!({"wait": false})); // iws-ipp preserve the retry's ordinary output 2026-12-02-03-53
        assert!(node.router.pending.lock().unwrap().is_empty()); // iws-ipp confirm the successful retry also cleans pending state 2026-12-02-03-53
        node.drain().await.unwrap(); // iws-ipp verify no supervised route task remains 2026-12-02-03-53
    } // iws-ipp finish route saturation and cleanup characterization 2026-12-02-03-53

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
