#![forbid(unsafe_code)]

pub mod sqlite;

use async_trait::async_trait;
use serde::{Deserialize, Deserializer, Serialize};
use thiserror::Error;

pub use iws_agentic::workflow::{TurnOutcome, TurnOutcomeStatus};

pub const TURN_ENVELOPE_VERSION: u16 = 1;
pub const MAX_SESSION_ID_BYTES: usize = 128;
pub const MAX_MESSAGE_ID_BYTES: usize = 128;
pub const MAX_MESSAGE_CONTENT_BYTES: usize = 128 * 1024;
pub const DEFAULT_TURN_DIAGNOSTICS_LIMIT: u32 = 100;
pub const MAX_TURN_DIAGNOSTICS_LIMIT: u32 = 500;
pub const MAX_TURN_DIAGNOSTIC_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize)]
#[serde(transparent)]
pub struct SessionId(String);

impl<'de> Deserialize<'de> for SessionId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Self::parse(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

impl SessionId {
    pub(crate) fn is_valid(value: &str) -> bool { // iws-agent share the bounded session-ID contract with persisted-row checks 2026-12-17-19-01
        !value.is_empty() // iws-agent reject empty session identities without allocating 2026-12-17-19-01
            && value.len() <= MAX_SESSION_ID_BYTES // iws-agent preserve the UTF-8 byte limit used by parsing 2026-12-17-19-01
            && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')) // iws-agent accept only path-safe ASCII identity bytes 2026-12-17-19-01
    } // iws-agent finish shared session-ID validation 2026-12-17-19-01

    pub fn parse(value: impl Into<String>) -> Result<Self, HistoryError> {
        let value = value.into();
        if !Self::is_valid(&value) { // iws-agent keep construction aligned with persisted session-ID validation 2026-12-17-19-01
            return Err(HistoryError::InvalidSessionId);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub project_id: SessionId,
    pub name: String,
}

pub fn project_name(value: &str) -> Result<&str, HistoryError> {
    let name = value.trim();
    if name.is_empty() || name.chars().count() > 100 || name.chars().any(char::is_control) {
        return Err(HistoryError::Rejected);
    }
    Ok(name)
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MessageRole {
    User,
    Assistant,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ChatMessage {
    pub message_id: String,
    pub session_id: SessionId,
    pub role: MessageRole,
    pub content: String,
    pub created_at_unix_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<TurnOutcome>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TurnError {
    pub code: String,
    pub message: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TurnEnvelope {
    pub version: u16,
    pub outcome: TurnOutcome,
    pub message: ChatMessage,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<TurnError>,
}

#[derive(Clone, Copy, Debug, Error, Eq, PartialEq)]
#[error("turn envelope is invalid")]
pub struct TurnEnvelopeError;

impl TurnEnvelope {
    pub fn new(outcome: TurnOutcome, mut message: ChatMessage) -> Result<Self, TurnEnvelopeError> {
        let error = if outcome.status.requires_error() {
            Some(TurnError {
                code: outcome.reason_code.clone().ok_or(TurnEnvelopeError)?,
                message: message.content.clone(),
            })
        } else {
            None
        };
        message.outcome = None;
        let envelope = Self {
            version: TURN_ENVELOPE_VERSION,
            outcome,
            message,
            error,
        };
        envelope
            .is_valid()
            .then_some(envelope)
            .ok_or(TurnEnvelopeError)
    }

    pub fn is_valid(&self) -> bool {
        self.version == TURN_ENVELOPE_VERSION
            && self.outcome.is_valid()
            && self.message.role == MessageRole::Assistant
            && self.message.outcome.is_none()
            && !self.message.message_id.trim().is_empty()
            && self.message.message_id.len() <= MAX_MESSAGE_ID_BYTES
            && self.message.content.len() <= MAX_MESSAGE_CONTENT_BYTES
            && i64::try_from(self.message.created_at_unix_ms).is_ok()
            && (!self.outcome.status.is_success() || !self.message.content.trim().is_empty())
            && match (&self.error, self.outcome.status.requires_error()) {
                (Some(error), true) => {
                    self.outcome.reason_code.as_deref() == Some(error.code.as_str())
                        && error.message == self.message.content
                        && !error.message.trim().is_empty()
                }
                (None, false) => true,
                _ => false,
            }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SessionSummary {
    pub session_id: SessionId,
    pub title: String,
    pub created_at_unix_ms: u64,
    pub updated_at_unix_ms: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum SessionUpdate {
    Rename { name: String },
    Move { project_id: Option<String> },
}

#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum HistoryError {
    #[error("session identifier is invalid")]
    InvalidSessionId,
    #[error("session does not exist")]
    SessionNotFound,
    #[error("history storage is unavailable")]
    Unavailable,
    #[error("history storage rejected the operation")]
    Rejected,
}

/// A persisted trace whose serialized `diagnostics` value is byte-bounded by
/// SQLite history storage.
#[cfg_attr(feature = "openapi", derive(schemars::JsonSchema))] //DeepSeek-V4-flash
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)] //DeepSeek-V4-flash
#[serde(deny_unknown_fields)] //DeepSeek-V4-flash
pub struct TurnDiagnostics {
    //DeepSeek-V4-flash
    pub message_id: String, //DeepSeek-V4-flash
    /// Bounded snapshot of what the turn did: model rounds, notes, and tool events. //DeepSeek-V4-flash
    pub diagnostics: serde_json::Value, //DeepSeek-V4-flash
} //DeepSeek-V4-flash

#[async_trait]
pub trait ChatHistoryStore: Send + Sync {
    async fn create_session(&self, now_unix_ms: u64) -> Result<SessionSummary, HistoryError>;
    async fn list_sessions(&self, limit: u32) -> Result<Vec<SessionSummary>, HistoryError>;
    async fn get_messages(
        &self,
        session_id: &SessionId,
        limit: u32,
    ) -> Result<Vec<ChatMessage>, HistoryError>;
    async fn append_message(&self, message: ChatMessage) -> Result<(), HistoryError>;
    async fn delete_session(&self, session_id: &SessionId) -> Result<(), HistoryError>;
    async fn update_session(
        &self,
        session_id: &SessionId,
        update: SessionUpdate,
    ) -> Result<(), HistoryError>;
    async fn list_projects(&self) -> Result<Vec<Project>, HistoryError>;
    async fn create_project(&self, name: String) -> Result<Project, HistoryError>;
    async fn rename_project(
        &self,
        project_id: &SessionId,
        name: String,
    ) -> Result<(), HistoryError>;
    async fn delete_project(&self, project_id: &SessionId) -> Result<(), HistoryError>;
    async fn project_sessions(
        &self,
        project_id: &SessionId,
        limit: u32,
    ) -> Result<Vec<SessionSummary>, HistoryError>;

    /// Persist the diagnostics snapshot for one assistant message. Default //DeepSeek-V4-flash
    /// implementations ignore it so lightweight stores stay valid. //DeepSeek-V4-flash
    async fn record_turn_diagnostics(
        //DeepSeek-V4-flash
        &self,                         //DeepSeek-V4-flash
        _diagnostics: TurnDiagnostics, //DeepSeek-V4-flash
    ) -> Result<(), HistoryError> {
        //DeepSeek-V4-flash
        Ok(()) //DeepSeek-V4-flash
    } //DeepSeek-V4-flash

    /// Returns up to `limit` recent records in chronological order; valid limits //DeepSeek-V4-flash
    /// are `1..=MAX_TURN_DIAGNOSTICS_LIMIT`. //DeepSeek-V4-flash
    async fn turn_diagnostics(
        //DeepSeek-V4-flash
        &self,                   //DeepSeek-V4-flash
        _session_id: &SessionId, //DeepSeek-V4-flash
        _limit: u32,             //DeepSeek-V4-flash
    ) -> Result<Vec<TurnDiagnostics>, HistoryError> {
        //DeepSeek-V4-flash
        Ok(Vec::new()) //DeepSeek-V4-flash
    } //DeepSeek-V4-flash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_names_are_trimmed_and_validated() {
        assert_eq!(project_name("  Study notes  "), Ok("Study notes"));
        for invalid in [" ", "two\nlines", &"a".repeat(101)] {
            assert_eq!(project_name(invalid), Err(HistoryError::Rejected));
        }
    }

    #[test]
    fn turn_envelope_constructor_does_not_return_an_invalid_envelope() {
        let session_id = SessionId::parse("test-session").unwrap();
        let make_message = |role, content: &str| ChatMessage {
            message_id: "message-1".to_owned(),
            session_id: session_id.clone(),
            role,
            content: content.to_owned(),
            created_at_unix_ms: 0,
            outcome: None,
        };
        for outcome in [
            TurnOutcome::new(TurnOutcomeStatus::Failed, None),
            TurnOutcome::new(
                TurnOutcomeStatus::Completed,
                Some("AGENT_FAILED".to_owned()),
            ),
            TurnOutcome::new(
                TurnOutcomeStatus::Failed,
                Some("../private/path".to_owned()),
            ),
        ] {
            assert_eq!(
                TurnEnvelope::new(outcome, make_message(MessageRole::Assistant, "failed")),
                Err(TurnEnvelopeError)
            );
        }

        assert_eq!(
            TurnEnvelope::new(
                TurnOutcome::new(TurnOutcomeStatus::Failed, Some("AGENT_FAILED".to_owned())),
                make_message(MessageRole::Assistant, ""),
            ),
            Err(TurnEnvelopeError)
        );
        assert_eq!(
            TurnEnvelope::new(
                TurnOutcome::completed(),
                make_message(MessageRole::User, "not an assistant message"),
            ),
            Err(TurnEnvelopeError)
        );
    }

    #[test]
    fn turn_envelope_constructor_accepts_valid_terminal_outcomes() {
        let session_id = SessionId::parse("test-session").unwrap();
        for outcome in [
            TurnOutcome::completed(),
            TurnOutcome::new(
                TurnOutcomeStatus::Escalated,
                Some("AGENT_HUMAN_INPUT_REQUIRED".to_owned()),
            ),
            TurnOutcome::new(
                TurnOutcomeStatus::Failed,
                Some("AGENT_MODEL_FAILED".to_owned()),
            ),
        ] {
            let envelope = TurnEnvelope::new(
                outcome,
                ChatMessage {
                    message_id: "message-1".to_owned(),
                    session_id: session_id.clone(),
                    role: MessageRole::Assistant,
                    content: "terminal response".to_owned(),
                    created_at_unix_ms: 0,
                    outcome: Some(TurnOutcome::completed()),
                },
            )
            .expect("valid outcomes construct valid envelopes");

            assert!(envelope.is_valid());
            assert!(envelope.message.outcome.is_none());
        }
    }

    #[test]
    fn successful_turn_envelopes_reject_blank_content() {
        let session_id = SessionId::parse("test-session").unwrap();
        for outcome in [
            TurnOutcome::completed(),
            TurnOutcome::new(
                TurnOutcomeStatus::Escalated,
                Some("AGENT_HUMAN_INPUT_REQUIRED".to_owned()),
            ),
        ] {
            for content in ["", " \t\r\n"] {
                let message = ChatMessage {
                    message_id: "message-1".to_owned(),
                    session_id: session_id.clone(),
                    role: MessageRole::Assistant,
                    content: content.to_owned(),
                    created_at_unix_ms: 0,
                    outcome: None,
                };
                assert_eq!(
                    TurnEnvelope::new(outcome.clone(), message.clone()),
                    Err(TurnEnvelopeError)
                );
                assert!(
                    !TurnEnvelope {
                        version: TURN_ENVELOPE_VERSION,
                        outcome: outcome.clone(),
                        message,
                        error: None,
                    }
                    .is_valid()
                );
            }

            assert!(
                TurnEnvelope::new(
                    outcome,
                    ChatMessage {
                        message_id: "message-1".to_owned(),
                        session_id: session_id.clone(),
                        role: MessageRole::Assistant,
                        content: "Response".to_owned(),
                        created_at_unix_ms: 0,
                        outcome: None,
                    },
                )
                .is_ok()
            );
        }
    }

    #[test]
    fn session_id_deserialization_uses_parser_validation() {
        let valid = SessionId::parse("valid-session_1").unwrap();
        let encoded = serde_json::to_string(&valid).unwrap();
        assert_eq!(encoded, "\"valid-session_1\"");
        assert_eq!(serde_json::from_str::<SessionId>(&encoded).unwrap(), valid);

        let boundary = "s".repeat(MAX_SESSION_ID_BYTES);
        let encoded_boundary = serde_json::to_string(&boundary).unwrap();
        assert_eq!(
            serde_json::from_str::<SessionId>(&encoded_boundary)
                .unwrap()
                .as_str(),
            boundary
        );

        let mut invalid_ids = vec![
            String::new(),
            "contains spaces".to_owned(),
            "bad/path".to_owned(),
        ];
        invalid_ids.push("x".repeat(MAX_SESSION_ID_BYTES + 1));
        for value in invalid_ids {
            let encoded = serde_json::to_string(&value).unwrap();
            assert!(serde_json::from_str::<SessionId>(&encoded).is_err());
        }
    }

    #[test]
    fn turn_envelope_rejects_unpersistable_message_fields() {
        let session_id = SessionId::parse("test-session").unwrap();
        let make_message = |message_id: String, content: String, created_at_unix_ms| ChatMessage {
            message_id,
            session_id: session_id.clone(),
            role: MessageRole::Assistant,
            content,
            created_at_unix_ms,
            outcome: None,
        };

        let invalid_messages = vec![
            make_message(String::new(), "Response".to_owned(), 0),
            make_message(" \t".to_owned(), "Response".to_owned(), 0),
            make_message(
                "x".repeat(MAX_MESSAGE_ID_BYTES + 1),
                "Response".to_owned(),
                0,
            ),
            make_message(
                "message-1".to_owned(),
                "x".repeat(MAX_MESSAGE_CONTENT_BYTES + 1),
                0,
            ),
            make_message(
                "message-1".to_owned(),
                "Response".to_owned(),
                i64::MAX as u64 + 1,
            ),
        ];
        for message in invalid_messages {
            assert_eq!(
                TurnEnvelope::new(TurnOutcome::completed(), message),
                Err(TurnEnvelopeError)
            );
        }

        let boundary_session = SessionId::parse("s".repeat(MAX_SESSION_ID_BYTES))
            .expect("the exact ID limit is valid");
        let boundary_envelope = TurnEnvelope::new(
            TurnOutcome::completed(),
            ChatMessage {
                message_id: "m".repeat(MAX_MESSAGE_ID_BYTES),
                session_id: boundary_session,
                role: MessageRole::Assistant,
                content: "x".repeat(MAX_MESSAGE_CONTENT_BYTES),
                created_at_unix_ms: i64::MAX as u64,
                outcome: None,
            },
        )
        .expect("exact history limits remain valid");
        assert!(boundary_envelope.is_valid());

        let mut inconsistent_error = TurnEnvelope::new(
            TurnOutcome::new(TurnOutcomeStatus::Failed, Some("AGENT_FAILED".to_owned())),
            make_message("message-1".to_owned(), "failure details".to_owned(), 0),
        )
        .expect("consistent failure content is valid");
        inconsistent_error
            .error
            .as_mut()
            .expect("failed outcomes include an error")
            .message = "different failure details".to_owned();
        assert!(!inconsistent_error.is_valid());
    }
}
