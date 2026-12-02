use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet}; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
use std::sync::{Arc, Mutex, MutexGuard, Weak}; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
use std::time::Instant; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

use async_trait::async_trait; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
pub use iws_ipp_incidence::IncidenceId; // iws-ipp expose the trusted identity type for policy adapters 2026-12-02-15-02
use serde::{Deserialize, Serialize}; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
use thiserror::Error; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

use crate::ports::{PolicyFault, PolicyGuard}; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
use crate::records::InvocationContext; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

const MAX_GRANT_DEPTH: usize = 32; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
const MAX_SCOPE_DEPTH: usize = 16; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
const MAX_SCOPE_SEGMENT_BYTES: usize = 256; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
const MAX_GRANT_RESOURCES: usize = 64; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

pub const DELEGATED_GRANT_POLICY_VERSION: u32 = 1; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

#[derive(Clone, Copy, Debug, Error, Eq, PartialEq)] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
pub enum GrantFault { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    #[error("request is outside the effective grant")] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    Denied, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    #[error("grant has expired")] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    Expired, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    #[error("grant has been revoked")] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    Revoked, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    #[error("grant budget is exhausted")] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    BudgetExhausted, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    #[error("grant scope is invalid")] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    InvalidScope, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    #[error("grant exceeds local or ancestor policy")] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    InvalidGrant, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    #[error("grant is unknown or belongs to another authority")] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    UnknownGrant, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    #[error("grant still owns active descendants or effects")] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    Busy, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    #[error("a root grant is already bound to this incidence")] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    DuplicateRoot, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    #[error("constructor recall requires separate authority")] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    ConstructorRecallRequired, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    #[error("grant state is unavailable")] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    Unavailable, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

impl GrantFault { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    fn reason_code(self) -> &'static str { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        match self { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Self::Denied | Self::InvalidScope | Self::InvalidGrant => "insufficient_authority", // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Self::Expired => "expired", // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Self::Revoked => "revoked", // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Self::BudgetExhausted => "budget_exhausted", // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Self::UnknownGrant => "unknown_grant", // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Self::Busy => "grant_busy", // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Self::DuplicateRoot => "duplicate_root", // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Self::ConstructorRecallRequired => "recall_requires_constructor", // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Self::Unavailable => "policy_unavailable", // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
#[serde(rename_all = "snake_case")] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
pub enum GrantLevel { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    Observe, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    Execute, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    Manage,  // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
#[serde(rename_all = "snake_case")] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
pub enum GrantOperation { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    View,   // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    Invoke, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    Dispatch, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    SetRoutes, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    Delegate, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    Recall, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

impl GrantOperation { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    fn minimum_level(self) -> Option<GrantLevel> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        match self { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Self::View => Some(GrantLevel::Observe), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Self::Invoke | Self::Dispatch => Some(GrantLevel::Execute), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Self::SetRoutes | Self::Delegate => Some(GrantLevel::Manage), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Self::Recall => None, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
struct ScopePath(Vec<String>); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

impl ScopePath { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    fn new<I, S>(segments: I) -> Result<Self, GrantFault> // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    where // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        I: IntoIterator<Item = S>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        S: AsRef<str>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let mut path = Vec::new(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        for segment in segments { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            let segment = segment.as_ref(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            if segment.trim().is_empty() // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                || segment.len() > MAX_SCOPE_SEGMENT_BYTES // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                || segment.chars().any(char::is_control) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                || path.len() == MAX_SCOPE_DEPTH // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                return Err(GrantFault::InvalidScope); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            path.push(segment.to_owned()); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        Ok(Self(path)) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    fn is_prefix_of(&self, candidate: &Self) -> bool { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        self.0.len() <= candidate.0.len() // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            && self // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .0 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .iter() // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .zip(&candidate.0) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .all(|(left, right)| left == right) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    fn child(&self, segment: impl Into<String>) -> Result<Self, GrantFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let mut segments = self.0.clone(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        segments.push(segment.into()); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        Self::new(segments) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
pub struct BranchPath(ScopePath); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

impl BranchPath { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    pub fn root() -> Self { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        Self(ScopePath(Vec::new())) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    pub fn new<I, S>(segments: I) -> Result<Self, GrantFault> // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    where // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        I: IntoIterator<Item = S>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        S: AsRef<str>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        ScopePath::new(segments).map(Self) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    pub fn child(&self, segment: impl Into<String>) -> Result<Self, GrantFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        self.0.child(segment).map(Self) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    fn contains(&self, branch: &Self) -> bool { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        self.0.is_prefix_of(&branch.0) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    fn is_strict_ancestor_of(&self, branch: &Self) -> bool { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        self.0.0.len() < branch.0.0.len() && self.contains(branch) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    fn segments(&self) -> &[String] { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        &self.0.0 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
pub struct ResourcePath(ScopePath); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

impl ResourcePath { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    pub fn new<I, S>(segments: I) -> Result<Self, GrantFault> // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    where // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        I: IntoIterator<Item = S>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        S: AsRef<str>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        ScopePath::new(segments).map(Self) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    pub fn root() -> Self { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        Self(ScopePath(Vec::new())) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    pub(crate) fn runtime_channel(node_id: &str, channel_id: &str) -> Self { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        Self(ScopePath(vec![ // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            "channel".to_owned(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            node_id.to_owned(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            channel_id.to_owned(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        ])) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    fn contains(&self, resource: &Self) -> bool { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        self.0.is_prefix_of(&resource.0) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    fn segments(&self) -> &[String] { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        &self.0.0 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

#[derive(Clone, Debug, Eq, PartialEq)] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
pub struct AuthorizationRequest { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    pub branch: BranchPath, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    pub operation: GrantOperation, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    pub resource: ResourcePath, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

impl AuthorizationRequest { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    pub fn new(branch: BranchPath, operation: GrantOperation, resource: ResourcePath) -> Self { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        Self { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            branch, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            operation, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            resource, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
#[serde(rename_all = "snake_case")] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
pub enum GrantDecision { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    Allowed, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    Denied,  // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
#[serde(deny_unknown_fields)] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
pub struct GrantDecisionEvidence { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    pub policy_version: u32, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    pub branch: Vec<String>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    pub operation: GrantOperation, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    pub resource: Vec<String>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    pub decision: GrantDecision, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    pub reason_code: Option<String>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

impl GrantDecisionEvidence { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    fn from_request( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        request: &AuthorizationRequest, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        decision: GrantDecision, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        reason: Option<GrantFault>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    ) -> Self { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        Self { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            policy_version: DELEGATED_GRANT_POLICY_VERSION, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            branch: request.branch.segments().to_vec(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            operation: request.operation, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            resource: request.resource.segments().to_vec(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            decision, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            reason_code: reason.map(|fault| fault.reason_code().to_owned()), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

pub struct PolicyInvocation<'a> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    pub context: &'a InvocationContext, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    pub incidence: IncidenceId, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    pub authorization: AuthorizationRequest, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

#[derive(Clone, Debug)] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
pub struct GrantSpec { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    level: GrantLevel, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    operations: BTreeSet<GrantOperation>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    resources: BTreeSet<ResourcePath>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    branch: BranchPath, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    expires_at: Option<Instant>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    budget: Option<u64>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

impl GrantSpec { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    pub fn new( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        level: GrantLevel, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        operations: impl IntoIterator<Item = GrantOperation>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        resources: impl IntoIterator<Item = ResourcePath>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        branch: BranchPath, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        expires_at: Option<Instant>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        budget: Option<u64>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    ) -> Result<Self, GrantFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let operations: BTreeSet<_> = operations.into_iter().collect(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let resources: BTreeSet<_> = resources.into_iter().collect(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        if operations.len() > 6 || resources.len() > MAX_GRANT_RESOURCES { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            return Err(GrantFault::InvalidGrant); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        Ok(Self { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            level, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            operations, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            resources, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            branch, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            expires_at, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            budget, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        }) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    fn is_subset_of(&self, parent: &Self) -> bool { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        self.level <= parent.level // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            && self.operations.is_subset(&parent.operations) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            && self.resources.iter().all(|resource| { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                parent // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    .resources // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    .iter() // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    .any(|scope| scope.contains(resource)) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            }) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            && parent.branch.contains(&self.branch) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            && expiry_is_subset(self.expires_at, parent.expires_at) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            && budget_is_subset(self.budget, parent.budget) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

#[derive(Clone, Copy, Debug, Eq, PartialEq)] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
pub struct GrantBudgetSnapshot { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    pub limit: Option<u64>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    pub available: Option<u64>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    pub reserved_effects: u64, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    pub delegated: u64, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    pub active_effects: u64, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    pub spent: u64, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

struct GrantRecord { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    spec: GrantSpec, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    parent: Option<u64>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    children: HashSet<u64>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    revoked: bool, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    spent: u64, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    reserved_children: u64, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    reserved_effects: u64, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    active_effects: u64, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    allocation_remaining: Option<u64>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

impl GrantRecord { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    fn new(spec: GrantSpec, parent: Option<u64>, allocation_remaining: Option<u64>) -> Self { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        Self { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            spec, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            parent, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            children: HashSet::new(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            revoked: false, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            spent: 0, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            reserved_children: 0, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            reserved_effects: 0, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            active_effects: 0, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            allocation_remaining, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

struct GrantState { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    next_id: u64, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    grants: HashMap<u64, GrantRecord>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    roots: HashMap<IncidenceId, u64>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

impl GrantState { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    fn new() -> Self { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        Self { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            next_id: 1, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            grants: HashMap::new(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            roots: HashMap::new(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    fn allocate_id(&mut self) -> Result<u64, GrantFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let id = self.next_id; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        self.next_id = id.checked_add(1).ok_or(GrantFault::Unavailable)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        Ok(id) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

pub struct GrantPolicyGuard { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    state: Arc<Mutex<GrantState>>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    root_policy: GrantSpec, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    local_policy: GrantSpec, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    receiver_policies: BTreeMap<BranchPath, GrantSpec>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

impl GrantPolicyGuard { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    pub fn new(root_policy: GrantSpec, local_policy: GrantSpec) -> Result<Self, GrantFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        if !root_policy.is_subset_of(&local_policy) { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            return Err(GrantFault::InvalidGrant); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        Ok(Self { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            state: Arc::new(Mutex::new(GrantState::new())), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            root_policy, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            local_policy, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            receiver_policies: BTreeMap::new(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        }) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    pub fn with_receiver_policy( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        mut self, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        branch: BranchPath, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        policy: GrantSpec, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    ) -> Result<Self, GrantFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        if policy.branch != branch // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            || !policy.is_subset_of(&self.local_policy) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            || policy.operations.contains(&GrantOperation::Recall) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            || self.receiver_policies.contains_key(&branch) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            return Err(GrantFault::InvalidGrant); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        self.receiver_policies.insert(branch, policy); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        Ok(self) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    fn policy_for_branch(&self, branch: &BranchPath) -> &GrantSpec { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        self.receiver_policies // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .iter() // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .filter(|(scope, _)| scope.contains(branch)) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .max_by_key(|(scope, _)| scope.0.0.len()) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .map(|(_, policy)| policy) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .unwrap_or(&self.local_policy) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    pub fn bind_root(&self, incidence: IncidenceId) -> Result<GrantHandle, GrantFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let now = Instant::now(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        check_not_expired(&self.root_policy, now)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        check_not_expired(&self.local_policy, now)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let mut state = self.lock()?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        if state.roots.contains_key(&incidence) { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            return Err(GrantFault::DuplicateRoot); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let id = state.allocate_id()?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        state // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .grants // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .insert(id, GrantRecord::new(self.root_policy.clone(), None, None)); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        state.roots.insert(incidence, id); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        Ok(self.handle(id)) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    pub fn root_handle(&self, incidence: IncidenceId) -> Result<GrantHandle, GrantFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let state = self.lock()?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let id = *state // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .roots // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .get(&incidence) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .ok_or(GrantFault::UnknownGrant)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        Ok(self.handle(id)) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    pub fn delegate( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        &self, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        parent: &GrantHandle, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        requested: GrantSpec, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    ) -> Result<GrantHandle, GrantFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let mut state = self.lock_for_handle(parent)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let chain = ancestor_chain(&state, parent.id)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        if chain.len() >= MAX_GRANT_DEPTH { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            return Err(GrantFault::Unavailable); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let now = Instant::now(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let receiver_policy = self.policy_for_branch(&requested.branch); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        check_not_expired(receiver_policy, now)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        if requested.operations.contains(&GrantOperation::Recall) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            || !requested.is_subset_of(receiver_policy) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            || !state // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .grants // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .get(&parent.id) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .ok_or(GrantFault::UnknownGrant)? // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .spec // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .branch // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .is_strict_ancestor_of(&requested.branch) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            return Err(GrantFault::InvalidGrant); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        check_action_on_chain( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            &state, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            &chain, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            &self.local_policy, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            &requested.branch, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            GrantOperation::Delegate, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            None, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            now, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        )?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        for id in &chain { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            let ancestor = &state.grants.get(id).ok_or(GrantFault::UnknownGrant)?.spec; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            if !requested.is_subset_of(ancestor) { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                return Err(GrantFault::InvalidGrant); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        check_not_expired(&requested, now)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

        let parent_record = state // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .grants // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .get(&parent.id) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .ok_or(GrantFault::UnknownGrant)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        if parent_record.children.iter().any(|child_id| { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            state // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .grants // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .get(child_id) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .is_some_and(|child| child.spec.branch == requested.branch) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        }) { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            return Err(GrantFault::InvalidGrant); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let allocation_remaining = match (parent_record.spec.budget, requested.budget) { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            (Some(_), None) => return Err(GrantFault::BudgetExhausted), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            (Some(_), Some(amount)) => { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                if amount > available_budget(parent_record)?.ok_or(GrantFault::Unavailable)? { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    return Err(GrantFault::BudgetExhausted); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                Some(amount) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            (None, _) => None, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        }; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let id = state.allocate_id()?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        if let Some(amount) = allocation_remaining { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            let record = state // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .grants // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .get_mut(&parent.id) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .ok_or(GrantFault::UnknownGrant)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            record.reserved_children = record // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .reserved_children // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .checked_add(amount) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .ok_or(GrantFault::Unavailable)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        state.grants.insert( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            id, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            GrantRecord::new(requested, Some(parent.id), allocation_remaining), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        ); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        state // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .grants // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .get_mut(&parent.id) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .ok_or(GrantFault::UnknownGrant)? // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .children // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .insert(id); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        Ok(self.handle(id)) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    pub fn authorize_grant( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        &self, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        grant: &GrantHandle, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        request: &AuthorizationRequest, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    ) -> Result<(), GrantFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let state = self.lock_for_handle(grant)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let chain = ancestor_chain(&state, grant.id)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        check_request_on_chain( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            &state, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            &chain, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            self.policy_for_branch(&request.branch), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            request, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Instant::now(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        ) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    pub fn reserve_effect( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        &self, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        grant: &GrantHandle, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        request: AuthorizationRequest, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        cost: u64, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    ) -> Result<EffectReservation, GrantFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        if cost == 0 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            || matches!( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                request.operation, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                GrantOperation::View | GrantOperation::Delegate | GrantOperation::Recall // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            ) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            return Err(GrantFault::InvalidGrant); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let mut state = self.lock_for_handle(grant)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let chain = ancestor_chain(&state, grant.id)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let local_policy = self.policy_for_branch(&request.branch).clone(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        check_request_on_chain(&state, &chain, &local_policy, &request, Instant::now())?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let record = state // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .grants // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .get_mut(&grant.id) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .ok_or(GrantFault::UnknownGrant)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        if available_budget(record)?.is_some_and(|available| cost > available) { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            return Err(GrantFault::BudgetExhausted); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        record.reserved_effects = record // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .reserved_effects // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .checked_add(cost) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .ok_or(GrantFault::Unavailable)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        Ok(EffectReservation { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            state: Arc::downgrade(&self.state), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            grant_id: grant.id, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            chain, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            local_policy, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            request, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            cost, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            committed: false, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        }) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    pub fn revoke(&self, grant: &GrantHandle) -> Result<(), GrantFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let mut state = self.lock_for_handle(grant)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        state // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .grants // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .get_mut(&grant.id) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .ok_or(GrantFault::UnknownGrant)? // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .revoked = true; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        Ok(()) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    pub fn narrow(&self, grant: &GrantHandle, narrowed: GrantSpec) -> Result<(), GrantFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let mut state = self.lock_for_handle(grant)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let local_policy = self.policy_for_branch(&narrowed.branch); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let current = &state // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .grants // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .get(&grant.id) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .ok_or(GrantFault::UnknownGrant)? // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .spec; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        if narrowed.operations.contains(&GrantOperation::Recall) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            || !narrowed.is_subset_of(current) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            || !narrowed.is_subset_of(local_policy) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            return Err(GrantFault::InvalidGrant); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        state // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .grants // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .get_mut(&grant.id) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .ok_or(GrantFault::UnknownGrant)? // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .spec = narrowed; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        Ok(()) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    pub fn budget_snapshot(&self, grant: &GrantHandle) -> Result<GrantBudgetSnapshot, GrantFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let state = self.lock_for_handle(grant)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let record = state // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .grants // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .get(&grant.id) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .ok_or(GrantFault::UnknownGrant)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        Ok(GrantBudgetSnapshot { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            limit: record.spec.budget, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            available: available_budget(record)?, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            reserved_effects: record.reserved_effects, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            delegated: record.reserved_children, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            active_effects: record.active_effects, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            spent: record.spent, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        }) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    pub fn release(&self, grant: &GrantHandle) -> Result<(), GrantFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let mut state = self.lock_for_handle(grant)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let record = state // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .grants // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .get(&grant.id) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .ok_or(GrantFault::UnknownGrant)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        if !record.children.is_empty() || record.reserved_effects != 0 || record.active_effects != 0 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            return Err(GrantFault::Busy); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let parent = record.parent; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let remaining = record.allocation_remaining.unwrap_or(0); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        if let Some(parent_id) = parent { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            let parent_record = state // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .grants // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .get_mut(&parent_id) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .ok_or(GrantFault::UnknownGrant)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            if parent_record.spec.budget.is_some() { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                parent_record.reserved_children = // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    parent_record // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                        .reserved_children // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                        .checked_sub(remaining) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                        .ok_or(GrantFault::Unavailable)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            parent_record.children.remove(&grant.id); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        state.grants.remove(&grant.id); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        state.roots.retain(|_, root_id| *root_id != grant.id); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        Ok(()) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    pub fn release_incidence(&self, incidence: IncidenceId) -> Result<(), GrantFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let handle = self.root_handle(incidence)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        self.release(&handle) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    fn handle(&self, id: u64) -> GrantHandle { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        GrantHandle { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            state: Arc::downgrade(&self.state), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            id, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    fn lock(&self) -> Result<MutexGuard<'_, GrantState>, GrantFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        self.state.lock().map_err(|_| GrantFault::Unavailable) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    fn lock_for_handle( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        &self, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        handle: &GrantHandle, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    ) -> Result<MutexGuard<'_, GrantState>, GrantFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        if !Weak::ptr_eq(&handle.state, &Arc::downgrade(&self.state)) { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            return Err(GrantFault::UnknownGrant); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        self.lock() // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

#[async_trait] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
impl PolicyGuard for GrantPolicyGuard { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    async fn authorize(&self, _context: &InvocationContext) -> Result<(), PolicyFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        Err(PolicyFault::Unavailable) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    async fn admit_root( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        &self, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        incidence: IncidenceId, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        _context: &InvocationContext, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    ) -> Result<(), PolicyFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        self.bind_root(incidence).map(|_| ()).map_err(policy_fault) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    async fn authorize_request( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        &self, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        invocation: &PolicyInvocation<'_>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    ) -> Result<Option<GrantDecisionEvidence>, PolicyFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let result = self // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .root_handle(invocation.incidence) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .and_then(|root| self.authorize_grant(&root, &invocation.authorization)); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        match result { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Ok(()) => Ok(Some(GrantDecisionEvidence::from_request( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                &invocation.authorization, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                GrantDecision::Allowed, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                None, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            ))), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Err(fault @ GrantFault::Unavailable) => Err(policy_fault(fault)), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Err(fault) => Err(PolicyFault::GrantDenied( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                GrantDecisionEvidence::from_request( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    &invocation.authorization, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    GrantDecision::Denied, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    Some(fault), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                ), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            )), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    fn reserve_agent_tool_effect( // iws-ipp reserve Agent effects only from the Executor-bound root grant 2026-12-02-15-02
        &self, // iws-ipp retain the trusted grant manager 2026-12-02-15-02
        incidence: IncidenceId, // iws-ipp bind the effect to its admitted flow 2026-12-02-15-02
        request: AuthorizationRequest, // iws-ipp receive the Executor-derived tool resource scope 2026-12-02-15-02
        cost: u64, // iws-ipp reserve the declared tool-effect cost 2026-12-02-15-02
    ) -> Result<Option<EffectReservation>, PolicyFault> { // iws-ipp return a held grant reservation 2026-12-02-15-02
        let grant = match self.root_handle(incidence) { // iws-ipp resolve only the root attached to this incidence 2026-12-02-15-02
            Ok(grant) => grant, // iws-ipp continue with the bound root grant 2026-12-02-15-02
            Err(GrantFault::Unavailable) => return Err(PolicyFault::Unavailable), // iws-ipp fail closed on unavailable grant state 2026-12-02-15-02
            Err(fault) => return Err(PolicyFault::GrantDenied(GrantDecisionEvidence::from_request(&request, GrantDecision::Denied, Some(fault)))), // iws-ipp return bounded evidence for a missing or foreign root 2026-12-02-15-02
        }; // iws-ipp finish root grant lookup 2026-12-02-15-02
        match self.reserve_effect(&grant, request.clone(), cost) { // iws-ipp atomically check and reserve the exact effect 2026-12-02-15-02
            Ok(reservation) => Ok(Some(reservation)), // iws-ipp return the reservation for dispatch settlement 2026-12-02-15-02
            Err(GrantFault::Unavailable) => Err(PolicyFault::Unavailable), // iws-ipp distinguish policy-state failure from denial 2026-12-02-15-02
            Err(fault) => Err(PolicyFault::GrantDenied(GrantDecisionEvidence::from_request(&request, GrantDecision::Denied, Some(fault)))), // iws-ipp preserve the scoped denial reason 2026-12-02-15-02
        } // iws-ipp finish reservation outcome mapping 2026-12-02-15-02
    } // iws-ipp finish Agent tool-effect reservation 2026-12-02-15-02
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

#[derive(Clone)] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
pub struct GrantHandle { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    state: Weak<Mutex<GrantState>>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    id: u64, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

pub struct EffectReservation { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    state: Weak<Mutex<GrantState>>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    grant_id: u64, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    chain: Vec<u64>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    local_policy: GrantSpec, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    request: AuthorizationRequest, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    cost: u64, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    committed: bool, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

impl EffectReservation { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    pub fn allowed_evidence(&self) -> GrantDecisionEvidence { // iws-ipp expose the reserved effect's bounded allow evidence 2026-12-02-15-02
        GrantDecisionEvidence::from_request( // iws-ipp bind audit evidence to the exact reserved request 2026-12-02-15-02
            &self.request, // iws-ipp retain the immutable resource and branch selection 2026-12-02-15-02
            GrantDecision::Allowed, // iws-ipp identify the reserved effect as allowed 2026-12-02-15-02
            None, // iws-ipp omit a denial reason for an allowed effect 2026-12-02-15-02
        ) // iws-ipp finish the effect allow evidence 2026-12-02-15-02
    } // iws-ipp finish the reserved effect evidence accessor 2026-12-02-15-02

    pub fn denied_evidence(&self, fault: GrantFault) -> GrantDecisionEvidence { // iws-ipp retain a terminal recheck denial reason 2026-12-02-15-02
        GrantDecisionEvidence::from_request( // iws-ipp bind denial evidence to the saved reservation request 2026-12-02-15-02
            &self.request, // iws-ipp retain the original resource and branch selection 2026-12-02-15-02
            GrantDecision::Denied, // iws-ipp identify the failed effect recheck 2026-12-02-15-02
            Some(fault), // iws-ipp persist the bounded grant fault reason 2026-12-02-15-02
        ) // iws-ipp finish the effect denial evidence 2026-12-02-15-02
    } // iws-ipp finish the reserved effect denial accessor 2026-12-02-15-02

    pub fn commit(&mut self) -> Result<(), GrantFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        if self.committed { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            return Err(GrantFault::InvalidGrant); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let shared = self.state.upgrade().ok_or(GrantFault::Unavailable)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let mut state = shared.lock().map_err(|_| GrantFault::Unavailable)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let chain = ancestor_chain(&state, self.grant_id)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        if chain != self.chain { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            return Err(GrantFault::UnknownGrant); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        check_request_on_chain( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            &state, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            &chain, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            &self.local_policy, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            &self.request, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Instant::now(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        )?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        for id in &chain { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            let record = state.grants.get(id).ok_or(GrantFault::UnknownGrant)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            if *id == self.grant_id && record.reserved_effects < self.cost { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                return Err(GrantFault::Unavailable); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            if *id != self.grant_id // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                && record.spec.budget.is_some() // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                && record.reserved_children < self.cost // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                return Err(GrantFault::Unavailable); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            if record.spec.budget.is_some() && record.spent.checked_add(self.cost).is_none() { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                return Err(GrantFault::Unavailable); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            if record // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .allocation_remaining // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .is_some_and(|allocation| allocation < self.cost) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                return Err(GrantFault::Unavailable); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            if record.active_effects.checked_add(1).is_none() { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                return Err(GrantFault::Unavailable); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        for id in &chain { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            let record = state.grants.get_mut(id).ok_or(GrantFault::UnknownGrant)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            if *id == self.grant_id { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                record.reserved_effects = record // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    .reserved_effects // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    .checked_sub(self.cost) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    .ok_or(GrantFault::Unavailable)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            } else if record.spec.budget.is_some() { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                record.reserved_children = record // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    .reserved_children // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    .checked_sub(self.cost) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    .ok_or(GrantFault::Unavailable)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            if record.spec.budget.is_some() { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                record.spent = record // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    .spent // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    .checked_add(self.cost) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    .ok_or(GrantFault::Unavailable)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            if let Some(allocation) = &mut record.allocation_remaining { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                *allocation -= self.cost; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            record.active_effects += 1; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        self.committed = true; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        Ok(()) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

impl Drop for EffectReservation { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    fn drop(&mut self) { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        if self.committed { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            if let Some(shared) = self.state.upgrade() { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                let mut state = shared.lock().unwrap_or_else(|error| error.into_inner()); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                for id in &self.chain { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    if let Some(record) = state.grants.get_mut(id) { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                        if record.active_effects > 0 { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                            record.active_effects -= 1; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } else if let Some(shared) = self.state.upgrade() { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            let mut state = shared.lock().unwrap_or_else(|error| error.into_inner()); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            if let Some(record) = state.grants.get_mut(&self.grant_id) { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                if record.reserved_effects >= self.cost { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    record.reserved_effects -= self.cost; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

fn policy_fault(fault: GrantFault) -> PolicyFault { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    match fault { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        GrantFault::Unavailable => PolicyFault::Unavailable, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        _ => PolicyFault::Denied, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

fn expiry_is_subset(requested: Option<Instant>, parent: Option<Instant>) -> bool { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    match (requested, parent) { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        (_, None) => true, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        (Some(requested), Some(parent)) => requested <= parent, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        (None, Some(_)) => false, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

fn budget_is_subset(requested: Option<u64>, parent: Option<u64>) -> bool { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    match (requested, parent) { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        (_, None) => true, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        (Some(requested), Some(parent)) => requested <= parent, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        (None, Some(_)) => false, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

fn check_not_expired(spec: &GrantSpec, now: Instant) -> Result<(), GrantFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    if spec.expires_at.is_some_and(|expires_at| now >= expires_at) { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        Err(GrantFault::Expired) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } else { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        Ok(()) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

fn ancestor_chain(state: &GrantState, grant_id: u64) -> Result<Vec<u64>, GrantFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    let mut chain = Vec::new(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    let mut current = Some(grant_id); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    while let Some(id) = current { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        if chain.len() == MAX_GRANT_DEPTH { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            return Err(GrantFault::Unavailable); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let record = state.grants.get(&id).ok_or(GrantFault::UnknownGrant)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        chain.push(id); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        current = record.parent; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    Ok(chain) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

fn check_action_on_chain( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    state: &GrantState, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    chain: &[u64], // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    local_policy: &GrantSpec, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    branch: &BranchPath, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    operation: GrantOperation, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    resource: Option<&ResourcePath>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    now: Instant, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
) -> Result<(), GrantFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    check_spec_action(local_policy, branch, operation, resource, now)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    for id in chain { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let record = state.grants.get(id).ok_or(GrantFault::UnknownGrant)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        if record.revoked { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            return Err(GrantFault::Revoked); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        check_spec_action(&record.spec, branch, operation, resource, now)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        check_budget_limit(record)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    Ok(()) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

fn check_request_on_chain( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    state: &GrantState, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    chain: &[u64], // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    local_policy: &GrantSpec, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    request: &AuthorizationRequest, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    now: Instant, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
) -> Result<(), GrantFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    check_action_on_chain( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        state, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        chain, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        local_policy, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        &request.branch, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        request.operation, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        Some(&request.resource), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        now, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    ) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

fn check_spec_action( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    spec: &GrantSpec, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    branch: &BranchPath, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    operation: GrantOperation, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    resource: Option<&ResourcePath>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    now: Instant, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
) -> Result<(), GrantFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    check_not_expired(spec, now)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    if operation == GrantOperation::Recall { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        return Err(GrantFault::ConstructorRecallRequired); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    let minimum_level = operation // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        .minimum_level() // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        .ok_or(GrantFault::ConstructorRecallRequired)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    if spec.level < minimum_level // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        || !spec.operations.contains(&operation) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        || !spec.branch.contains(branch) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        || resource // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .is_some_and(|requested| !spec.resources.iter().any(|scope| scope.contains(requested))) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        return Err(GrantFault::Denied); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    Ok(()) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

fn available_budget(record: &GrantRecord) -> Result<Option<u64>, GrantFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    record // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        .spec // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        .budget // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        .map(|limit| { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            let used = record // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .spent // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .checked_add(record.reserved_children) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .and_then(|value| value.checked_add(record.reserved_effects)) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .ok_or(GrantFault::Unavailable)?; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            limit.checked_sub(used).ok_or(GrantFault::BudgetExhausted) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        }) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        .transpose() // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

fn check_budget_limit(record: &GrantRecord) -> Result<(), GrantFault> { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    available_budget(record).map(|_| ()) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

#[cfg(test)] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
mod tests { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    use std::sync::{Arc, Barrier}; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    use std::time::Duration; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    use super::*; // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    fn branch(segments: &[&str]) -> BranchPath { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        BranchPath::new(segments.iter().copied()).expect("branch segments are valid") // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    fn resource(segments: &[&str]) -> ResourcePath { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        ResourcePath::new(segments.iter().copied()).expect("resource segments are valid") // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    fn spec( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        level: GrantLevel, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        operations: &[GrantOperation], // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        resources: &[ResourcePath], // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        branch: BranchPath, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        expires_at: Option<Instant>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        budget: Option<u64>, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    ) -> GrantSpec { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        GrantSpec::new( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            level, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            operations.iter().copied(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            resources.iter().cloned(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            branch, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            expires_at, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            budget, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        ) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        .expect("grant fixture is bounded") // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    fn full_operations() -> [GrantOperation; 5] { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        [ // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            GrantOperation::View, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            GrantOperation::Invoke, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            GrantOperation::Dispatch, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            GrantOperation::SetRoutes, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            GrantOperation::Delegate, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        ] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    fn guard_with_budget(budget: Option<u64>) -> GrantPolicyGuard { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let root = spec( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            GrantLevel::Manage, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            &full_operations(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            &[resource(&["corpus"])], // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            BranchPath::root(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            None, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            budget, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        ); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let local = spec( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            GrantLevel::Manage, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            &full_operations(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            &[resource(&["corpus"])], // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            BranchPath::root(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            None, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            None, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        ); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        GrantPolicyGuard::new(root, local).expect("root grant is within local policy") // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    fn request( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        branch: BranchPath, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        operation: GrantOperation, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        resource: ResourcePath, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    ) -> AuthorizationRequest { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        AuthorizationRequest::new(branch, operation, resource) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    #[test] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    fn child_grant_respects_branch_and_narrower_receiver_corpus() { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let root_branch = BranchPath::root(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let worker_branch = root_branch.child("worker").unwrap(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let guard = guard_with_budget(Some(4)) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .with_receiver_policy( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                worker_branch.clone(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                spec( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    GrantLevel::Execute, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    &[ // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                        GrantOperation::View, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                        GrantOperation::Invoke, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                        GrantOperation::Dispatch, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    ], // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    &[resource(&["corpus", "approved"])], // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    worker_branch.clone(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    None, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    Some(2), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                ), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            ) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .unwrap(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let incidence = iws_ipp_incidence::Incidence::allocate().unwrap().id(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let root = guard.bind_root(incidence).unwrap(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let child = guard // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .delegate( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                &root, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                spec( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    GrantLevel::Execute, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    &[GrantOperation::Dispatch], // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    &[resource(&["corpus", "approved", "reports"])], // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    worker_branch.clone(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    None, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    Some(2), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                ), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            ) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .unwrap(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        guard // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .authorize_grant( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                &child, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                &request( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    worker_branch.child("nested").unwrap(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    GrantOperation::Dispatch, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    resource(&["corpus", "approved", "reports", "q1"]), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                ), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            ) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .unwrap(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let grant_count_before_denial = guard.state.lock().unwrap().grants.len(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert!(matches!( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            guard.delegate( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                &root, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                spec( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    GrantLevel::Execute, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    &[GrantOperation::Dispatch], // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    &[resource(&["corpus", "private"])], // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    worker_branch.clone(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    None, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    Some(1), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                ), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            ), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Err(GrantFault::InvalidGrant) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        )); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert_eq!( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            guard.state.lock().unwrap().grants.len(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            grant_count_before_denial // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        ); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert_eq!( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            guard.authorize_grant( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                &child, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                &request( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    branch(&["sibling"]), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    GrantOperation::Dispatch, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    resource(&["corpus", "approved", "reports", "q1"]), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                ), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            ), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Err(GrantFault::Denied) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        ); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    #[test] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    fn manage_level_does_not_imply_delegate_or_constructor_recall() { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let root_spec = spec( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            GrantLevel::Manage, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            &[ // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                GrantOperation::View, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                GrantOperation::Invoke, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                GrantOperation::Dispatch, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                GrantOperation::SetRoutes, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            ], // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            &[resource(&["corpus"])], // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            BranchPath::root(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            None, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            None, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        ); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let guard = GrantPolicyGuard::new(root_spec.clone(), root_spec).unwrap(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let root = guard // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .bind_root(iws_ipp_incidence::Incidence::allocate().unwrap().id()) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .unwrap(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert!(matches!( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            guard.delegate( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                &root, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                spec( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    GrantLevel::Observe, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    &[GrantOperation::View], // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    &[resource(&["corpus", "notes"])], // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    branch(&["worker"]), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    None, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    None, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                ), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            ), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Err(GrantFault::Denied) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        )); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert_eq!( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            guard.authorize_grant( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                &root, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                &request( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    BranchPath::root(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    GrantOperation::Recall, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    resource(&["corpus"]), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                ), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            ), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Err(GrantFault::ConstructorRecallRequired) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        ); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    #[test] // iws-ipp verify the minimum grant levels and explicit operation checks 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    fn grant_levels_are_ceilings_not_blanket_permissions() { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        // iws-ipp prevent implicit operation rights from levels 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let local = spec( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            // iws-ipp define the receiving Executor's maximum grant 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            GrantLevel::Manage, // iws-ipp allow all levels locally 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            &full_operations(), // iws-ipp declare local operations explicitly 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            &[ResourcePath::root()], // iws-ipp allow all local resources 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            BranchPath::root(), // iws-ipp apply local limits to the root subtree 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            None,               // iws-ipp omit a local expiry 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            None,               // iws-ipp omit a local budget cap 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        ); // iws-ipp finish local policy fixture 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let observe = spec( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            // iws-ipp define an observe-only root 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            GrantLevel::Observe, // iws-ipp set the minimum grant level 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            &[GrantOperation::View], // iws-ipp explicitly grant view only 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            &[resource(&["corpus"])], // iws-ipp scope observation to one corpus 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            BranchPath::root(),  // iws-ipp bind observation to the root branch 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            None,                // iws-ipp omit a grant expiry 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            None,                // iws-ipp omit a grant budget 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        ); // iws-ipp finish observe-only grant 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let guard = GrantPolicyGuard::new(observe, local.clone()).unwrap(); // iws-ipp construct an observe-only guard 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let root = guard // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .bind_root(iws_ipp_incidence::Incidence::allocate().unwrap().id()) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .unwrap(); // iws-ipp bind the test incidence to its root grant 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        guard // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .authorize_grant( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                &root, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                &request( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    BranchPath::root(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    GrantOperation::View, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    resource(&["corpus", "notes"]), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                ), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            ) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .unwrap(); // iws-ipp permit explicitly granted observation 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert_eq!( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            guard.authorize_grant( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                &root, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                &request( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    BranchPath::root(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    GrantOperation::Dispatch, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    resource(&["corpus", "notes"]) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                ) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            ), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Err(GrantFault::Denied) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        ); // iws-ipp deny execution from an observe-only grant 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

        let execute = spec( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            // iws-ipp define an execute-level grant 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            GrantLevel::Execute, // iws-ipp allow execution but not management 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            &[GrantOperation::Dispatch], // iws-ipp explicitly grant dispatch 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            &[resource(&["corpus"])], // iws-ipp retain the same corpus boundary 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            BranchPath::root(),  // iws-ipp bind execution to the root branch 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            None,                // iws-ipp omit a grant expiry 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            None,                // iws-ipp omit a grant budget 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        ); // iws-ipp finish execute-level grant 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let guard = GrantPolicyGuard::new(execute, local.clone()).unwrap(); // iws-ipp construct an execute-level guard 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let root = guard // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .bind_root(iws_ipp_incidence::Incidence::allocate().unwrap().id()) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .unwrap(); // iws-ipp bind a separate test incidence 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        guard // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .authorize_grant( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                &root, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                &request( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    BranchPath::root(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    GrantOperation::Dispatch, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    resource(&["corpus", "notes"]), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                ), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            ) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .unwrap(); // iws-ipp permit explicitly granted dispatch 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert_eq!( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            guard.authorize_grant( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                &root, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                &request( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    BranchPath::root(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    GrantOperation::SetRoutes, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    resource(&["corpus", "notes"]) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                ) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            ), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Err(GrantFault::Denied) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        ); // iws-ipp deny route management without explicit level and operation 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

        let manage = spec( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            // iws-ipp define a manage-level grant 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            GrantLevel::Manage, // iws-ipp allow management-level operations 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            &[GrantOperation::SetRoutes], // iws-ipp explicitly grant route management only 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            &[resource(&["corpus"])], // iws-ipp retain the same corpus boundary 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            BranchPath::root(),       // iws-ipp bind management to the root branch 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            None,                     // iws-ipp omit a grant expiry 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            None,                     // iws-ipp omit a grant budget 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        ); // iws-ipp finish manage-level grant 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let guard = GrantPolicyGuard::new(manage, local).unwrap(); // iws-ipp construct a manage-level guard 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let root = guard // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .bind_root(iws_ipp_incidence::Incidence::allocate().unwrap().id()) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .unwrap(); // iws-ipp bind a final separate test incidence 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        guard // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .authorize_grant( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                &root, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                &request( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    BranchPath::root(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    GrantOperation::SetRoutes, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    resource(&["corpus", "notes"]), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                ), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            ) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .unwrap(); // iws-ipp permit explicitly granted route management 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp finish grant level boundary regression 2026-12-02-12-27 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    #[test] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    fn competing_children_cannot_reserve_the_same_last_unit() { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let guard = Arc::new(guard_with_budget(Some(1))); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let root = guard // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .bind_root(iws_ipp_incidence::Incidence::allocate().unwrap().id()) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .unwrap(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let barrier = Arc::new(Barrier::new(2)); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let mut workers = Vec::new(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        for name in ["worker-a", "worker-b"] { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            let guard = guard.clone(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            let root = root.clone(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            let barrier = barrier.clone(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            let branch = branch(&["placeholder"]).child(name).unwrap(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            workers.push(std::thread::spawn(move || { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                barrier.wait(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                guard.delegate( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    &root, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    spec( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                        GrantLevel::Execute, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                        &[GrantOperation::Dispatch], // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                        &[resource(&["corpus", name])], // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                        branch, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                        None, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                        Some(1), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    ), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                ) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            })); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let results: Vec<_> = workers // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .into_iter() // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .map(|worker| worker.join().unwrap()) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .collect(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert_eq!( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            results // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .iter() // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .filter(|result| matches!(result.as_ref(), Err(GrantFault::BudgetExhausted))) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                .count(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            1 // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        ); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let snapshot = guard.budget_snapshot(&root).unwrap(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert_eq!(snapshot.available, Some(0)); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert_eq!(snapshot.delegated, 1); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert_eq!(snapshot.spent, 0); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    #[test] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    fn ancestor_revocation_and_expiry_are_rechecked_before_use() { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let guard = guard_with_budget(Some(2)); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let root = guard // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .bind_root(iws_ipp_incidence::Incidence::allocate().unwrap().id()) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .unwrap(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let child_branch = branch(&["worker"]); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let child = guard // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .delegate( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                &root, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                spec( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    GrantLevel::Execute, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    &[GrantOperation::Dispatch], // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    &[resource(&["corpus", "approved"])], // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    child_branch.clone(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    Some(Instant::now() + Duration::from_secs(60)), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    Some(2), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                ), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            ) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .unwrap(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let mut reserved = guard // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .reserve_effect( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                &child, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                request( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    child_branch.clone(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    GrantOperation::Dispatch, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    resource(&["corpus", "approved", "file"]), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                ), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                1, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            ) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .unwrap(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        guard.revoke(&root).unwrap(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert_eq!(reserved.commit(), Err(GrantFault::Revoked)); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        drop(reserved); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let narrowed = spec( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            GrantLevel::Execute, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            &[GrantOperation::Dispatch], // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            &[resource(&["corpus", "approved"])], // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            child_branch.clone(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Some(Instant::now() - Duration::from_secs(1)), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Some(2), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        ); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        guard.narrow(&child, narrowed).unwrap(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert_eq!( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            guard.authorize_grant( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                &child, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                &request( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    child_branch, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    GrantOperation::Dispatch, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                    resource(&["corpus", "approved", "file"]), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
                ), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            ), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Err(GrantFault::Expired) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        ); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert_eq!(guard.budget_snapshot(&child).unwrap().reserved_effects, 0); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27

    #[test] // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    fn effect_budget_is_reserved_then_spent_or_returned_on_drop() { // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let guard = guard_with_budget(Some(2)); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let root = guard // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .bind_root(iws_ipp_incidence::Incidence::allocate().unwrap().id()) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            .unwrap(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let request = request( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            BranchPath::root(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            GrantOperation::Dispatch, // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            resource(&["corpus", "file"]), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        ); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let reservation = guard.reserve_effect(&root, request.clone(), 1).unwrap(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let reserved = guard.budget_snapshot(&root).unwrap(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert_eq!(reserved.available, Some(1)); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert_eq!(reserved.reserved_effects, 1); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert_eq!(reserved.spent, 0); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        drop(reservation); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let refunded = guard.budget_snapshot(&root).unwrap(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert_eq!(refunded.available, Some(2)); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert_eq!(refunded.reserved_effects, 0); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert_eq!(refunded.spent, 0); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let mut committed = guard.reserve_effect(&root, request.clone(), 2).unwrap(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        committed.commit().unwrap(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let in_flight = guard.budget_snapshot(&root).unwrap(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert_eq!(in_flight.active_effects, 1); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert_eq!(guard.release(&root), Err(GrantFault::Busy)); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        drop(committed); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        let spent = guard.budget_snapshot(&root).unwrap(); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert_eq!(spent.available, Some(0)); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert_eq!(spent.reserved_effects, 0); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert_eq!(spent.active_effects, 0); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert_eq!(spent.spent, 2); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        assert_eq!( // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            guard.reserve_effect(&root, request, 1).err(), // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
            Some(GrantFault::BudgetExhausted) // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
        ); // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
    } // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
} // iws-ipp enforce branch-scoped grants, budgets and policy evidence 2026-12-02-12-27
