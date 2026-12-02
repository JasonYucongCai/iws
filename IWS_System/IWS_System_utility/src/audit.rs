use std::io::{self, Write};
use std::path::Path;
use std::thread;
use std::time::Duration;

use async_trait::async_trait;
use iws_agent_history::{
    ChatHistoryStore, ChatMessage, HistoryError, MAX_MESSAGE_CONTENT_BYTES, MAX_MESSAGE_ID_BYTES,
    MAX_TURN_DIAGNOSTIC_BYTES, MAX_TURN_DIAGNOSTICS_LIMIT, MessageRole, Project, SessionId,
    SessionSummary, SessionUpdate, TurnDiagnostics, TurnOutcome, TurnOutcomeStatus, sqlite,
};
use iws_ipp::canonical::canonical_json;
use iws_ipp_runtime::ports::{
    AgentModelRoundAuditEvent, AgentToolAuditEvent, AuditEvent, AuditFault, AuditReceipt,
    AuditStore, MAX_AGENT_MODEL_ROUND_AUDIT_EVENT_BYTES, MAX_AGENT_TOOL_AUDIT_EVENT_BYTES,
};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
use tokio::sync::{mpsc, oneshot};

const DEFAULT_QUEUE_CAPACITY: usize = 64;
const APPLICATION_ID: i64 = 0x4957_5341;
const SCHEMA_VERSION: i64 = 4; //DeepSeek-V4-flash
type HistoryJob = Box<dyn FnOnce(&Connection) + Send>;

struct CappedJsonWriter {
    bytes: Vec<u8>,
    max_bytes: usize,
}

impl CappedJsonWriter {
    fn new(max_bytes: usize) -> Self {
        Self {
            bytes: Vec::with_capacity(max_bytes),
            max_bytes,
        }
    }
}

impl Write for CappedJsonWriter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let next_size = self
            .bytes
            .len()
            .checked_add(buffer.len())
            .ok_or_else(|| io::Error::other("JSON value exceeds its byte limit"))?;
        if next_size > self.max_bytes {
            return Err(io::Error::other("JSON value exceeds its byte limit"));
        }
        self.bytes.extend_from_slice(buffer);
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Clone)]
pub struct SqliteAuditStore {
    sender: mpsc::Sender<WorkerMessage>,
    projects: Option<sqlite::ProjectFiles>,
}

impl SqliteAuditStore {
    pub async fn local_preference(&self, key: String) -> Result<bool, HistoryError> {
        self.worker_job(true, move |connection| {
            connection
                .query_row(
                    "SELECT enabled FROM local_preferences WHERE key = ?1",
                    [key],
                    |row| row.get(0),
                )
                .optional()
                .map(|value| value.unwrap_or(false))
                .map_err(|_| HistoryError::Unavailable)
        })
        .await
    }

    pub async fn set_local_preference(
        &self,
        key: String,
        enabled: bool,
    ) -> Result<(), HistoryError> {
        self.worker_job(true, move |connection| {
            connection
                .execute(
                    "INSERT INTO local_preferences (key, enabled) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET enabled = excluded.enabled",
                    params![key, enabled],
                )
                .map(|_| ())
                .map_err(|_| HistoryError::Unavailable)
        })
        .await
    }

    async fn history_job<Output: Send + 'static>(
        &self,
        job: impl FnOnce(&Connection) -> Result<Output, HistoryError> + Send + 'static,
    ) -> Result<Output, HistoryError> {
        self.worker_job(false, job).await
    }

    async fn worker_job<Output: Send + 'static>(
        &self,
        preference: bool,
        job: impl FnOnce(&Connection) -> Result<Output, HistoryError> + Send + 'static,
    ) -> Result<Output, HistoryError> {
        let (sender, receiver) = oneshot::channel();
        let job: HistoryJob = Box::new(move |connection| { let _ = sender.send(job(connection)); });
        self.sender
            .send(if preference { WorkerMessage::Preference(job) } else { WorkerMessage::History(job) })
            .await
            .map_err(|_| HistoryError::Unavailable)?;
        receiver.await.map_err(|_| HistoryError::Unavailable)?
    }

    async fn project_job<Output: Send + 'static>(
        &self,
        job: impl FnOnce(&Connection, Option<&sqlite::ProjectFiles>) -> Result<Output, HistoryError> + Send + 'static,
    ) -> Result<Output, HistoryError> {
        let projects = self.projects.clone();
        self.history_job(move |connection| job(connection, projects.as_ref())).await
    }

    pub async fn open(path: impl AsRef<Path>) -> Result<Self, AuditStoreOpenError> {
        Self::open_with_capacity(path, DEFAULT_QUEUE_CAPACITY).await
    }

    pub async fn open_with_capacity(
        path: impl AsRef<Path>,
        capacity: usize,
    ) -> Result<Self, AuditStoreOpenError> {
        Self::open_worker(path.as_ref(), capacity, None).await
    }

    pub async fn open_with_history(
        path: impl AsRef<Path>,
        sessions: std::path::PathBuf,
        projects: std::path::PathBuf,
    ) -> Result<Self, AuditStoreOpenError> {
        Self::open_worker(path.as_ref(), DEFAULT_QUEUE_CAPACITY, Some((sessions, projects))).await
    }

    async fn open_worker(
        path: &Path,
        capacity: usize,
        history: Option<(std::path::PathBuf, std::path::PathBuf)>,
    ) -> Result<Self, AuditStoreOpenError> {
        if capacity == 0 {
            return Err(AuditStoreOpenError::ZeroCapacity);
        }
        let path = path.to_path_buf();
        let projects = history.as_ref().and_then(|(_, path)| path.parent())
            .map(|path| sqlite::ProjectFiles::new(path.to_path_buf()));
        let (sender, receiver) = mpsc::channel(capacity);
        let (startup_sender, startup_receiver) = oneshot::channel();
        thread::Builder::new()
            .name("iws-audit-sqlite".to_owned())
            .spawn(move || run_worker(path, history, receiver, startup_sender))
            .map_err(|error| AuditStoreOpenError::WorkerStart(error.to_string()))?;
        startup_receiver
            .await
            .map_err(|_| AuditStoreOpenError::WorkerStopped)??;
        Ok(Self { sender, projects })
    }

    pub async fn verify_chain(&self) -> Result<AuditChainHead, AuditStoreError> {
        let (response_sender, response_receiver) = oneshot::channel();
        self.sender
            .send(WorkerMessage::Verify(response_sender))
            .await
            .map_err(|_| AuditStoreError::WorkerStopped)?;
        response_receiver
            .await
            .map_err(|_| AuditStoreError::WorkerStopped)?
    }
}

#[async_trait]
impl AuditStore for SqliteAuditStore {
    async fn reserve_incidence(&self) -> Result<iws_ipp_incidence::Incidence, AuditFault> { // iws-incidence durable allocation 2026-12-01-22-14
        let number = self.worker_job(true, |connection| { // iws-incidence durable allocation 2026-12-01-22-14
            connection.query_row( // iws-incidence durable allocation 2026-12-01-22-14
                "INSERT INTO ipp_incidence_sequence (singleton, last_reserved) VALUES (1, 1000000000000)
                 ON CONFLICT(singleton) DO UPDATE SET last_reserved = last_reserved + 1
                 WHERE last_reserved < 9007199254740991 RETURNING last_reserved", // iws-incidence durable allocation 2026-12-01-22-14
                [], |row| row.get::<_, i64>(0), // iws-incidence durable allocation 2026-12-01-22-14
            ).map_err(|_| HistoryError::Unavailable) // iws-incidence durable allocation 2026-12-01-22-14
        }).await.map_err(|_| AuditFault::Unavailable)?; // iws-incidence durable allocation 2026-12-01-22-14
        u64::try_from(number).ok().and_then(iws_ipp_incidence::Incidence::from_reserved_number).ok_or(AuditFault::Unavailable) // iws-incidence durable allocation 2026-12-01-22-14
    } // iws-incidence durable allocation 2026-12-01-22-14

    async fn append(&self, event: AuditEvent) -> Result<AuditReceipt, AuditFault> {
        let (response_sender, response_receiver) = oneshot::channel();
        self.sender
            .send(WorkerMessage::Append(Box::new(event), response_sender))
            .await
            .map_err(|_| AuditFault::Unavailable)?;
        response_receiver
            .await
            .map_err(|_| AuditFault::Unavailable)?
            .map_err(|_| AuditFault::Unavailable)
    }

    async fn append_agent_tool_event(
        &self,
        event: AgentToolAuditEvent,
    ) -> Result<AuditReceipt, AuditFault> {
        event.validate()?;
        let event_json = canonical_json(&event).map_err(|_| AuditFault::Rejected)?;
        if event_json.len() > MAX_AGENT_TOOL_AUDIT_EVENT_BYTES {
            return Err(AuditFault::Rejected);
        }
        let (response_sender, response_receiver) = oneshot::channel();
        self.sender
            .send(WorkerMessage::AppendEncoded(
                event.event_id,
                event_json,
                response_sender,
            ))
            .await
            .map_err(|_| AuditFault::Unavailable)?;
        response_receiver
            .await
            .map_err(|_| AuditFault::Unavailable)?
            .map_err(|_| AuditFault::Unavailable)
    }

    async fn append_agent_model_round_event(
        &self,
        event: AgentModelRoundAuditEvent,
    ) -> Result<AuditReceipt, AuditFault> {
        event.validate()?;
        let event_json = canonical_json(&event).map_err(|_| AuditFault::Rejected)?;
        if event_json.len() > MAX_AGENT_MODEL_ROUND_AUDIT_EVENT_BYTES {
            return Err(AuditFault::Rejected);
        }
        let (response_sender, response_receiver) = oneshot::channel();
        self.sender
            .send(WorkerMessage::AppendEncoded(
                event.event_id,
                event_json,
                response_sender,
            ))
            .await
            .map_err(|_| AuditFault::Unavailable)?;
        response_receiver
            .await
            .map_err(|_| AuditFault::Unavailable)?
            .map_err(|_| AuditFault::Unavailable)
    }
}

