use std::future::Future; // iws-ipp scope committed Agent effect authority to the tool future 2026-12-02-21-02
use std::sync::Arc; // iws-ipp share the committed effect lease with bound-service admission 2026-12-02-21-02
use std::time::{SystemTime, UNIX_EPOCH}; // iws-ipp timestamp scoped Agent effect decisions 2026-12-02-15-02

use sha2::{Digest, Sha256}; // iws-ipp derive content-free effect event identities 2026-12-02-15-02

use crate::authorization::{ // iws-ipp build Executor-owned tool authorization requests 2026-12-02-15-02
    AuthorizationRequest, EffectReservation, // iws-ipp bind Agent effect state to the current tool proposal 2026-12-02-17-44
    GrantDecisionEvidence, GrantFault, GrantOperation, ResourcePath, // iws-ipp retain structured scope and terminal grant evidence 2026-12-02-15-02
}; // iws-ipp finish scoped authorization imports 2026-12-02-15-02
use crate::executor::{ACTIVE_OBJECT_CALL, ActiveObjectCall}; // iws-ipp read only the current trusted Executor call 2026-12-02-15-02
use crate::ports::{AuditEvent, AuditStage, AuditStore, PolicyFault}; // iws-ipp persist grant decisions at Agent and target service boundaries 2026-12-02-21-51

pub struct ActiveAgentToolEffect { // iws-ipp pin an effect reservation until local provider settlement 2026-12-02-15-02
    active: ActiveObjectCall, // iws-ipp retain the Executor-owned admission binding 2026-12-02-15-02
    reservation: EffectReservation, // iws-ipp hold the exact branch/resource reservation 2026-12-02-15-02
    tool_call_id: String, // iws-ipp correlate recheck outcomes without exposing them to the model 2026-12-02-15-02
    arguments_digest: String, // iws-ipp audit only the validated argument digest 2026-12-02-15-02
} // iws-ipp finish the private effect binding 2026-12-02-15-02

impl ActiveAgentToolEffect { // iws-ipp revalidate the bound grant immediately before dispatch 2026-12-02-15-02
    pub async fn commit(&mut self) -> Result<(), PolicyFault> { // iws-ipp spend the reservation only after final Agent checks 2026-12-02-15-02
        match self.reservation.commit() { // iws-ipp atomically recheck expiry, revocation, scope, and budget 2026-12-02-15-02
            Ok(()) => Ok(()), // iws-ipp retain the active lease until this value is dropped 2026-12-02-15-02
            Err(fault) => { // iws-ipp record a grant change that won before provider dispatch 2026-12-02-15-02
                let evidence = self.reservation.denied_evidence(fault); // iws-ipp bind the denial to the saved authorization request 2026-12-02-15-02
                append_policy_event( // iws-ipp require append-only evidence for the final denial 2026-12-02-15-02
                    &self.active, // iws-ipp retain the original Executor incidence and context 2026-12-02-15-02
                    &self.tool_call_id, // iws-ipp identify the same proposed call 2026-12-02-15-02
                    &self.arguments_digest, // iws-ipp omit raw model arguments from audit 2026-12-02-15-02
                    AuditStage::PolicyDenied, // iws-ipp distinguish terminal grant denial from allow 2026-12-02-15-02
                    "IPP_AGENT_TOOL_GRANT_DENIED", // iws-ipp use a fixed bounded denial code 2026-12-02-15-02
                    Some(evidence.clone()), // iws-ipp preserve the effective scope and reason 2026-12-02-15-02
                ) // iws-ipp finish denial evidence construction 2026-12-02-15-02
                .await?; // iws-ipp prevent dispatch if audit persistence fails 2026-12-02-15-02
                if fault == GrantFault::Unavailable { // iws-ipp distinguish grant-state failure from ordinary denial 2026-12-02-15-02
                    Err(PolicyFault::Unavailable) // iws-ipp fail closed when grant state is unavailable 2026-12-02-15-02
                } else { // iws-ipp preserve typed expiry, revocation, or budget denial 2026-12-02-15-02
                    Err(PolicyFault::GrantDenied(evidence)) // iws-ipp return the scoped denial to the Agent guard 2026-12-02-15-02
                } // iws-ipp finish commit fault mapping 2026-12-02-15-02
            } // iws-ipp finish rejected effect commit 2026-12-02-15-02
        } // iws-ipp finish final grant check 2026-12-02-15-02
    } // iws-ipp finish ActiveAgentToolEffect::commit 2026-12-02-15-02

