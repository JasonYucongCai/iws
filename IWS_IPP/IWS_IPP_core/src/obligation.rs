use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ObligationStatus {
    Satisfied,
    Conditional,
    Unsupported,
    Conflicting,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ConstructionObligation {
    pub obligation_id: String,
    pub source_ref: String,
    pub applies_to: Vec<String>,
    pub owner: String,
    pub requirement: String,
    pub verification_method: String,
    pub acceptance_criterion: String,
    pub status: ObligationStatus,
    pub evidence_refs: Vec<String>,
    pub mandatory: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undischarged_assumption: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activation_restriction: Option<String>,
}

impl ConstructionObligation {
    pub fn is_discharged(&self) -> bool {
        self.status == ObligationStatus::Satisfied
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConstructionDisposition {
    Constructed,
    Conditional,
    Rejected,
}

pub fn disposition_for(obligations: &[ConstructionObligation]) -> ConstructionDisposition {
    if obligations.iter().any(|obligation| {
        obligation.mandatory
            && matches!(
                obligation.status,
                ObligationStatus::Conflicting | ObligationStatus::Unsupported
            )
    }) {
        return ConstructionDisposition::Rejected;
    }

    if obligations
        .iter()
        .any(|obligation| obligation.mandatory && !obligation.is_discharged())
    {
        return ConstructionDisposition::Conditional;
    }

    ConstructionDisposition::Constructed
}