enum WorkerMessage {
    History(HistoryJob),
    Preference(HistoryJob),
    Append(
        Box<AuditEvent>,
        oneshot::Sender<Result<AuditReceipt, AuditStoreError>>,
    ),
    AppendEncoded(
        String,
        Vec<u8>,
        oneshot::Sender<Result<AuditReceipt, AuditStoreError>>,
    ),
    Verify(oneshot::Sender<Result<AuditChainHead, AuditStoreError>>),
    CreateSession(u64, oneshot::Sender<Result<SessionSummary, HistoryError>>),
    ListSessions(
        u32,
        oneshot::Sender<Result<Vec<SessionSummary>, HistoryError>>,
    ),
    GetMessages(
        SessionId,
        u32,
        oneshot::Sender<Result<Vec<ChatMessage>, HistoryError>>,
    ),
    AppendMessage(ChatMessage, oneshot::Sender<Result<(), HistoryError>>),
    RecordDiagnostics(TurnDiagnostics, oneshot::Sender<Result<(), HistoryError>>), //DeepSeek-V4-flash
    TurnDiagnostics(
        //DeepSeek-V4-flash
        SessionId,                                                   //DeepSeek-V4-flash
        u32,                                                         //DeepSeek-V4-flash
        oneshot::Sender<Result<Vec<TurnDiagnostics>, HistoryError>>, //DeepSeek-V4-flash
    ), //DeepSeek-V4-flash
}

fn run_worker(
    path: std::path::PathBuf,
    history: Option<(std::path::PathBuf, std::path::PathBuf)>,
    mut receiver: mpsc::Receiver<WorkerMessage>,
    startup: oneshot::Sender<Result<(), AuditStoreOpenError>>,
) {
    let connections = open_connection(&path).and_then(|connection| {
        let history = history.map(|(sessions, projects)| {
            open_split_history(&path, &sessions, &projects)
        }).transpose()?;
        Ok((connection, history))
    });
    let (mut connection, mut history) = match connections {
        Ok(connections) => {
            if startup.send(Ok(())).is_err() {
                return;
            }
            connections
        }
        Err(error) => {
            let _ = startup.send(Err(error));
            return;
        }
    };

    while let Some(message) = receiver.blocking_recv() {
        match message {
            WorkerMessage::History(job) => job(history.as_ref().unwrap_or(&connection)),
            WorkerMessage::Preference(job) => job(&connection),
            WorkerMessage::Append(event, response) => {
                let _ = response.send(append_event(&mut connection, &event));
            }
            WorkerMessage::AppendEncoded(event_id, event_json, response) => {
                let _ = response.send(append_event_json(&mut connection, &event_id, event_json));
            }
            WorkerMessage::Verify(response) => {
                let _ = response.send(verify_chain(&connection));
            }
            WorkerMessage::CreateSession(now_unix_ms, response) => {
                let _ = response.send(create_session(history.as_mut().unwrap_or(&mut connection), now_unix_ms));
            }
            WorkerMessage::ListSessions(limit, response) => {
                let _ = response.send(sqlite::list_sessions(history.as_ref().unwrap_or(&connection), limit, None));
            }
            WorkerMessage::GetMessages(session_id, limit, response) => {
                let _ = response.send(get_messages(history.as_ref().unwrap_or(&connection), &session_id, limit));
            }
            WorkerMessage::AppendMessage(message, response) => {
                let _ = response.send(append_message(history.as_mut().unwrap_or(&mut connection), message));
            }
            WorkerMessage::RecordDiagnostics(diagnostics, response) => {
                //DeepSeek-V4-flash
                let _ = response.send(record_turn_diagnostics(history.as_mut().unwrap_or(&mut connection), diagnostics));
            } //DeepSeek-V4-flash
            WorkerMessage::TurnDiagnostics(session_id, limit, response) => {
                //DeepSeek-V4-flash
                let _ = response.send(load_turn_diagnostics(history.as_ref().unwrap_or(&connection), &session_id, limit));
            } //DeepSeek-V4-flash
        }
    }
}

fn open_connection(path: &Path) -> Result<Connection, AuditStoreOpenError> {
    let connection = open_database(path, false)?; // iws-incidence durable allocation 2026-12-01-22-14
    connection.execute_batch( // iws-incidence durable allocation 2026-12-01-22-14
        "CREATE TABLE IF NOT EXISTS ipp_incidence_sequence (
            singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
            last_reserved INTEGER NOT NULL CHECK (last_reserved BETWEEN 1000000000000 AND 9007199254740991)
        )", // iws-incidence durable allocation 2026-12-01-22-14
    ).map_err(|error| AuditStoreOpenError::Migration(error.to_string()))?; // iws-incidence durable allocation 2026-12-01-22-14
    Ok(connection) // iws-incidence durable allocation 2026-12-01-22-14
}

fn open_database(path: &Path, split: bool) -> Result<Connection, AuditStoreOpenError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| AuditStoreOpenError::Directory(error.to_string()))?;
    }
    let connection =
        Connection::open(path).map_err(|error| AuditStoreOpenError::Database(error.to_string()))?;
    connection
        .busy_timeout(Duration::from_secs(5))
        .map_err(|error| AuditStoreOpenError::Database(error.to_string()))?;
    connection
        .pragma_update(None, "journal_mode", if split { "DELETE" } else { "WAL" })
        .map_err(|error| AuditStoreOpenError::Database(error.to_string()))?;
    connection
        .pragma_update(None, "synchronous", "FULL")
        .map_err(|error| AuditStoreOpenError::Database(error.to_string()))?;
    connection
        .pragma_update(None, "foreign_keys", "ON")
        .map_err(|error| AuditStoreOpenError::Database(error.to_string()))?;
    let application_id: i64 = connection
        .pragma_query_value(None, "application_id", |row| row.get(0))
        .map_err(|error| AuditStoreOpenError::Database(error.to_string()))?;
    if application_id != 0 && application_id != APPLICATION_ID {
        return Err(AuditStoreOpenError::ForeignDatabase);
    }
    let schema_version: i64 = connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(|error| AuditStoreOpenError::Database(error.to_string()))?;
    if schema_version > SCHEMA_VERSION {
        return Err(AuditStoreOpenError::NewerSchema(schema_version));
    }
    let migration = format!(
        "BEGIN IMMEDIATE;
             CREATE TABLE IF NOT EXISTS audit_events (
                 sequence INTEGER PRIMARY KEY AUTOINCREMENT,
                 event_id TEXT NOT NULL,
                 event_json BLOB NOT NULL,
                 previous_digest TEXT,
                 event_digest TEXT NOT NULL UNIQUE
             );
             CREATE INDEX IF NOT EXISTS audit_events_invocation
                 ON audit_events(json_extract(CAST(event_json AS TEXT), '$.invocation_id'));
             CREATE TABLE IF NOT EXISTS agent_sessions (
                 session_id TEXT PRIMARY KEY,
                 title TEXT NOT NULL,
                 created_at_unix_ms INTEGER NOT NULL,
                 updated_at_unix_ms INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS agent_messages (
                 sequence INTEGER PRIMARY KEY AUTOINCREMENT,
                 message_id TEXT NOT NULL UNIQUE,
                 session_id TEXT NOT NULL REFERENCES agent_sessions(session_id) ON DELETE CASCADE,
                 role TEXT NOT NULL CHECK (role IN ('user', 'assistant')),
                 content TEXT NOT NULL,
                 created_at_unix_ms INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS agent_messages_session
                 ON agent_messages(session_id, created_at_unix_ms, sequence);
             CREATE TABLE IF NOT EXISTS agent_message_outcomes (
                 message_id TEXT PRIMARY KEY NOT NULL
                     REFERENCES agent_messages(message_id) ON DELETE CASCADE,
                 version INTEGER NOT NULL,
                 status TEXT NOT NULL CHECK (status IN
                     ('completed', 'escalated', 'cancelled', 'budget_exhausted', 'failed')),
                 reason_code TEXT
             );
             CREATE TABLE IF NOT EXISTS agent_turn_diagnostics (
                 message_id TEXT PRIMARY KEY NOT NULL
                     REFERENCES agent_messages(message_id) ON DELETE CASCADE,
                 diagnostics_json BLOB NOT NULL
             );
             {}
             CREATE TABLE IF NOT EXISTS local_preferences (
                 key TEXT PRIMARY KEY,
                 enabled INTEGER NOT NULL CHECK (enabled IN (0, 1))
             );
               PRAGMA application_id = {APPLICATION_ID};
             PRAGMA user_version = {SCHEMA_VERSION};
             COMMIT;",
        if split { "" } else { sqlite::PROJECT_SCHEMA },
    );
    connection
        .execute_batch(&migration)
        .map_err(|error| AuditStoreOpenError::Migration(error.to_string()))?;
    Ok(connection)
}

fn open_split_history(legacy: &Path, sessions: &Path, projects: &Path) -> Result<Connection, AuditStoreOpenError> {
    let connection = open_database(sessions, true)?;
    if let Some(parent) = projects.parent() {
        std::fs::create_dir_all(parent).map_err(|error| AuditStoreOpenError::Directory(error.to_string()))?;
    }
    let migrate = |error: rusqlite::Error| AuditStoreOpenError::Migration(error.to_string());
    let database_path = |path: &Path| path.to_str().map(str::to_owned)
        .ok_or_else(|| AuditStoreOpenError::Migration("history path must be UTF-8".to_owned()));
    connection.execute("ATTACH DATABASE ?1 AS projects", [database_path(projects)?]).map_err(migrate)?;
    connection.execute("ATTACH DATABASE ?1 AS legacy", [database_path(legacy)?]).map_err(migrate)?;
    connection.execute_batch("PRAGMA projects.journal_mode = DELETE; PRAGMA projects.synchronous = FULL;
        BEGIN IMMEDIATE;
        CREATE TABLE IF NOT EXISTS projects.agent_projects (project_id TEXT PRIMARY KEY, name TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS projects.agent_project_sessions (
            session_id TEXT PRIMARY KEY,
            project_id TEXT NOT NULL REFERENCES agent_projects(project_id) ON DELETE CASCADE
        );
        CREATE INDEX IF NOT EXISTS projects.agent_project_members ON agent_project_sessions(project_id);
        CREATE TABLE IF NOT EXISTS projects.history_migrations (migration TEXT PRIMARY KEY);").map_err(migrate)?;
    let imported: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM projects.history_migrations WHERE migration = 'workspace-profile-v1')",
        [], |row| row.get(0),
    ).map_err(migrate)?;
    if !imported {
        connection.execute_batch("INSERT INTO main.agent_sessions SELECT * FROM legacy.agent_sessions;
            INSERT INTO main.agent_messages SELECT * FROM legacy.agent_messages;
            INSERT INTO main.agent_message_outcomes SELECT * FROM legacy.agent_message_outcomes;
            INSERT INTO main.agent_turn_diagnostics SELECT * FROM legacy.agent_turn_diagnostics;
            INSERT INTO projects.agent_projects SELECT * FROM legacy.agent_projects;
            INSERT INTO projects.agent_project_sessions SELECT * FROM legacy.agent_project_sessions;
            INSERT INTO projects.history_migrations VALUES ('workspace-profile-v1');").map_err(migrate)?;
    }
    connection.execute_batch("COMMIT; DETACH DATABASE legacy; BEGIN IMMEDIATE;").map_err(migrate)?;
    let imported: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM projects.history_migrations WHERE migration = 'project-files-v1')",
        [], |row| row.get(0),
    ).map_err(migrate)?;
    if !imported {
        let directory = projects.parent().ok_or_else(|| AuditStoreOpenError::Migration("missing projects directory".to_owned()))?;
        sqlite::ProjectFiles::new(directory.to_path_buf()).import(&connection)
            .map_err(|error| AuditStoreOpenError::Migration(format!("project file import failed: {error}")))?;
        connection.execute("INSERT INTO projects.history_migrations VALUES ('project-files-v1')", []).map_err(migrate)?;
    }
    connection.execute_batch("COMMIT; DETACH DATABASE projects;").map_err(migrate)?;
    Ok(connection)
}