    pub(crate) async fn authorize_bound_service( // iws-ipp recheck the committed tool scope at each trusted service boundary 2026-12-02-21-51
        &self, // iws-ipp retain the original committed Agent effect 2026-12-02-21-51
        context: &crate::records::InvocationContext, // iws-ipp attribute evidence to the exact target service invocation 2026-12-02-21-51
        audit: Arc<dyn AuditStore>, // iws-ipp append through the target Executor's audit boundary 2026-12-02-21-51
    ) -> Result<(), PolicyFault> { // iws-ipp preserve typed service-admission failures 2026-12-02-21-51
        if let Err(fault) = self.reservation.recheck_committed() { // iws-ipp reject a grant revoked or expired before service admission 2026-12-02-21-02
            return self.reject_bound_service(fault, context, audit).await; // iws-ipp persist the denial before target Object invocation 2026-12-02-21-51
        } // iws-ipp finish initial bound-service grant check 2026-12-02-21-02
        self.append_bound_service_policy_event( // iws-ipp audit the exact tool grant at the target service boundary 2026-12-02-21-51
            context, // iws-ipp bind the decision to this service invocation, not only its Agent parent 2026-12-02-21-51
            Arc::clone(&audit), // iws-ipp preserve the target audit port for the final denial check 2026-12-02-21-51
            AuditStage::PolicyAllowed, // iws-ipp distinguish service grant evidence from execution results 2026-12-02-21-51
            "IPP_AGENT_TOOL_SERVICE_GRANT_ALLOWED", // iws-ipp use a bounded service-boundary decision code 2026-12-02-21-51
            Some(self.reservation.allowed_evidence()), // iws-ipp retain the exact committed resource and branch 2026-12-02-21-51
        ) // iws-ipp finish bound-service allow evidence 2026-12-02-21-51
        .await?; // iws-ipp require target audit persistence before the final live check 2026-12-02-21-51
        match self.reservation.recheck_committed() { // iws-ipp close the audit-await race before Object invocation 2026-12-02-21-02
            Ok(()) => Ok(()), // iws-ipp admit only while the same committed scope remains current 2026-12-02-21-02
            Err(fault) => self.reject_bound_service(fault, context, audit).await, // iws-ipp reject changes that win during audit persistence 2026-12-02-21-51
        } // iws-ipp finish final bound-service grant check 2026-12-02-21-02
    } // iws-ipp finish bound-service authorization check 2026-12-02-21-02

    async fn reject_bound_service( // iws-ipp record and return a failed service-boundary recheck 2026-12-02-21-51
        &self, // iws-ipp retain the exact committed effect lease 2026-12-02-21-51
        fault: GrantFault, // iws-ipp preserve the current grant failure 2026-12-02-21-51
        context: &crate::records::InvocationContext, // iws-ipp identify the target service invocation 2026-12-02-21-51
        audit: Arc<dyn AuditStore>, // iws-ipp record denial on the target's audit boundary 2026-12-02-21-51
    ) -> Result<(), PolicyFault> { // iws-ipp fail closed on denied service admission 2026-12-02-21-51
        let evidence = self.reservation.denied_evidence(fault); // iws-ipp preserve the exact scope and grant-failure reason 2026-12-02-21-02
        self.append_bound_service_policy_event( // iws-ipp require target-bound denial evidence before Object execution is withheld 2026-12-02-21-51
            context, // iws-ipp identify the exact target service invocation 2026-12-02-21-51
            audit, // iws-ipp preserve the target Executor's audit ownership 2026-12-02-21-51
            AuditStage::PolicyDenied, // iws-ipp classify the failed service grant recheck 2026-12-02-21-51
            "IPP_AGENT_TOOL_SERVICE_GRANT_DENIED", // iws-ipp use a bounded service-boundary denial code 2026-12-02-21-51
            Some(evidence.clone()), // iws-ipp retain the structured denial evidence 2026-12-02-21-51
        ) // iws-ipp finish bound-service denial evidence 2026-12-02-21-51
        .await?; // iws-ipp fail closed if the denial cannot be persisted 2026-12-02-21-51
        if fault == GrantFault::Unavailable { // iws-ipp distinguish policy-state failure from ordinary denial 2026-12-02-21-02
            Err(PolicyFault::Unavailable) // iws-ipp preserve the unavailable grant-service outcome 2026-12-02-21-02
        } else { // iws-ipp retain an auditable typed denial for revoked or expired grants 2026-12-02-21-02
            Err(PolicyFault::GrantDenied(evidence)) // iws-ipp prevent target invocation under a stale grant 2026-12-02-21-02
        } // iws-ipp finish bound-service grant-fault mapping 2026-12-02-21-02
    } // iws-ipp finish bound-service denial handling 2026-12-02-21-02