fn append_event(
    connection: &mut Connection,
    event: &AuditEvent,
) -> Result<AuditReceipt, AuditStoreError> {
    let event_json = canonical_json(event).map_err(|_| AuditStoreError::Encoding)?;
    append_event_json(connection, &event.event_id, event_json)
}

fn append_event_json(
    connection: &mut Connection,
    event_id: &str,
    event_json: Vec<u8>,
) -> Result<AuditReceipt, AuditStoreError> {
    let transaction = connection
        .transaction()
        .map_err(|error| AuditStoreError::Database(error.to_string()))?;
    let previous_digest: Option<String> = transaction
        .query_row(
            "SELECT event_digest FROM audit_events ORDER BY sequence DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| AuditStoreError::Database(error.to_string()))?;
    let event_digest = chain_digest(&event_json, previous_digest.as_deref())?;
    transaction
        .execute(
            "INSERT INTO audit_events (event_id, event_json, previous_digest, event_digest)
             VALUES (?1, ?2, ?3, ?4)",
            params![event_id, event_json, previous_digest, event_digest],
        )
        .map_err(|error| AuditStoreError::Database(error.to_string()))?;
    let sequence = u64::try_from(transaction.last_insert_rowid())
        .map_err(|_| AuditStoreError::Database("invalid audit sequence".to_owned()))?;
    transaction
        .commit()
        .map_err(|error| AuditStoreError::Database(error.to_string()))?;
    Ok(AuditReceipt {
        sequence,
        event_digest,
        previous_digest,
    })
}

fn verify_chain(connection: &Connection) -> Result<AuditChainHead, AuditStoreError> {
    let mut statement = connection
        .prepare(
            "SELECT sequence, event_json, previous_digest, event_digest
             FROM audit_events ORDER BY sequence ASC",
        )
        .map_err(|error| AuditStoreError::Database(error.to_string()))?;
    let mut rows = statement
        .query([])
        .map_err(|error| AuditStoreError::Database(error.to_string()))?;
    let mut expected_previous: Option<String> = None;
    let mut last_sequence = 0;
    while let Some(row) = rows
        .next()
        .map_err(|error| AuditStoreError::Database(error.to_string()))?
    {
        let sequence_value: i64 = row
            .get(0)
            .map_err(|error| AuditStoreError::Database(error.to_string()))?;
        let sequence = u64::try_from(sequence_value)
            .map_err(|_| AuditStoreError::Database("negative audit sequence".to_owned()))?;
        let event_json: Vec<u8> = row
            .get(1)
            .map_err(|error| AuditStoreError::Database(error.to_string()))?;
        let recorded_previous: Option<String> = row
            .get(2)
            .map_err(|error| AuditStoreError::Database(error.to_string()))?;
        let recorded_digest: String = row
            .get(3)
            .map_err(|error| AuditStoreError::Database(error.to_string()))?;
        if recorded_previous != expected_previous {
            return Err(AuditStoreError::ChainMismatch(sequence));
        }
        let actual_digest = chain_digest(&event_json, expected_previous.as_deref())?;
        if actual_digest != recorded_digest {
            return Err(AuditStoreError::ChainMismatch(sequence));
        }
        expected_previous = Some(recorded_digest);
        last_sequence = sequence;
    }
    Ok(AuditChainHead {
        sequence: last_sequence,
        digest: expected_previous,
    })
}

fn chain_digest(
    event_json: &[u8],
    previous_digest: Option<&str>,
) -> Result<String, AuditStoreError> {
    let mut hasher = Sha256::new();
    hasher.update(event_json);
    if let Some(previous_digest) = previous_digest {
        hasher.update(decode_digest(previous_digest)?);
    }
    Ok(hex_digest(&hasher.finalize()))
}

fn decode_digest(value: &str) -> Result<[u8; 32], AuditStoreError> {
    if value.len() != 64 {
        return Err(AuditStoreError::ChainEncoding);
    }
    let mut bytes = [0_u8; 32];
    for (index, byte) in bytes.iter_mut().enumerate() {
        let offset = index * 2;
        *byte = u8::from_str_radix(&value[offset..offset + 2], 16)
            .map_err(|_| AuditStoreError::ChainEncoding)?;
    }
    Ok(bytes)
}

fn hex_digest(value: &[u8]) -> String {
    value.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuditChainHead {
    pub sequence: u64,
    pub digest: Option<String>,
}

#[derive(Clone, Debug, thiserror::Error, Eq, PartialEq)]
pub enum AuditStoreError {
    #[error("audit event could not be canonically encoded")]
    Encoding,
    #[error("audit database operation failed: {0}")]
    Database(String),
    #[error("audit hash chain is invalid at sequence {0}")]
    ChainMismatch(u64),
    #[error("audit hash chain contains an invalid digest")]
    ChainEncoding,
    #[error("audit worker has stopped")]
    WorkerStopped,
}

#[derive(Clone, Debug, thiserror::Error, Eq, PartialEq)]
pub enum AuditStoreOpenError {
    #[error("audit queue capacity must be positive")]
    ZeroCapacity,
    #[error("cannot start audit worker: {0}")]
    WorkerStart(String),
    #[error("audit worker stopped during initialization")]
    WorkerStopped,
    #[error("cannot create audit database directory: {0}")]
    Directory(String),
    #[error("cannot open audit database: {0}")]
    Database(String),
    #[error("audit path contains a database owned by another application")]
    ForeignDatabase,
    #[error("audit database schema {0} is newer than this application")]
    NewerSchema(i64),
    #[error("cannot migrate audit database: {0}")]
    Migration(String),
}

#[async_trait]
impl ChatHistoryStore for SqliteAuditStore {
    async fn delete_session(&self, session_id: &SessionId) -> Result<(), HistoryError> {
        let id = session_id.clone();
        self.project_job(move |connection, projects| match projects {
            Some(projects) => projects.delete_session(connection, &id),
            None => sqlite::delete_session(connection, &id),
        })
            .await
    }

    async fn update_session(
        &self,
        session_id: &SessionId,
        update: SessionUpdate,
    ) -> Result<(), HistoryError> {
        let id = session_id.clone();
        self.project_job(move |connection, projects| match projects {
            Some(projects) => projects.update_session(connection, &id, update),
            None => sqlite::update_session(connection, &id, update),
        })
            .await
    }

    async fn list_projects(&self) -> Result<Vec<Project>, HistoryError> {
        self.project_job(|connection, projects| match projects {
            Some(projects) => projects.list(),
            None => sqlite::list_projects(connection),
        }).await
    }

    async fn create_project(&self, name: String) -> Result<Project, HistoryError> {
        self.project_job(move |connection, projects| match projects {
            Some(projects) => projects.create(name),
            None => sqlite::create_project(connection, name),
        })
            .await
    }

    async fn rename_project(
        &self,
        project_id: &SessionId,
        name: String,
    ) -> Result<(), HistoryError> {
        let id = project_id.clone();
        self.project_job(move |connection, projects| match projects {
            Some(projects) => projects.rename(&id, name),
            None => sqlite::rename_project(connection, &id, name),
        })
            .await
    }

    async fn delete_project(&self, project_id: &SessionId) -> Result<(), HistoryError> {
        let id = project_id.clone();
        self.project_job(move |connection, projects| match projects {
            Some(projects) => projects.delete(&id),
            None => sqlite::delete_project(connection, &id),
        })
            .await
    }

    async fn project_sessions(
        &self,
        project_id: &SessionId,
        limit: u32,
    ) -> Result<Vec<SessionSummary>, HistoryError> {
        let id = project_id.clone();
        self.project_job(move |connection, projects| match projects {
            Some(projects) => projects.sessions(connection, &id, limit),
            None => sqlite::list_sessions(connection, limit, Some(&id)),
        })
            .await
    }

    async fn create_session(&self, now_unix_ms: u64) -> Result<SessionSummary, HistoryError> {
        let (response_sender, response_receiver) = oneshot::channel();
        self.sender
            .send(WorkerMessage::CreateSession(now_unix_ms, response_sender))
            .await
            .map_err(|_| HistoryError::Unavailable)?;
        response_receiver
            .await
            .map_err(|_| HistoryError::Unavailable)?
    }

    async fn list_sessions(&self, limit: u32) -> Result<Vec<SessionSummary>, HistoryError> {
        let (response_sender, response_receiver) = oneshot::channel();
        self.sender
            .send(WorkerMessage::ListSessions(limit, response_sender))
            .await
            .map_err(|_| HistoryError::Unavailable)?;
        response_receiver
            .await
            .map_err(|_| HistoryError::Unavailable)?
    }

    async fn get_messages(
        &self,
        session_id: &SessionId,
        limit: u32,
    ) -> Result<Vec<ChatMessage>, HistoryError> {
        let (response_sender, response_receiver) = oneshot::channel();
        self.sender
            .send(WorkerMessage::GetMessages(
                session_id.clone(),
                limit,
                response_sender,
            ))
            .await
            .map_err(|_| HistoryError::Unavailable)?;
        response_receiver
            .await
            .map_err(|_| HistoryError::Unavailable)?
    }

    async fn append_message(&self, message: ChatMessage) -> Result<(), HistoryError> {
        let (response_sender, response_receiver) = oneshot::channel();
        self.sender
            .send(WorkerMessage::AppendMessage(message, response_sender))
            .await
            .map_err(|_| HistoryError::Unavailable)?;
        response_receiver
            .await
            .map_err(|_| HistoryError::Unavailable)?
    }

    async fn record_turn_diagnostics(
        //DeepSeek-V4-flash
        &self,                        //DeepSeek-V4-flash
        diagnostics: TurnDiagnostics, //DeepSeek-V4-flash
    ) -> Result<(), HistoryError> {
        //DeepSeek-V4-flash
        let (response_sender, response_receiver) = oneshot::channel(); //DeepSeek-V4-flash
        self.sender //DeepSeek-V4-flash
            .send(WorkerMessage::RecordDiagnostics(
                //DeepSeek-V4-flash
                diagnostics,     //DeepSeek-V4-flash
                response_sender, //DeepSeek-V4-flash
            )) //DeepSeek-V4-flash
            .await //DeepSeek-V4-flash
            .map_err(|_| HistoryError::Unavailable)?; //DeepSeek-V4-flash
        response_receiver //DeepSeek-V4-flash
            .await //DeepSeek-V4-flash
            .map_err(|_| HistoryError::Unavailable)? //DeepSeek-V4-flash
    } //DeepSeek-V4-flash

    async fn turn_diagnostics(
        //DeepSeek-V4-flash
        &self,                  //DeepSeek-V4-flash
        session_id: &SessionId, //DeepSeek-V4-flash
        limit: u32,             //DeepSeek-V4-flash
    ) -> Result<Vec<TurnDiagnostics>, HistoryError> {
        //DeepSeek-V4-flash
        let (response_sender, response_receiver) = oneshot::channel(); //DeepSeek-V4-flash
        self.sender //DeepSeek-V4-flash
            .send(WorkerMessage::TurnDiagnostics(
                //DeepSeek-V4-flash
                session_id.clone(), //DeepSeek-V4-flash
                limit,              //DeepSeek-V4-flash
                response_sender,    //DeepSeek-V4-flash
            )) //DeepSeek-V4-flash
            .await //DeepSeek-V4-flash
            .map_err(|_| HistoryError::Unavailable)?; //DeepSeek-V4-flash
        response_receiver //DeepSeek-V4-flash
            .await //DeepSeek-V4-flash
            .map_err(|_| HistoryError::Unavailable)? //DeepSeek-V4-flash
    } //DeepSeek-V4-flash
}

fn record_turn_diagnostics(
    //DeepSeek-V4-flash
    connection: &mut Connection,  //DeepSeek-V4-flash
    diagnostics: TurnDiagnostics, //DeepSeek-V4-flash
) -> Result<(), HistoryError> {
    if diagnostics.message_id.trim().is_empty()
        || diagnostics.message_id.len() > MAX_MESSAGE_ID_BYTES
    {
        return Err(HistoryError::Rejected);
    }
    let mut writer = CappedJsonWriter::new(MAX_TURN_DIAGNOSTIC_BYTES);
    serde_json::to_writer(&mut writer, &diagnostics.diagnostics)
        .map_err(|_| HistoryError::Rejected)?;
    connection //DeepSeek-V4-flash
        .execute(
            //DeepSeek-V4-flash
            // SQL text is left unmarked so the statement stays valid. //DeepSeek-V4-flash
            "INSERT INTO agent_turn_diagnostics (message_id, diagnostics_json)
             VALUES (?1, ?2)
             ON CONFLICT(message_id) DO UPDATE SET diagnostics_json = excluded.diagnostics_json", //DeepSeek-V4-flash
            params![diagnostics.message_id, writer.bytes], //DeepSeek-V4-flash
        ) //DeepSeek-V4-flash
        .map_err(|_| HistoryError::Unavailable)?; //DeepSeek-V4-flash
    Ok(()) //DeepSeek-V4-flash
} //DeepSeek-V4-flash

fn load_turn_diagnostics(
    //DeepSeek-V4-flash
    connection: &Connection, //DeepSeek-V4-flash
    session_id: &SessionId,  //DeepSeek-V4-flash
    limit: u32,              //DeepSeek-V4-flash
) -> Result<Vec<TurnDiagnostics>, HistoryError> {
    //DeepSeek-V4-flash
    if !(1..=MAX_TURN_DIAGNOSTICS_LIMIT).contains(&limit) {
        return Err(HistoryError::Rejected);
    }
    let mut statement = connection //DeepSeek-V4-flash
        .prepare(
            //DeepSeek-V4-flash
            // SQL text is left unmarked so the statement stays valid. //DeepSeek-V4-flash
            "SELECT message_id, diagnostics_json
             FROM (
                 SELECT d.message_id,
                        CASE WHEN length(d.diagnostics_json) <= ?3
                             THEN d.diagnostics_json ELSE NULL END AS diagnostics_json,
                        m.created_at_unix_ms, m.sequence
                 FROM agent_turn_diagnostics AS d
                 JOIN agent_messages AS m ON m.message_id = d.message_id
                 WHERE m.session_id = ?1
                 ORDER BY m.created_at_unix_ms DESC, m.sequence DESC
                 LIMIT ?2
             )
             ORDER BY created_at_unix_ms, sequence", //DeepSeek-V4-flash
        ) //DeepSeek-V4-flash
        .map_err(|_| HistoryError::Unavailable)?; //DeepSeek-V4-flash
    let rows = statement //DeepSeek-V4-flash
        .query_map(
            params![session_id.as_str(), limit, MAX_TURN_DIAGNOSTIC_BYTES as i64],
            |row| {
                //DeepSeek-V4-flash
                let message_id: String = row.get(0)?; //DeepSeek-V4-flash
                let bytes: Option<Vec<u8>> = row.get(1)?; //DeepSeek-V4-flash
                Ok((message_id, bytes)) //DeepSeek-V4-flash
            }, //DeepSeek-V4-flash
        ) //DeepSeek-V4-flash
        .map_err(|_| HistoryError::Unavailable)?; //DeepSeek-V4-flash
    let mut diagnostics = Vec::new(); //DeepSeek-V4-flash
    for row in rows {
        //DeepSeek-V4-flash
        let (message_id, bytes) = row.map_err(|_| HistoryError::Unavailable)?; //DeepSeek-V4-flash
        let bytes = bytes.ok_or(HistoryError::Unavailable)?;
        let value = serde_json::from_slice(&bytes).map_err(|_| HistoryError::Unavailable)?; //DeepSeek-V4-flash
        diagnostics.push(TurnDiagnostics {
            //DeepSeek-V4-flash
            message_id,         //DeepSeek-V4-flash
            diagnostics: value, //DeepSeek-V4-flash
        }); //DeepSeek-V4-flash
    } //DeepSeek-V4-flash
    Ok(diagnostics) //DeepSeek-V4-flash
} //DeepSeek-V4-flash

fn create_session(
    connection: &mut Connection,
    now_unix_ms: u64,
) -> Result<SessionSummary, HistoryError> {
    let now_unix_ms_sql = i64::try_from(now_unix_ms).map_err(|_| HistoryError::Rejected)?;
    let session_id = SessionId::parse(uuid::Uuid::new_v4().to_string())?;
    let transaction = connection
        .transaction()
        .map_err(|_| HistoryError::Unavailable)?;
    transaction
        .execute(
            "INSERT INTO agent_sessions (session_id, title, created_at_unix_ms, updated_at_unix_ms)
             VALUES (?1, ?2, ?3, ?3)",
            params![session_id.as_str(), "New session", now_unix_ms_sql],
        )
        .map_err(|_| HistoryError::Unavailable)?;
    transaction
        .commit()
        .map_err(|_| HistoryError::Unavailable)?;
    Ok(SessionSummary {
        session_id,
        title: "New session".to_owned(),
        created_at_unix_ms: now_unix_ms,
        updated_at_unix_ms: now_unix_ms,
    })
}

fn get_messages(
    connection: &Connection,
    session_id: &SessionId,
    limit: u32,
) -> Result<Vec<ChatMessage>, HistoryError> {
    if !(1..=500).contains(&limit) {
        return Err(HistoryError::Rejected);
    }
    let exists: bool = connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM agent_sessions WHERE session_id = ?1)",
            [session_id.as_str()],
            |row| row.get(0),
        )
        .map_err(|_| HistoryError::Unavailable)?;
    if !exists {
        return Err(HistoryError::SessionNotFound);
    }
    let mut statement = connection
        .prepare(
            "SELECT message_id, session_id, role, content, created_at_unix_ms,
                    outcome_version, outcome_status, outcome_reason_code
             FROM (
                 SELECT m.sequence, m.message_id, m.session_id, m.role, m.content,
                        m.created_at_unix_ms, o.version AS outcome_version,
                        o.status AS outcome_status, o.reason_code AS outcome_reason_code
                 FROM agent_messages AS m
                 LEFT JOIN agent_message_outcomes AS o ON o.message_id = m.message_id
                 WHERE m.session_id = ?1
                 ORDER BY m.created_at_unix_ms DESC, m.sequence DESC LIMIT ?2
             )
             ORDER BY created_at_unix_ms ASC, sequence ASC",
        )
        .map_err(|_| HistoryError::Unavailable)?;
    let rows = statement
        .query_map(params![session_id.as_str(), limit], |row| {
            let created_at_unix_ms = row.get::<_, i64>(4)?;
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                u64::try_from(created_at_unix_ms).map_err(|error| {
                    rusqlite::Error::FromSqlConversionFailure(
                        4,
                        rusqlite::types::Type::Integer,
                        Box::new(error),
                    )
                })?,
                row.get::<_, Option<i64>>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, Option<String>>(7)?,
            ))
        })
        .map_err(|_| HistoryError::Unavailable)?;
    rows.map(|row| {
        let (
            message_id,
            session_id_value,
            role,
            content,
            created_at_unix_ms,
            outcome_version,
            outcome_status,
            outcome_reason_code,
        ) = row.map_err(|_| HistoryError::Unavailable)?;
        let role = match role.as_str() {
            "user" => MessageRole::User,
            "assistant" => MessageRole::Assistant,
            _ => return Err(HistoryError::Unavailable),
        };
        let outcome = match (outcome_version, outcome_status, outcome_reason_code) {
            (None, None, None) => None,
            (Some(version), Some(status), reason_code) => {
                let version = u16::try_from(version).map_err(|_| HistoryError::Unavailable)?;
                let status =
                    TurnOutcomeStatus::from_str(&status).ok_or(HistoryError::Unavailable)?;
                let outcome = TurnOutcome {
                    version,
                    status,
                    reason_code,
                };
                if !outcome.is_valid() || role != MessageRole::Assistant {
                    return Err(HistoryError::Unavailable);
                }
                Some(outcome)
            }
            _ => return Err(HistoryError::Unavailable),
        };
        Ok(ChatMessage {
            message_id,
            session_id: SessionId::parse(session_id_value)?,
            role,
            content,
            created_at_unix_ms,
            outcome,
        })
    })
    .collect()
}