    async fn append_bound_service_policy_event( // iws-ipp bind decision evidence to each unique target service invocation 2026-12-02-21-51
        &self, // iws-ipp retain the original Agent effect lease and proposal identity 2026-12-02-21-51
        context: &crate::records::InvocationContext, // iws-ipp use target-owned source qualifiers and invocation ID 2026-12-02-21-51
        audit: Arc<dyn AuditStore>, // iws-ipp append to the target Executor's audit store 2026-12-02-21-51
        stage: AuditStage, // iws-ipp distinguish current allow and denial decisions 2026-12-02-21-51
        detail_code: &str, // iws-ipp keep the decision code bounded and stable 2026-12-02-21-51
        evidence: Option<GrantDecisionEvidence>, // iws-ipp preserve the immutable Agent tool scope 2026-12-02-21-51
    ) -> Result<(), PolicyFault> { // iws-ipp propagate audit unavailability before target execution 2026-12-02-21-51
        let mut active = self.active.clone(); // iws-ipp retain the Executor-assigned incidence and deadline 2026-12-02-21-51
        active.node = context.node_id.clone(); // iws-ipp attribute the policy event to the bound target node 2026-12-02-21-51
        active.channel = context.channel_id.clone(); // iws-ipp attribute the policy event to the bound target channel 2026-12-02-21-51
        active.context = context.clone(); // iws-ipp bind event identity to the target invocation and correlation 2026-12-02-21-51
        active.audit = audit; // iws-ipp use the target Executor's append-only audit port 2026-12-02-21-51
        append_policy_event( // iws-ipp reuse bounded policy event encoding with target-owned identity 2026-12-02-21-51
            &active, // iws-ipp preserve the saved incidence and inherited deadline 2026-12-02-21-51
            &self.tool_call_id, // iws-ipp correlate the Agent effect that authorized this service 2026-12-02-21-51
            &self.arguments_digest, // iws-ipp store only the validated Agent argument digest 2026-12-02-21-51
            stage, // iws-ipp persist the current grant decision at the service boundary 2026-12-02-21-51
            detail_code, // iws-ipp distinguish the service grant outcome 2026-12-02-21-51
            evidence, // iws-ipp retain the exact authorized resource and reason 2026-12-02-21-51
        ) // iws-ipp finish target-bound policy event encoding 2026-12-02-21-51
        .await // iws-ipp require target audit persistence before Object processing 2026-12-02-21-51
    } // iws-ipp finish target-bound service policy evidence 2026-12-02-21-51
} // iws-ipp finish the held tool effect API 2026-12-02-15-02

tokio::task_local! { // iws-ipp keep the active effect scope on the trusted Agent provider future 2026-12-02-21-02
    static ACTIVE_AGENT_TOOL_EFFECT: Arc<ActiveAgentToolEffect>; // iws-ipp expose no tool authority through Agent payload or prompt 2026-12-02-21-02
} // iws-ipp finish task-local service authorization binding 2026-12-02-21-02

pub async fn with_active_agent_tool_effect<F>( // iws-ipp bind the committed effect lease around provider execution 2026-12-02-21-02
    effect: Option<Arc<ActiveAgentToolEffect>>, // iws-ipp preserve legacy providers without synthetic grant state 2026-12-02-21-02
    future: F, // iws-ipp scope the exact future that may enter a bound service 2026-12-02-21-02
) -> F::Output // iws-ipp return the provider's original result type 2026-12-02-21-02
where // iws-ipp constrain the scoped provider future 2026-12-02-21-02
    F: Future, // iws-ipp avoid imposing new provider or runtime traits 2026-12-02-21-02
{ // iws-ipp begin task-local effect scope 2026-12-02-21-02
    match effect { // iws-ipp retain compatibility when no grant-aware effect was reserved 2026-12-02-21-02
        Some(effect) => ACTIVE_AGENT_TOOL_EFFECT.scope(effect, future).await, // iws-ipp make the opaque committed lease available only inside this tool call 2026-12-02-21-02
        None => future.await, // iws-ipp preserve existing legacy PolicyGuard behavior 2026-12-02-21-02
    } // iws-ipp finish scoped provider future 2026-12-02-21-02
} // iws-ipp finish active Agent effect scope helper 2026-12-02-21-02

pub(crate) fn current_active_agent_tool_effect() -> Option<Arc<ActiveAgentToolEffect>> { // iws-ipp transfer only the current tool lease into a bound Executor continuation 2026-12-02-21-02
    ACTIVE_AGENT_TOOL_EFFECT.try_with(Arc::clone).ok() // iws-ipp reject caller-selected or absent service authority by construction 2026-12-02-21-02
} // iws-ipp finish trusted service lease lookup 2026-12-02-21-02

pub async fn reserve_active_agent_tool_effect( // iws-ipp resolve Agent tool authority from the Executor task local 2026-12-02-15-02
    tool_call_id: &str, // iws-ipp bind the reservation to the validated proposal identity 2026-12-02-15-02
    tool_id: &str, // iws-ipp scope authority to the manifested provider tool 2026-12-02-15-02
    descriptor_version: &str, // iws-ipp pin the bound descriptor version 2026-12-02-15-02
    mode: &str, // iws-ipp include the trusted Agent mode in the resource scope 2026-12-02-15-02
    authority_scope: &str, // iws-ipp include the manifest-declared resource scope 2026-12-02-15-02
    encoded_arguments: &str, // iws-ipp receive Agent-bounded validated JSON only for hashing 2026-12-02-15-02
) -> Result<Option<ActiveAgentToolEffect>, PolicyFault> { // iws-ipp preserve explicit legacy guards without creating grants 2026-12-02-15-02
    let active = match ACTIVE_OBJECT_CALL.try_with(|active| active.clone()) { // iws-ipp read only Executor-owned identity and policy state 2026-12-02-15-02
        Ok(active) => active, // iws-ipp retain the current admitted invocation 2026-12-02-15-02
        Err(_) => return Ok(None), // iws-ipp preserve direct legacy calls without inventing a root grant 2026-12-02-15-02
    }; // iws-ipp finish active Executor lookup 2026-12-02-15-02
    let arguments_digest = format!("{:x}", Sha256::digest(encoded_arguments.as_bytes())); // iws-ipp derive bounded content-free argument evidence 2026-12-02-15-02
    let resource = match ResourcePath::new([ // iws-ipp derive scope from trusted channel and descriptor fields 2026-12-02-15-02
        "channel", // iws-ipp scope the effect beneath its channel 2026-12-02-15-02
        active.node.as_str(), // iws-ipp use the Executor-bound node identity 2026-12-02-15-02
        active.channel.as_str(), // iws-ipp use the Executor-bound channel identity 2026-12-02-15-02
        "tool", // iws-ipp separate named tools from the Object invocation 2026-12-02-15-02
        tool_id, // iws-ipp bind the manifest tool identity 2026-12-02-15-02
        "descriptor", // iws-ipp identify the contract version dimension 2026-12-02-15-02
        descriptor_version, // iws-ipp pin the descriptor version 2026-12-02-15-02
        "mode", // iws-ipp identify the execution-mode dimension 2026-12-02-15-02
        mode, // iws-ipp use the Agent's trusted mode, not model input 2026-12-02-15-02
        "scope", // iws-ipp identify the declared authority dimension 2026-12-02-15-02
        authority_scope, // iws-ipp bind the descriptor's authority scope 2026-12-02-15-02
    ]) { // iws-ipp validate the structured resource path 2026-12-02-15-02
        Ok(resource) => resource, // iws-ipp continue with a valid path 2026-12-02-15-02
        Err(_) => { // iws-ipp fail closed on invalid descriptor-derived scope 2026-12-02-15-02
            append_policy_event( // iws-ipp record the rejected scope under the active incidence 2026-12-02-15-02
                &active, // iws-ipp retain the trusted Executor binding 2026-12-02-15-02
                tool_call_id, // iws-ipp correlate the rejected proposal 2026-12-02-15-02
                &arguments_digest, // iws-ipp persist no argument payload 2026-12-02-15-02
                AuditStage::PolicyDenied, // iws-ipp record denial before any provider call 2026-12-02-15-02
                "IPP_AGENT_TOOL_GRANT_SCOPE_INVALID", // iws-ipp use a bounded internal code 2026-12-02-15-02
                None, // iws-ipp do not fabricate grant evidence 2026-12-02-15-02
            ) // iws-ipp finish invalid-scope audit 2026-12-02-15-02
            .await?; // iws-ipp require audit persistence before return 2026-12-02-15-02
            return Err(PolicyFault::Denied); // iws-ipp prevent dispatch for invalid scope 2026-12-02-15-02
        } // iws-ipp finish invalid scope path 2026-12-02-15-02
    }; // iws-ipp finish resource derivation 2026-12-02-15-02
    let request = AuthorizationRequest::new( // iws-ipp bind the effect to the admitted execution branch 2026-12-02-17-44
        active.flow.branch.clone(), // iws-ipp derive Agent tool scope from the trusted Executor branch 2026-12-02-17-41
        GrantOperation::Invoke, // iws-ipp require explicit named-tool invocation authority 2026-12-02-15-02
        resource, // iws-ipp retain the descriptor-bound resource 2026-12-02-15-02
    ); // iws-ipp finish Agent tool authorization request 2026-12-02-15-02
    let reservation = match active.policy.reserve_agent_tool_effect( // iws-ipp consult only the active Executor policy 2026-12-02-15-02
        active.incidence.id(), // iws-ipp keep incidence inside trusted runtime state 2026-12-02-15-02
        request, // iws-ipp provide the validated structured authorization request 2026-12-02-15-02
        1, // iws-ipp account one bounded effect unit per tool call 2026-12-02-15-02
    ) { // iws-ipp reserve or deny the current tool effect 2026-12-02-15-02
        Ok(None) => return Ok(None), // iws-ipp retain legacy guards without synthetic grant authority 2026-12-02-15-02
        Ok(Some(reservation)) => reservation, // iws-ipp retain the current grant reservation 2026-12-02-15-02
        Err(PolicyFault::GrantDenied(evidence)) => { // iws-ipp audit a scoped grant denial 2026-12-02-15-02
            append_policy_event( // iws-ipp persist denial evidence before the Agent observes it 2026-12-02-15-02
                &active, // iws-ipp bind audit to this Executor and incidence 2026-12-02-15-02
                tool_call_id, // iws-ipp correlate the exact proposal 2026-12-02-15-02
                &arguments_digest, // iws-ipp store the digest rather than arguments 2026-12-02-15-02
                AuditStage::PolicyDenied, // iws-ipp preserve the denied policy outcome 2026-12-02-15-02
                "IPP_AGENT_TOOL_GRANT_DENIED", // iws-ipp use a fixed bounded denial code 2026-12-02-15-02
                Some(evidence.clone()), // iws-ipp include policy version and resource scope 2026-12-02-15-02
            ) // iws-ipp finish grant denial audit 2026-12-02-15-02
            .await?; // iws-ipp block dispatch if denial cannot be recorded 2026-12-02-15-02
            return Err(PolicyFault::GrantDenied(evidence)); // iws-ipp preserve typed denial evidence 2026-12-02-15-02
        } // iws-ipp finish scoped grant denial 2026-12-02-15-02
        Err(PolicyFault::Denied) => { // iws-ipp audit explicit legacy policy denial 2026-12-02-15-02
            append_policy_event( // iws-ipp persist denial before returning to Agent 2026-12-02-15-02
                &active, // iws-ipp retain the trusted active call 2026-12-02-15-02
                tool_call_id, // iws-ipp correlate this proposal 2026-12-02-15-02
                &arguments_digest, // iws-ipp omit raw tool arguments 2026-12-02-15-02
                AuditStage::PolicyDenied, // iws-ipp record a policy denial 2026-12-02-15-02
                "IPP_AGENT_TOOL_GRANT_DENIED", // iws-ipp use a bounded denial code 2026-12-02-15-02
                None, // iws-ipp no scoped evidence is available from this guard 2026-12-02-15-02
            ) // iws-ipp finish explicit-denial audit 2026-12-02-15-02
            .await?; // iws-ipp fail closed on audit failure 2026-12-02-15-02
            return Err(PolicyFault::Denied); // iws-ipp withhold the requested effect 2026-12-02-15-02
        } // iws-ipp finish legacy policy denial 2026-12-02-15-02
        Err(PolicyFault::Unavailable) => { // iws-ipp fail closed on unavailable policy state 2026-12-02-15-02
            append_policy_event( // iws-ipp record the unavailable decision boundary 2026-12-02-15-02
                &active, // iws-ipp retain the admitted flow identity 2026-12-02-15-02
                tool_call_id, // iws-ipp correlate the proposal 2026-12-02-15-02
                &arguments_digest, // iws-ipp preserve no raw arguments 2026-12-02-15-02
                AuditStage::PolicyDenied, // iws-ipp record that authorization did not complete 2026-12-02-15-02
                "IPP_AGENT_TOOL_GRANT_UNAVAILABLE", // iws-ipp expose only a bounded code 2026-12-02-15-02
                None, // iws-ipp do not fabricate an authorization decision 2026-12-02-15-02
            ) // iws-ipp finish unavailable-policy audit 2026-12-02-15-02
            .await?; // iws-ipp require audit evidence before return 2026-12-02-15-02
            return Err(PolicyFault::Unavailable); // iws-ipp withhold dispatch on policy failure 2026-12-02-15-02
        } // iws-ipp finish unavailable policy handling 2026-12-02-15-02
    }; // iws-ipp finish policy reservation result 2026-12-02-15-02
    let evidence = reservation.allowed_evidence(); // iws-ipp obtain allow evidence from the saved reservation 2026-12-02-15-02
    append_policy_event( // iws-ipp persist grant allowance before dispatch 2026-12-02-15-02
        &active, // iws-ipp retain trusted Executor context 2026-12-02-15-02
        tool_call_id, // iws-ipp correlate the allowed proposal 2026-12-02-15-02
        &arguments_digest, // iws-ipp audit only the argument digest 2026-12-02-15-02
        AuditStage::PolicyAllowed, // iws-ipp append the scoped grant allowance 2026-12-02-15-02
        "IPP_AGENT_TOOL_GRANT_ALLOWED", // iws-ipp use a bounded stable allow code 2026-12-02-15-02
        Some(evidence), // iws-ipp include exact policy version and scope 2026-12-02-15-02
    ) // iws-ipp finish grant allow audit 2026-12-02-15-02
    .await?; // iws-ipp withhold dispatch if required audit persistence fails 2026-12-02-15-02
    Ok(Some(ActiveAgentToolEffect { // iws-ipp return the reservation bound to this call 2026-12-02-15-02
        active, // iws-ipp retain the Executor-owned call scope 2026-12-02-15-02
        reservation, // iws-ipp keep the effect reserved through provider settlement 2026-12-02-15-02
        tool_call_id: tool_call_id.to_owned(), // iws-ipp retain bounded proposal identity for recheck audit 2026-12-02-15-02
        arguments_digest, // iws-ipp retain the content-free argument digest 2026-12-02-15-02
    })) // iws-ipp finish active Agent effect reservation 2026-12-02-15-02
} // iws-ipp finish active Agent tool-effect reservation 2026-12-02-15-02