fn append_message(connection: &mut Connection, message: ChatMessage) -> Result<(), HistoryError> {
    if message.message_id.trim().is_empty()
        || message.message_id.len() > MAX_MESSAGE_ID_BYTES
        || message.content.len() > MAX_MESSAGE_CONTENT_BYTES
    {
        return Err(HistoryError::Rejected);
    }
    if message
        .outcome
        .as_ref()
        .is_some_and(|outcome| message.role != MessageRole::Assistant || !outcome.is_valid())
    {
        return Err(HistoryError::Rejected);
    }
    let role = match message.role {
        MessageRole::User => "user",
        MessageRole::Assistant => "assistant",
    };
    let created_at_unix_ms_sql =
        i64::try_from(message.created_at_unix_ms).map_err(|_| HistoryError::Rejected)?;
    let outcome = message.outcome.clone();
    let transaction = connection
        .transaction()
        .map_err(|_| HistoryError::Unavailable)?;
    let updated = transaction
        .execute(
            "UPDATE agent_sessions SET
                 title = CASE
                     WHEN ?3 = 'user' AND title = 'New session' THEN substr(?4, 1, 64)
                     ELSE title
                 END,
                 updated_at_unix_ms = MAX(updated_at_unix_ms, ?2)
             WHERE session_id = ?1",
            params![
                message.session_id.as_str(),
                created_at_unix_ms_sql,
                role,
                message.content
            ],
        )
        .map_err(|_| HistoryError::Unavailable)?;
    if updated == 0 {
        return Err(HistoryError::SessionNotFound);
    }
    transaction
        .execute(
            "INSERT INTO agent_messages
             (message_id, session_id, role, content, created_at_unix_ms)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                message.message_id,
                message.session_id.as_str(),
                role,
                message.content,
                created_at_unix_ms_sql
            ],
        )
        .map_err(|_| HistoryError::Rejected)?;
    if let Some(outcome) = outcome {
        transaction
            .execute(
                "INSERT INTO agent_message_outcomes (message_id, version, status, reason_code)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    message.message_id,
                    i64::from(outcome.version),
                    outcome.status.as_str(),
                    outcome.reason_code
                ],
            )
            .map_err(|_| HistoryError::Rejected)?;
    }
    transaction.commit().map_err(|_| HistoryError::Unavailable)
}