async fn append_policy_event( // iws-ipp append scoped tool policy evidence under the invocation deadline 2026-12-02-15-02
    active: &ActiveObjectCall, // iws-ipp bind the event to the saved Executor context 2026-12-02-15-02
    tool_call_id: &str, // iws-ipp correlate the exact tool proposal 2026-12-02-15-02
    arguments_digest: &str, // iws-ipp persist only a validated argument digest 2026-12-02-15-02
    stage: AuditStage, // iws-ipp distinguish policy allows from denials 2026-12-02-15-02
    detail_code: &str, // iws-ipp constrain the audit reason to a fixed code 2026-12-02-15-02
    policy_evidence: Option<GrantDecisionEvidence>, // iws-ipp include grant evidence when the guard provides it 2026-12-02-15-02
) -> Result<(), PolicyFault> { // iws-ipp surface audit failure to the Agent boundary 2026-12-02-15-02
    let timestamp_unix_ms = SystemTime::now() // iws-ipp record the policy decision time 2026-12-02-15-02
        .duration_since(UNIX_EPOCH) // iws-ipp use a wall-clock timestamp for audit 2026-12-02-15-02
        .ok() // iws-ipp reject clocks before the epoch 2026-12-02-15-02
        .and_then(|duration| u64::try_from(duration.as_millis()).ok()) // iws-ipp check timestamp representation 2026-12-02-15-02
        .ok_or(PolicyFault::Unavailable)?; // iws-ipp fail closed on invalid timestamp 2026-12-02-15-02
    let event = AuditEvent { // iws-ipp build source-qualified, append-only policy evidence 2026-12-02-15-02
        event_id: policy_event_id(active, tool_call_id, arguments_digest, detail_code, policy_evidence.as_ref()), // iws-ipp hash the complete scoped effect identity 2026-12-02-15-02
        incidence_number: Some(active.incidence.id().number()), // iws-ipp record the protected incidence outside Object input 2026-12-02-15-02
        node_id: active.context.node_id.clone(), // iws-ipp retain the validated node identity 2026-12-02-15-02
        channel_id: active.context.channel_id.clone(), // iws-ipp retain the validated channel identity 2026-12-02-15-02
        invocation_id: active.context.invocation_id.clone(), // iws-ipp link the effect to its invocation 2026-12-02-15-02
        correlation_id: active.context.correlation_id.clone(), // iws-ipp preserve the established correlation 2026-12-02-15-02
        origin: format!("{:?}", active.context.source).to_lowercase(), // iws-ipp retain Executor-assigned origin 2026-12-02-15-02
        source_node_id: active.context.source_node_id.clone(), // iws-ipp retain source-node provenance 2026-12-02-15-02
        source_channel_id: active.context.source_channel_id.clone(), // iws-ipp retain source-channel provenance 2026-12-02-15-02
        edge_id: active.context.edge_id.clone(), // iws-ipp retain internal edge provenance when present 2026-12-02-15-02
        stage, // iws-ipp append this policy transition without rewriting earlier evidence 2026-12-02-15-02
        input_digest: Some(arguments_digest.to_owned()), // iws-ipp bind the validated request without storing arguments 2026-12-02-15-02
        output_digest: None, // iws-ipp record no result before provider dispatch 2026-12-02-15-02
        detail_code: Some(detail_code.to_owned()), // iws-ipp persist a bounded policy outcome 2026-12-02-15-02
        policy_evidence, // iws-ipp retain version, branch, operation, resource, and decision 2026-12-02-15-02
        timestamp_unix_ms, // iws-ipp retain the bounded audit timestamp 2026-12-02-15-02
    }; // iws-ipp finish scoped policy event construction 2026-12-02-15-02
    match tokio::time::timeout_at(active.deadline, active.audit.append(event)).await { // iws-ipp share the Executor invocation deadline 2026-12-02-15-02
        Ok(Ok(_)) => Ok(()), // iws-ipp permit dispatch only after the append succeeds 2026-12-02-15-02
        Ok(Err(_)) | Err(_) => Err(PolicyFault::Unavailable), // iws-ipp fail closed on append failure or timeout 2026-12-02-15-02
    } // iws-ipp finish bounded policy audit persistence 2026-12-02-15-02
} // iws-ipp finish policy event append 2026-12-02-15-02

fn policy_event_id( // iws-ipp encode effect identity unambiguously 2026-12-02-15-02
    active: &ActiveObjectCall, // iws-ipp use the current trusted flow binding 2026-12-02-15-02
    tool_call_id: &str, // iws-ipp bind event to the proposal ID 2026-12-02-15-02
    arguments_digest: &str, // iws-ipp bind event to validated arguments by digest 2026-12-02-15-02
    detail_code: &str, // iws-ipp distinguish policy transitions 2026-12-02-15-02
    evidence: Option<&GrantDecisionEvidence>, // iws-ipp distinguish resource scopes and policy decisions 2026-12-02-15-02
) -> String { // iws-ipp return a fixed-length event ID 2026-12-02-15-02
    let incidence = active.incidence.id().number().to_be_bytes(); // iws-ipp include Executor-assigned incidence 2026-12-02-15-02
    let mut digest = Sha256::new(); // iws-ipp hash each field with explicit length framing 2026-12-02-15-02
    for field in [ // iws-ipp construct an unambiguous identity tuple 2026-12-02-15-02
        &incidence[..], // iws-ipp include fixed-width incidence bytes 2026-12-02-15-02
        active.node.as_bytes(), // iws-ipp include the Executor-bound node 2026-12-02-15-02
        active.channel.as_bytes(), // iws-ipp include the Executor-bound channel 2026-12-02-15-02
        active.context.invocation_id.as_bytes(), // iws-ipp include exact invocation ID bytes 2026-12-02-15-02
        active.context.correlation_id.as_deref().unwrap_or("").as_bytes(), // iws-ipp include the invocation's existing correlation 2026-12-02-15-02
        tool_call_id.as_bytes(), // iws-ipp include exact proposal ID bytes 2026-12-02-15-02
        arguments_digest.as_bytes(), // iws-ipp include the argument digest bytes 2026-12-02-15-02
        detail_code.as_bytes(), // iws-ipp distinguish allowed and denied events 2026-12-02-15-02
    ] { // iws-ipp start length-prefixed identity hashing 2026-12-02-15-02
        update_hash_field(&mut digest, field); // iws-ipp hash each identity field without delimiter ambiguity 2026-12-02-15-02
    } // iws-ipp finish event identity hashing 2026-12-02-15-02
    if let Some(evidence) = evidence { // iws-ipp include the scoped policy decision in event identity 2026-12-02-15-02
        update_hash_field(&mut digest, &evidence.policy_version.to_be_bytes()); // iws-ipp include the policy revision 2026-12-02-15-02
        update_hash_field(&mut digest, format!("{:?}", evidence.operation).as_bytes()); // iws-ipp include the authorized operation 2026-12-02-15-02
        update_hash_field(&mut digest, format!("{:?}", evidence.decision).as_bytes()); // iws-ipp distinguish authorization decisions 2026-12-02-15-02
        digest.update((evidence.branch.len() as u64).to_be_bytes()); // iws-ipp separate branch-path fields 2026-12-02-15-02
        for segment in &evidence.branch { // iws-ipp include the exact authorized branch path 2026-12-02-15-02
            update_hash_field(&mut digest, segment.as_bytes()); // iws-ipp length-prefix every branch segment 2026-12-02-15-02
        } // iws-ipp finish branch-path identity 2026-12-02-15-02
        digest.update((evidence.resource.len() as u64).to_be_bytes()); // iws-ipp separate resource-path fields 2026-12-02-15-02
        for segment in &evidence.resource { // iws-ipp include the exact tool resource path 2026-12-02-15-02
            update_hash_field(&mut digest, segment.as_bytes()); // iws-ipp length-prefix every resource segment 2026-12-02-15-02
        } // iws-ipp finish resource-path identity 2026-12-02-15-02
        update_hash_field(&mut digest, evidence.reason_code.as_deref().unwrap_or("").as_bytes()); // iws-ipp include a bounded decision reason 2026-12-02-15-02
    } // iws-ipp finish optional policy evidence identity 2026-12-02-15-02
    format!("agent-tool-policy:{:x}", digest.finalize()) // iws-ipp return content-free fixed-length ID 2026-12-02-15-02
} // iws-ipp finish policy event ID generation 2026-12-02-15-02