#[cfg(test)]
mod tests {
    use iws_agent_history::{
        ChatHistoryStore, ChatMessage, DEFAULT_TURN_DIAGNOSTICS_LIMIT, HistoryError,
        MAX_MESSAGE_ID_BYTES, MAX_TURN_DIAGNOSTIC_BYTES, MAX_TURN_DIAGNOSTICS_LIMIT, MessageRole,
        SessionId, TurnDiagnostics, TurnOutcome, TurnOutcomeStatus,
    };
    use iws_ipp_runtime::ports::{
        AgentModelRoundAuditEvent, AgentModelRoundOutcome, AgentModelTokenUsage,
        AgentModelUsageProvenance, AgentToolAuditEvent, AgentToolAuditStatus, AuditEvent,
        AuditFault, AuditStage, AuditStore,
    };
    use iws_ipp_runtime::authorization::{ // iws-system persist scoped grant decision evidence 2026-12-02-12-27
        GrantDecision, GrantDecisionEvidence, GrantOperation, // iws-system persist scoped grant decision evidence 2026-12-02-12-27
    }; // iws-system persist scoped grant decision evidence 2026-12-02-12-27

    use super::{AuditStoreError, SqliteAuditStore};

    #[tokio::test] // iws-incidence restart regression 2026-12-01-22-17
    async fn incidence_reservations_survive_reopen_and_enter_the_audit_chain() { // iws-incidence restart regression 2026-12-01-22-17
        let directory = tempfile::tempdir().unwrap(); // iws-incidence restart regression 2026-12-01-22-17
        let path = directory.path().join("profile.sqlite3"); // iws-incidence restart regression 2026-12-01-22-17
        let first = SqliteAuditStore::open(&path).await.unwrap(); // iws-incidence restart regression 2026-12-01-22-17
        let first_number = first.reserve_incidence().await.unwrap().id().number(); // iws-incidence restart regression 2026-12-01-22-17
        let mut first_event = event("first"); // iws-incidence restart regression 2026-12-01-22-17
        first_event.incidence_number = Some(first_number); // iws-incidence restart regression 2026-12-01-22-17
        first.append(first_event).await.unwrap(); // iws-incidence restart regression 2026-12-01-22-17
        drop(first); // iws-incidence restart regression 2026-12-01-22-17
        let second = SqliteAuditStore::open(&path).await.unwrap(); // iws-incidence restart regression 2026-12-01-22-17
        assert_eq!(second.reserve_incidence().await.unwrap().id().number(), first_number + 1); // iws-incidence restart regression 2026-12-01-22-17
        assert_eq!(second.verify_chain().await.unwrap().sequence, 1); // iws-incidence restart regression 2026-12-01-22-17
        let serialized: Vec<u8> = rusqlite::Connection::open(path).unwrap().query_row("SELECT event_json FROM audit_events", [], |row| row.get(0)).unwrap(); // iws-incidence restart regression 2026-12-01-22-17
        assert_eq!(serde_json::from_slice::<serde_json::Value>(&serialized).unwrap()["IPP_incidence"], first_number); // iws-incidence restart regression 2026-12-01-22-17
    } // iws-incidence restart regression 2026-12-01-22-17

    #[tokio::test] // iws-system persist scoped grant decision evidence 2026-12-02-12-27
    async fn scoped_policy_evidence_is_persisted_in_the_audit_chain() { // iws-system persist scoped grant decision evidence 2026-12-02-12-27
        let directory = tempfile::tempdir().unwrap(); // iws-system persist scoped grant decision evidence 2026-12-02-12-27
        let path = directory.path().join("profile.sqlite3"); // iws-system persist scoped grant decision evidence 2026-12-02-12-27
        let store = SqliteAuditStore::open(&path).await.unwrap(); // iws-system persist scoped grant decision evidence 2026-12-02-12-27
        let mut policy_event = event("policy-denied"); // iws-system persist scoped grant decision evidence 2026-12-02-12-27
        policy_event.stage = AuditStage::PolicyDenied; // iws-system persist scoped grant decision evidence 2026-12-02-12-27
        policy_event.policy_evidence = Some(GrantDecisionEvidence { // iws-system persist scoped grant decision evidence 2026-12-02-12-27
            policy_version: 1, // iws-system persist scoped grant decision evidence 2026-12-02-12-27
            branch: vec!["root".to_owned(), "worker".to_owned()], // iws-system persist scoped grant decision evidence 2026-12-02-12-27
            operation: GrantOperation::Dispatch, // iws-system persist scoped grant decision evidence 2026-12-02-12-27
            resource: vec!["corpus".to_owned(), "restricted".to_owned()], // iws-system persist scoped grant decision evidence 2026-12-02-12-27
            decision: GrantDecision::Denied, // iws-system persist scoped grant decision evidence 2026-12-02-12-27
            reason_code: Some("insufficient_authority".to_owned()), // iws-system persist scoped grant decision evidence 2026-12-02-12-27
        }); // iws-system persist scoped grant decision evidence 2026-12-02-12-27
        store.append(policy_event).await.unwrap(); // iws-system persist scoped grant decision evidence 2026-12-02-12-27
        assert_eq!(store.verify_chain().await.unwrap().sequence, 1); // iws-system persist scoped grant decision evidence 2026-12-02-12-27
        let serialized: Vec<u8> = rusqlite::Connection::open(path) // iws-system persist scoped grant decision evidence 2026-12-02-12-27
            .unwrap() // iws-system persist scoped grant decision evidence 2026-12-02-12-27
            .query_row("SELECT event_json FROM audit_events", [], |row| row.get(0)) // iws-system persist scoped grant decision evidence 2026-12-02-12-27
            .unwrap(); // iws-system persist scoped grant decision evidence 2026-12-02-12-27
        let stored: serde_json::Value = serde_json::from_slice(&serialized).unwrap(); // iws-system persist scoped grant decision evidence 2026-12-02-12-27
        assert_eq!(stored["policy_evidence"]["policy_version"], 1); // iws-system persist scoped grant decision evidence 2026-12-02-12-27
        assert_eq!(stored["policy_evidence"]["decision"], "denied"); // iws-system persist scoped grant decision evidence 2026-12-02-12-27
        assert_eq!( // iws-system persist scoped grant decision evidence 2026-12-02-12-27
            stored["policy_evidence"]["reason_code"], // iws-system persist scoped grant decision evidence 2026-12-02-12-27
            "insufficient_authority" // iws-system persist scoped grant decision evidence 2026-12-02-12-27
        ); // iws-system persist scoped grant decision evidence 2026-12-02-12-27
    } // iws-system persist scoped grant decision evidence 2026-12-02-12-27

    fn event(invocation_id: &str) -> AuditEvent {
        AuditEvent {
            incidence_number: None, // iws-incidence legacy audit fixture 2026-12-01-22-16
            event_id: format!("{invocation_id}:prepared"),
            node_id: "node".to_owned(),
            channel_id: "channel".to_owned(),
            invocation_id: invocation_id.to_owned(),
            correlation_id: None,
            origin: "local".to_owned(),
            source_node_id: None,
            source_channel_id: None,
            edge_id: None,
            stage: AuditStage::PreparedForDispatch,
            input_digest: Some("input-digest".to_owned()),
            output_digest: Some("output-digest".to_owned()),
            detail_code: None,
            policy_evidence: None, // iws-system initialize optional policy evidence in audit fixtures 2026-12-02-12-27
            timestamp_unix_ms: 1,
        }
    }

    fn tool_event(status: AgentToolAuditStatus) -> AgentToolAuditEvent {
        AgentToolAuditEvent {
            event_id: "agent-tool-event-1".to_owned(),
            node_id: "node".to_owned(),
            channel_id: "assistant".to_owned(),
            invocation_id: "invocation-1".to_owned(),
            session_id: Some("session-1".to_owned()),
            tool_call_id: "call-1".to_owned(),
            tool_id: "write_file".to_owned(),
            status,
            detail_code: None,
            timestamp_unix_ms: 1,
        }
    }

    fn model_round_event() -> AgentModelRoundAuditEvent {
        let usage = AgentModelTokenUsage {
            input_tokens: 10,
            output_tokens: 4,
        };
        AgentModelRoundAuditEvent {
            event_id: "agent-model-round-1".to_owned(),
            node_id: "node".to_owned(),
            channel_id: "assistant".to_owned(),
            invocation_id: "invocation-1".to_owned(),
            session_id: Some("session-1".to_owned()),
            model_request_id: "invocation-1:0".to_owned(),
            model_round: 1,
            backend_id: "Deepseek".to_owned(),
            provider_id: Some("deepseek".to_owned()),
            model_id: "deepseek-flash".to_owned(),
            model_revision: None,
            api_contract_id: Some("openai-compatible.chat-completions".to_owned()),
            api_version: None,
            usage_provenance: AgentModelUsageProvenance::ProviderReported,
            reported_usage: Some(usage),
            charged_usage: Some(usage),
            cumulative_usage: Some(usage),
            outcome: AgentModelRoundOutcome::ResponseReceived,
            detail_code: None,
            timestamp_unix_ms: 1,
        }
    }

    #[tokio::test]
    async fn agent_tool_and_model_round_events_share_the_persistent_hash_chain_without_payloads() {
        let directory = tempfile::tempdir().expect("temporary directory is available");
        let database_path = directory.path().join("audit.sqlite3");
        let store = SqliteAuditStore::open(&database_path)
            .await
            .expect("audit database opens");
        let invocation = store
            .append(event("invocation-1"))
            .await
            .expect("IPP event persists");
        let tool = store
            .append_agent_tool_event(tool_event(AgentToolAuditStatus::AuthorizationAllowed))
            .await
            .expect("Agent tool event persists");
        assert_eq!(tool.sequence, invocation.sequence + 1);
        assert_eq!(
            tool.previous_digest.as_deref(),
            Some(invocation.event_digest.as_str())
        );
        let model_round = store
            .append_agent_model_round_event(model_round_event())
            .await
            .expect("Agent model-round event persists");
        assert_eq!(model_round.sequence, tool.sequence + 1);
        assert_eq!(
            model_round.previous_digest.as_deref(),
            Some(tool.event_digest.as_str())
        );
        assert_eq!(
            store
                .verify_chain()
                .await
                .expect("combined audit chain verifies")
                .sequence,
            3
        );

        let connection =
            rusqlite::Connection::open(&database_path).expect("audit database can be read");
        let event_json: Vec<u8> = connection
            .query_row(
                "SELECT event_json FROM audit_events WHERE sequence = ?1",
                [i64::try_from(tool.sequence).unwrap()],
                |row| row.get(0),
            )
            .expect("tool event is stored");
        let event: serde_json::Value =
            serde_json::from_slice(&event_json).expect("tool event JSON decodes");
        assert_eq!(event["status"], "authorization_allowed");
        assert_eq!(event["invocation_id"], "invocation-1");
        assert_eq!(event["session_id"], "session-1");
        assert_eq!(event["tool_call_id"], "call-1");
        assert_eq!(event["tool_id"], "write_file");
        assert!(event.get("prompt").is_none());
        assert!(event.get("arguments").is_none());
        assert!(event.get("result").is_none());

        let event_json: Vec<u8> = connection
            .query_row(
                "SELECT event_json FROM audit_events WHERE sequence = ?1",
                [i64::try_from(model_round.sequence).unwrap()],
                |row| row.get(0),
            )
            .expect("model-round event is stored");
        let event: serde_json::Value =
            serde_json::from_slice(&event_json).expect("model-round event JSON decodes");
        assert_eq!(event["model_request_id"], "invocation-1:0");
        assert_eq!(event["model_round"], 1);
        assert_eq!(event["provider_id"], "deepseek");
        assert_eq!(event["model_id"], "deepseek-flash");
        assert_eq!(event["usage_provenance"], "provider_reported");
        assert_eq!(event["reported_usage"]["input_tokens"], 10);
        assert_eq!(event["cumulative_usage"]["output_tokens"], 4);
        assert!(event["model_revision"].is_null());
        assert!(event["api_version"].is_null());
        assert!(event.get("prompt").is_none());
        assert!(event.get("content").is_none());
        assert!(event.get("continuation").is_none());
        assert!(event.get("credential").is_none());
    }

    #[tokio::test]
    async fn oversized_agent_tool_audit_metadata_is_rejected_without_append() {
        let directory = tempfile::tempdir().expect("temporary directory is available");
        let store = SqliteAuditStore::open(directory.path().join("audit.sqlite3"))
            .await
            .expect("audit database opens");
        let mut event = tool_event(AgentToolAuditStatus::OutcomeKnown);
        event.detail_code = Some("X".repeat(65));

        assert_eq!(
            store.append_agent_tool_event(event).await,
            Err(AuditFault::Rejected)
        );
        assert_eq!(
            store
                .verify_chain()
                .await
                .expect("empty chain verifies")
                .sequence,
            0
        );
    }

    #[tokio::test]
    async fn invalid_agent_model_round_metadata_is_rejected_without_append() {
        let directory = tempfile::tempdir().expect("temporary directory is available");
        let store = SqliteAuditStore::open(directory.path().join("audit.sqlite3"))
            .await
            .expect("audit database opens");
        let mut event = model_round_event();
        event.model_id = "X".repeat(1_025);

        assert_eq!(
            store.append_agent_model_round_event(event).await,
            Err(AuditFault::Rejected)
        );
        assert_eq!(
            store
                .verify_chain()
                .await
                .expect("empty chain verifies")
                .sequence,
            0
        );
    }

    #[tokio::test]
    async fn appends_and_verifies_a_persistent_hash_chain() {
        let directory = tempfile::tempdir().expect("temporary directory is available");
        let database_path = directory.path().join("audit.sqlite3");
        let store = SqliteAuditStore::open(&database_path)
            .await
            .expect("audit database opens");
        let first = store
            .append(event("one"))
            .await
            .expect("first event persists");
        let second = store
            .append(event("two"))
            .await
            .expect("second event persists");
        assert_eq!(first.sequence, 1);
        assert_eq!(second.sequence, 2);
        assert_eq!(
            second.previous_digest.as_deref(),
            Some(first.event_digest.as_str())
        );
        let head = store.verify_chain().await.expect("chain verifies");
        assert_eq!(head.sequence, 2);
        assert_eq!(head.digest.as_deref(), Some(second.event_digest.as_str()));

        drop(store);
        let reopened = SqliteAuditStore::open(&database_path)
            .await
            .expect("audit database reopens");
        assert_eq!(
            reopened
                .verify_chain()
                .await
                .expect("chain survives reopen"),
            head
        );
        drop(reopened);
    }

    #[tokio::test]
    async fn detects_modified_persisted_audit_bytes() {
        let directory = tempfile::tempdir().expect("temporary directory is available");
        let database_path = directory.path().join("audit.sqlite3");
        let store = SqliteAuditStore::open(&database_path)
            .await
            .expect("audit database opens");
        store.append(event("one")).await.expect("event persists");
        drop(store);

        let connection = rusqlite::Connection::open(&database_path)
            .expect("database opens for corruption fixture");
        connection
            .execute(
                "UPDATE audit_events SET event_json = ?1 WHERE sequence = 1",
                [b"{}".as_slice()],
            )
            .expect("test fixture mutates stored data");
        drop(connection);

        let reopened = SqliteAuditStore::open(&database_path)
            .await
            .expect("audit database opens");
        assert!(matches!(
            reopened.verify_chain().await,
            Err(AuditStoreError::ChainMismatch(1))
        ));
    }