fn update_hash_field(digest: &mut Sha256, field: &[u8]) { // iws-ipp length-prefix event identity components 2026-12-02-15-02
    digest.update((field.len() as u64).to_be_bytes()); // iws-ipp distinguish adjacent variable-length fields 2026-12-02-15-02
    digest.update(field); // iws-ipp hash the exact field bytes 2026-12-02-15-02
} // iws-ipp finish identity field hashing 2026-12-02-15-02

#[cfg(test)] // iws-ipp verify Agent effects use trusted branch identity 2026-12-02-17-41
mod tests { // iws-ipp exercise branch propagation through the Agent effect boundary 2026-12-02-17-41
    use std::sync::{Arc, Mutex}; // iws-ipp capture branch decisions without external services 2026-12-02-17-41
    use std::time::Duration; // iws-ipp bound the local task-local effect check 2026-12-02-17-41

    use async_trait::async_trait; // iws-ipp implement deterministic local policy and audit ports 2026-12-02-17-41

    use super::*; // iws-ipp exercise the production Agent effect entry point 2026-12-02-17-41
    use crate::authorization::{AuthorizationRequest, BranchPath, EffectReservation}; // iws-ipp inspect the exact trusted branch request 2026-12-02-17-41
    use crate::executor::{ActiveObjectCall, ACTIVE_OBJECT_CALL}; // iws-ipp install trusted execution state for the Agent 2026-12-02-17-41
    use crate::ports::{AuditFault, AuditReceipt, AuditStore, PolicyFault, PolicyGuard}; // iws-ipp supply offline interfaces only 2026-12-02-17-41
    use crate::records::{FlowIdentity, Incidence, InputOrigin, InvocationContext}; // iws-ipp bind a local run without Object metadata 2026-12-02-17-41