    #[tokio::test]
    async fn chat_history_is_ordered_bounded_and_survives_restart() {
        let directory = tempfile::tempdir().expect("temporary directory is available");
        let database_path = directory.path().join("profile.sqlite3");
        let store = SqliteAuditStore::open(&database_path)
            .await
            .expect("profile database opens");
        let session = store.create_session(100).await.expect("session is created");
        for (message_id, role, content, timestamp) in [
            ("user-1", MessageRole::User, "hello", 101),
            ("assistant-1", MessageRole::Assistant, "world", 102),
        ] {
            store
                .append_message(ChatMessage {
                    message_id: message_id.to_owned(),
                    session_id: session.session_id.clone(),
                    role,
                    content: content.to_owned(),
                    created_at_unix_ms: timestamp,
                    outcome: None,
                })
                .await
                .expect("message is persisted");
        }
        assert!(matches!(
            store
                .get_messages(&session.session_id, 0)
                .await
                .expect_err("zero-sized history pages are rejected"),
            HistoryError::Rejected
        ));
        drop(store);

        let reopened = SqliteAuditStore::open(&database_path)
            .await
            .expect("profile database reopens");
        let messages = reopened
            .get_messages(&session.session_id, 10)
            .await
            .expect("session messages are returned");
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].role, MessageRole::User);
        assert_eq!(messages[1].content, "world");
        assert_eq!(
            reopened.list_sessions(10).await.expect("sessions list")[0].session_id,
            session.session_id
        );
        assert!(matches!(
            reopened
                .get_messages(&SessionId::parse("missing").expect("test id is valid"), 10)
                .await,
            Err(HistoryError::SessionNotFound)
        ));
    }

    #[tokio::test]
    async fn turn_outcomes_round_trip_and_old_history_migrates_without_status() {
        let directory = tempfile::tempdir().expect("temporary directory is available");
        let database_path = directory.path().join("profile.sqlite3");
        {
            let connection =
                rusqlite::Connection::open(&database_path).expect("legacy profile database opens");
            connection
                .execute_batch(
                    "PRAGMA user_version = 2;
                     CREATE TABLE agent_sessions (
                         session_id TEXT PRIMARY KEY,
                         title TEXT NOT NULL,
                         created_at_unix_ms INTEGER NOT NULL,
                         updated_at_unix_ms INTEGER NOT NULL
                     );
                     CREATE TABLE agent_messages (
                         sequence INTEGER PRIMARY KEY AUTOINCREMENT,
                         message_id TEXT NOT NULL UNIQUE,
                         session_id TEXT NOT NULL REFERENCES agent_sessions(session_id) ON DELETE CASCADE,
                         role TEXT NOT NULL CHECK (role IN ('user', 'assistant')),
                         content TEXT NOT NULL,
                         created_at_unix_ms INTEGER NOT NULL
                     );
                     INSERT INTO agent_sessions VALUES ('legacy-session', 'Legacy', 1, 1);
                     INSERT INTO agent_messages
                         (message_id, session_id, role, content, created_at_unix_ms)
                         VALUES ('legacy-message', 'legacy-session', 'assistant', 'old', 2);",
                )
                .expect("legacy schema is created");
        }

        let history = SqliteAuditStore::open(&database_path)
            .await
            .expect("legacy profile migrates");
        let legacy_session = SessionId::parse("legacy-session").expect("test session is valid");
        let legacy_messages = history
            .get_messages(&legacy_session, 10)
            .await
            .expect("legacy message remains readable");
        assert_eq!(legacy_messages.len(), 1);
        assert_eq!(legacy_messages[0].outcome, None);

        let session = history
            .create_session(10)
            .await
            .expect("session is created");
        let outcome = TurnOutcome::new(
            TurnOutcomeStatus::BudgetExhausted,
            Some("AGENT_TOKEN_BUDGET".to_owned()),
        );
        history
            .append_message(ChatMessage {
                message_id: "budget-message".to_owned(),
                session_id: session.session_id.clone(),
                role: MessageRole::Assistant,
                content: "budget exhausted".to_owned(),
                created_at_unix_ms: 11,
                outcome: Some(outcome.clone()),
            })
            .await
            .expect("terminal outcome is persisted");
        drop(history);

        let reopened = SqliteAuditStore::open(&database_path)
            .await
            .expect("migrated profile reopens");
        let messages = reopened
            .get_messages(&session.session_id, 10)
            .await
            .expect("outcome-bearing message is restored");
        assert_eq!(messages[0].outcome, Some(outcome));
        let schema_version: i64 = rusqlite::Connection::open(&database_path)
            .expect("profile is readable")
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .expect("schema version is readable");
        assert_eq!(schema_version, 4);
    }

    #[tokio::test] //DeepSeek-V4-flash
    async fn turn_diagnostics_round_trip_and_follow_their_message() {
        //DeepSeek-V4-flash
        let directory = tempfile::tempdir().expect("temporary directory is available"); //DeepSeek-V4-flash
        let history = SqliteAuditStore::open(directory.path().join("profile.sqlite3")) //DeepSeek-V4-flash
            .await //DeepSeek-V4-flash
            .expect("profile database opens"); //DeepSeek-V4-flash
        let session = history.create_session(1).await.expect("session is created"); //DeepSeek-V4-flash

        // Diagnostics reference an existing message, so create one first. //DeepSeek-V4-flash
        let message = ChatMessage {
            //DeepSeek-V4-flash
            message_id: "msg-1".to_owned(),         //DeepSeek-V4-flash
            session_id: session.session_id.clone(), //DeepSeek-V4-flash
            role: MessageRole::Assistant,           //DeepSeek-V4-flash
            content: "done".to_owned(),             //DeepSeek-V4-flash
            created_at_unix_ms: 2,                  //DeepSeek-V4-flash
            outcome: None,                          //DeepSeek-V4-flash
        }; //DeepSeek-V4-flash
        history //DeepSeek-V4-flash
            .append_message(message) //DeepSeek-V4-flash
            .await //DeepSeek-V4-flash
            .expect("message is stored"); //DeepSeek-V4-flash

        for rounds in [3, 7] {
            //DeepSeek-V4-flash
            history //DeepSeek-V4-flash
                .record_turn_diagnostics(TurnDiagnostics {
                    //DeepSeek-V4-flash
                    message_id: "msg-1".to_owned(), //DeepSeek-V4-flash
                    diagnostics: serde_json::json!({ //DeepSeek-V4-flash
                        "model_round": rounds, //DeepSeek-V4-flash
                        "tool_calls": rounds - 1, //DeepSeek-V4-flash
                        "notes": [{"round": 1, "text": "inspecting"}], //DeepSeek-V4-flash
                        "events": [] //DeepSeek-V4-flash
                    }), //DeepSeek-V4-flash
                }) //DeepSeek-V4-flash
                .await //DeepSeek-V4-flash
                .expect("diagnostics are stored"); //DeepSeek-V4-flash
        } //DeepSeek-V4-flash

        let loaded = history //DeepSeek-V4-flash
            .turn_diagnostics(&session.session_id, DEFAULT_TURN_DIAGNOSTICS_LIMIT) //DeepSeek-V4-flash
            .await //DeepSeek-V4-flash
            .expect("diagnostics are readable"); //DeepSeek-V4-flash
        assert_eq!(loaded.len(), 1, "one row per message, upserted"); //DeepSeek-V4-flash
        assert_eq!(loaded[0].message_id, "msg-1"); //DeepSeek-V4-flash
        assert_eq!(loaded[0].diagnostics["model_round"], 7); //DeepSeek-V4-flash

        // Deleting the message removes its diagnostics with it. //DeepSeek-V4-flash
        history //DeepSeek-V4-flash
            .delete_session(&session.session_id) //DeepSeek-V4-flash
            .await //DeepSeek-V4-flash
            .expect("session is deleted"); //DeepSeek-V4-flash
        let remaining = history
            .turn_diagnostics(&session.session_id, DEFAULT_TURN_DIAGNOSTICS_LIMIT)
            .await; //DeepSeek-V4-flash
        assert!(
            //DeepSeek-V4-flash
            remaining.is_err() || remaining.unwrap().is_empty(), //DeepSeek-V4-flash
            "diagnostics do not outlive their message"           //DeepSeek-V4-flash
        ); //DeepSeek-V4-flash
    } //DeepSeek-V4-flash

    #[tokio::test]
    async fn turn_diagnostics_writes_enforce_serialized_size_and_message_id_limits() {
        let directory = tempfile::tempdir().expect("temporary directory is available");
        let history = SqliteAuditStore::open(directory.path().join("profile.sqlite3"))
            .await
            .expect("profile database opens");
        let session = history.create_session(1).await.expect("session is created");
        history
            .append_message(ChatMessage {
                message_id: "message-1".to_owned(),
                session_id: session.session_id.clone(),
                role: MessageRole::Assistant,
                content: "done".to_owned(),
                created_at_unix_ms: 2,
                outcome: None,
            })
            .await
            .expect("message is stored");

        let exact = "x".repeat(MAX_TURN_DIAGNOSTIC_BYTES - 2);
        history
            .record_turn_diagnostics(TurnDiagnostics {
                message_id: "message-1".to_owned(),
                diagnostics: serde_json::Value::String(exact.clone()),
            })
            .await
            .expect("an exactly bounded diagnostic is stored");
        let loaded = history
            .turn_diagnostics(&session.session_id, 1)
            .await
            .expect("the exact-limit record is readable");
        assert_eq!(loaded[0].diagnostics.as_str(), Some(exact.as_str()));

        let oversized = "x".repeat(MAX_TURN_DIAGNOSTIC_BYTES - 1);
        assert!(matches!(
            history
                .record_turn_diagnostics(TurnDiagnostics {
                    message_id: "message-1".to_owned(),
                    diagnostics: serde_json::Value::String(oversized),
                })
                .await,
            Err(HistoryError::Rejected)
        ));
        for invalid_message_id in [" ".to_owned(), "m".repeat(MAX_MESSAGE_ID_BYTES + 1)] {
            assert!(matches!(
                history
                    .record_turn_diagnostics(TurnDiagnostics {
                        message_id: invalid_message_id,
                        diagnostics: serde_json::json!({}),
                    })
                    .await,
                Err(HistoryError::Rejected)
            ));
        }

        let loaded = history
            .turn_diagnostics(&session.session_id, 1)
            .await
            .expect("rejected replacements leave the prior record intact");
        assert_eq!(loaded[0].diagnostics.as_str(), Some(exact.as_str()));
    }

    #[tokio::test]
    async fn turn_diagnostics_rejects_oversized_legacy_rows() {
        let directory = tempfile::tempdir().expect("temporary directory is available");
        let database_path = directory.path().join("profile.sqlite3");
        let history = SqliteAuditStore::open(&database_path)
            .await
            .expect("profile database opens");
        let session = history.create_session(1).await.expect("session is created");
        history
            .append_message(ChatMessage {
                message_id: "message-1".to_owned(),
                session_id: session.session_id.clone(),
                role: MessageRole::Assistant,
                content: "done".to_owned(),
                created_at_unix_ms: 2,
                outcome: None,
            })
            .await
            .expect("message is stored");
        history
            .record_turn_diagnostics(TurnDiagnostics {
                message_id: "message-1".to_owned(),
                diagnostics: serde_json::json!({"ok": true}),
            })
            .await
            .expect("initial diagnostic is stored");

        let oversized_json = serde_json::to_vec(&"x".repeat(MAX_TURN_DIAGNOSTIC_BYTES))
            .expect("the oversized fixture serializes");
        assert!(oversized_json.len() > MAX_TURN_DIAGNOSTIC_BYTES);
        rusqlite::Connection::open(&database_path)
            .expect("profile database can be opened for the legacy fixture")
            .execute(
                "UPDATE agent_turn_diagnostics SET diagnostics_json = ?1 WHERE message_id = ?2",
                rusqlite::params![oversized_json, "message-1"],
            )
            .expect("oversized legacy row is injected");

        assert!(matches!(
            history.turn_diagnostics(&session.session_id, 1).await,
            Err(HistoryError::Unavailable)
        ));
    }

    #[tokio::test]
    async fn turn_diagnostics_returns_the_latest_limited_rows_in_order() {
        let directory = tempfile::tempdir().expect("temporary directory is available");
        let history = SqliteAuditStore::open(directory.path().join("profile.sqlite3"))
            .await
            .expect("profile database opens");
        let session = history.create_session(1).await.expect("session is created");

        for index in 0..3 {
            let message_id = format!("message-{index}");
            history
                .append_message(ChatMessage {
                    message_id: message_id.clone(),
                    session_id: session.session_id.clone(),
                    role: MessageRole::Assistant,
                    content: format!("turn {index}"),
                    created_at_unix_ms: 2,
                    outcome: None,
                })
                .await
                .expect("message is stored");
            history
                .record_turn_diagnostics(TurnDiagnostics {
                    message_id,
                    diagnostics: serde_json::json!({"index": index}),
                })
                .await
                .expect("diagnostics are stored");
        }

        let loaded = history
            .turn_diagnostics(&session.session_id, 2)
            .await
            .expect("bounded diagnostics are readable");
        assert_eq!(
            loaded
                .iter()
                .map(|entry| entry.diagnostics["index"].as_u64().unwrap())
                .collect::<Vec<_>>(),
            vec![1, 2]
        );
        assert_eq!(
            loaded
                .iter()
                .map(|entry| entry.message_id.as_str())
                .collect::<Vec<_>>(),
            vec!["message-1", "message-2"]
        );
        assert!(matches!(
            history.turn_diagnostics(&session.session_id, 0).await,
            Err(HistoryError::Rejected)
        ));
        assert!(matches!(
            history
                .turn_diagnostics(&session.session_id, MAX_TURN_DIAGNOSTICS_LIMIT + 1)
                .await,
            Err(HistoryError::Rejected)
        ));
    }

    #[tokio::test]
    async fn rejects_invalid_or_user_message_outcomes() {
        let directory = tempfile::tempdir().expect("temporary directory is available");
        let history = SqliteAuditStore::open(directory.path().join("profile.sqlite3"))
            .await
            .expect("profile database opens");
        let session = history.create_session(1).await.expect("session is created");
        for (role, outcome) in [
            (
                MessageRole::Assistant,
                TurnOutcome::new(TurnOutcomeStatus::Failed, Some("path/to/secret".to_owned())),
            ),
            (
                MessageRole::User,
                TurnOutcome::new(TurnOutcomeStatus::Completed, None),
            ),
        ] {
            assert_eq!(
                history
                    .append_message(ChatMessage {
                        message_id: uuid::Uuid::new_v4().to_string(),
                        session_id: session.session_id.clone(),
                        role,
                        content: "not persisted".to_owned(),
                        created_at_unix_ms: 2,
                        outcome: Some(outcome),
                    })
                    .await,
                Err(HistoryError::Rejected)
            );
        }
    }

    #[tokio::test]
    async fn split_history_imports_once_and_preserves_project_membership() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("profile.sqlite3");
        let sessions = directory.path().join("sessions/sessions.db");
        let projects = directory.path().join("projects/projects.db");
        let legacy = SqliteAuditStore::open(&source).await.unwrap();
        let session = legacy.create_session(1).await.unwrap();
        let project = legacy.create_project("Research".into()).await.unwrap();
        legacy.update_session(&session.session_id, iws_agent_history::SessionUpdate::Move {
            project_id: Some(project.project_id.as_str().into()),
        }).await.unwrap();
        legacy.append_message(ChatMessage {
            message_id: "old-message".into(), session_id: session.session_id.clone(),
            role: MessageRole::User, content: "Old transcript".into(), created_at_unix_ms: 2,
            outcome: None,
        }).await.unwrap();
        legacy.set_local_preference("example".into(), true).await.unwrap();
        let history = SqliteAuditStore::open_with_history(&source, sessions.clone(), projects.clone()).await.unwrap();
        let project_path = |id: &SessionId| projects.parent().unwrap().join(format!("project-{}.db", id.as_str()));
        let first = project_path(&project.project_id);
        assert!(first.is_file());
        assert!(history.local_preference("example".into()).await.unwrap());
        assert_eq!(history.project_sessions(&project.project_id, 10).await.unwrap().len(), 1);
        assert_eq!(history.get_messages(&session.session_id, 10).await.unwrap().len(), 1);
        let second = history.create_project("Second".into()).await.unwrap();
        let second_path = project_path(&second.project_id);
        assert_ne!(first, second_path);
        assert!(second_path.is_file());
        history.update_session(&session.session_id, iws_agent_history::SessionUpdate::Move {
            project_id: Some(second.project_id.as_str().into()),
        }).await.unwrap();
        assert!(history.project_sessions(&project.project_id, 10).await.unwrap().is_empty());
        assert_eq!(history.project_sessions(&second.project_id, 10).await.unwrap().len(), 1);
        history.rename_project(&second.project_id, "Renamed".into()).await.unwrap();
        assert!(second_path.is_file());
        history.delete_project(&project.project_id).await.unwrap();
        assert!(!first.exists());
        history.delete_session(&session.session_id).await.unwrap();
        drop(history);
        let history = SqliteAuditStore::open_with_history(&source, sessions, projects).await.unwrap();
        assert_eq!(history.list_projects().await.unwrap()[0].name, "Renamed");
        assert!(history.project_sessions(&second.project_id, 10).await.unwrap().is_empty());
        assert!(!first.exists());
        assert!(history.list_sessions(10).await.unwrap().is_empty());
        assert_eq!(legacy.get_messages(&session.session_id, 10).await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn projects_preserve_existing_transcripts_and_session_deletion_cascades() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("profile.sqlite3");
        {
            let connection = rusqlite::Connection::open(&path).unwrap();
            connection
                .execute_batch(
                    "PRAGMA user_version = 1;
                CREATE TABLE agent_sessions (session_id TEXT PRIMARY KEY, title TEXT NOT NULL,
                    created_at_unix_ms INTEGER NOT NULL, updated_at_unix_ms INTEGER NOT NULL);
                INSERT INTO agent_sessions VALUES ('legacy', 'Existing chat', 1, 1);",
                )
                .unwrap();
        }
        let history = SqliteAuditStore::open(&path).await.unwrap();
        let session = history.list_sessions(10).await.unwrap().remove(0);
        let id = &session.session_id;
        history
            .append_message(ChatMessage {
                message_id: "message".into(),
                session_id: id.clone(),
                role: MessageRole::User,
                content: "keep on project deletion".into(),
                created_at_unix_ms: 2,
                outcome: None,
            })
            .await
            .unwrap();
        let project = history.create_project(" Research ".into()).await.unwrap();
        history
            .update_session(
                id,
                iws_agent_history::SessionUpdate::Move {
                    project_id: Some(project.project_id.as_str().into()),
                },
            )
            .await
            .unwrap();
        history
            .update_session(
                id,
                iws_agent_history::SessionUpdate::Rename {
                    name: "Renamed chat".into(),
                },
            )
            .await
            .unwrap();
        assert_eq!(
            history
                .project_sessions(&project.project_id, 10)
                .await
                .unwrap()[0]
                .title,
            "Renamed chat"
        );
        history.delete_project(&project.project_id).await.unwrap();
        assert_eq!(history.get_messages(id, 10).await.unwrap().len(), 1);
        history.delete_session(id).await.unwrap();
        assert_eq!(
            history.get_messages(id, 10).await,
            Err(HistoryError::SessionNotFound)
        );
        assert_eq!(
            rusqlite::Connection::open(&path)
                .unwrap()
                .query_row("SELECT COUNT(*) FROM agent_messages", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
}