    struct BranchRecordingPolicy(Arc<Mutex<Vec<BranchPath>>>); // iws-ipp capture the branch passed to delegated authorization 2026-12-02-17-41

    #[async_trait] // iws-ipp keep the regression entirely offline 2026-12-02-17-41
    impl PolicyGuard for BranchRecordingPolicy { // iws-ipp observe branch identity at the existing guard boundary 2026-12-02-17-41
        async fn authorize(&self, _: &InvocationContext) -> Result<(), PolicyFault> { Ok(()) } // iws-ipp permit this deterministic test invocation 2026-12-02-17-41

        fn reserve_agent_tool_effect(&self, _: crate::authorization::IncidenceId, request: AuthorizationRequest, _: u64) -> Result<Option<EffectReservation>, PolicyFault> { // iws-ipp record only the executor-selected branch 2026-12-02-17-41
            self.0.lock().unwrap().push(request.branch); // iws-ipp retain the exact typed branch scope 2026-12-02-17-41
            Ok(None) // iws-ipp preserve the legacy no-reservation result 2026-12-02-17-41
        } // iws-ipp finish branch-capturing policy behavior 2026-12-02-17-41
    } // iws-ipp finish deterministic branch policy 2026-12-02-17-41

    struct RecordingAudit; // iws-ipp provide a local audit port for the active call 2026-12-02-17-41

    #[async_trait] // iws-ipp keep audit verification independent of SQLite 2026-12-02-17-41
    impl AuditStore for RecordingAudit { // iws-ipp satisfy the executor-owned audit boundary 2026-12-02-17-41
        async fn append(&self, _: AuditEvent) -> Result<AuditReceipt, AuditFault> { // iws-ipp return one deterministic receipt 2026-12-02-17-41
            Ok(AuditReceipt { sequence: 1, event_digest: "fixture".to_owned(), previous_digest: None }) // iws-ipp avoid persistence or provider effects 2026-12-02-17-41
        } // iws-ipp finish local audit append 2026-12-02-17-41
    } // iws-ipp finish deterministic audit port 2026-12-02-17-41

    #[tokio::test] // iws-ipp prevent Agent tool authorization from resetting delegated branch scope 2026-12-02-17-41
    async fn agent_tool_effect_uses_executor_bound_branch() { // iws-ipp verify current branch reaches tool policy unchanged 2026-12-02-17-41
        let branch = BranchPath::new(["review:part"]).unwrap(); // iws-ipp use a delimiter-bearing exact branch segment 2026-12-02-17-41
        let observed = Arc::new(Mutex::new(Vec::new())); // iws-ipp capture the policy request branch 2026-12-02-17-41
        let active = ActiveObjectCall { // iws-ipp create only trusted executor-local task state 2026-12-02-17-41
            node: "node".to_owned(), // iws-ipp bind the test node 2026-12-02-17-41
            channel: "assistant".to_owned(), // iws-ipp bind the Agent channel 2026-12-02-17-41
            incidence: Incidence::allocate().unwrap(), // iws-ipp allocate a distinct trusted root 2026-12-02-17-41
            flow: FlowIdentity { branch: branch.clone(), parent_return: None }, // iws-ipp bind a non-root branch outside the Object payload 2026-12-02-17-41
            deadline: tokio::time::Instant::now() + Duration::from_secs(2), // iws-ipp bound the policy check to a local deadline 2026-12-02-17-41
            context: InvocationContext { node_id: "node".to_owned(), channel_id: "assistant".to_owned(), invocation_id: "agent-run".to_owned(), correlation_id: None, source: InputOrigin::Local, source_node_id: None, source_channel_id: None, edge_id: None }, // iws-ipp provide only validated public invocation context 2026-12-02-17-41
            policy: Arc::new(BranchRecordingPolicy(Arc::clone(&observed))), // iws-ipp attach the deterministic scoped policy 2026-12-02-17-41
            audit: Arc::new(RecordingAudit), // iws-ipp avoid live audit storage 2026-12-02-17-41
        }; // iws-ipp finish active Agent invocation fixture 2026-12-02-17-41
        let result = ACTIVE_OBJECT_CALL.scope(active, reserve_active_agent_tool_effect("call-1", "tool", "1", "manual", "read-only", "{}")).await.unwrap(); // iws-ipp execute the existing Agent tool authorization path 2026-12-02-17-41
        assert!(result.is_none()); // iws-ipp preserve legacy policy behavior without synthetic grant authority 2026-12-02-17-41
        assert_eq!(*observed.lock().unwrap(), vec![branch]); // iws-ipp prove policy received the exact Executor-bound branch 2026-12-02-17-41
    } // iws-ipp finish Agent branch propagation regression 2026-12-02-17-41
} // iws-ipp finish Agent effect branch tests 2026-12-02-17-41
