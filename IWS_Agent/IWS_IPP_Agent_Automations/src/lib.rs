use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, TransactionBehavior};
use serde::{Deserialize, Serialize};

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
#[derive(Default)]
pub struct AutomationInput {
    pub name: String,
    pub prompt: String,
    pub channel_id: Option<String>,
    pub model_profile_id: Option<String>,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub trigger: AutomationTrigger,
    #[serde(default)]
    pub schedule_time: Option<String>,
    #[serde(default)]
    pub folder_path: Option<String>,
    #[serde(default)]
    pub mode: AutomationMode,
    #[serde(default)]
    pub permission_mode: AutomationPermissionMode,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AutomationTrigger {
    #[default]
    Manual,
    Daily,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AutomationMode {
    #[default]
    Interactive,
    Plan,
    Autopilot,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AutomationPermissionMode {
    Manual,
    #[default]
    Assisted,
    AllowAll,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Automation {
    pub id: String,
    #[serde(flatten)]
    pub input: AutomationInput,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_scheduled_date: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub run_history: Vec<AutomationRun>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AutomationRunStatus {
    Running,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct AutomationRun {
    pub id: String,
    pub started_at_unix_ms: u64,
    pub finished_at_unix_ms: Option<u64>,
    pub status: AutomationRunStatus,
    pub session_id: Option<String>,
    pub summary: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutomationError {
    Invalid,
    NotFound,
    Unavailable,
    Conflict,
}

const RECORD_LIMIT: usize = 100;
const SIZE_LIMIT: u64 = 2 * 1024 * 1024;
const FOLDER_DEPTH_LIMIT: usize = 4;
const FOLDER_ENTRY_LIMIT: usize = 10_000;
const FOLDER_RESULT_LIMIT: usize = 256;
const RUN_HISTORY_LIMIT: usize = 50;
const BLOCKED_FOLDER_NAMES: [&str; 5] = [".git", ".ssh", "target", "node_modules", ".venv"];

pub struct AutomationStore {
    path: PathBuf,
    sqlite: bool,
    workspace_root: Option<PathBuf>,
    lock: tokio::sync::Mutex<()>,
}

impl AutomationStore {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            sqlite: false,
            workspace_root: None,
            lock: tokio::sync::Mutex::new(()),
        }
    }

    pub async fn open_sqlite(path: PathBuf, legacy: PathBuf) -> Result<Self, AutomationError> {
        let database = path.clone();
        tokio::task::spawn_blocking(move || {
            let mut connection = automation_connection(&database)?;
            let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|_| AutomationError::Unavailable)?;
            transaction.execute_batch("CREATE TABLE IF NOT EXISTS automation_state (
                singleton INTEGER PRIMARY KEY CHECK (singleton = 1), records_json BLOB NOT NULL
            );").map_err(|_| AutomationError::Unavailable)?;
            let initialized: bool = transaction.query_row(
                "SELECT EXISTS(SELECT 1 FROM automation_state WHERE singleton = 1)", [], |row| row.get(0),
            ).map_err(|_| AutomationError::Unavailable)?;
            if !initialized {
                let bytes = automation_bytes(&read(&legacy)?)?;
                transaction.execute("INSERT INTO automation_state VALUES (1, ?1)", [bytes])
                    .map_err(|_| AutomationError::Unavailable)?;
            }
            transaction.commit().map_err(|_| AutomationError::Unavailable)
        }).await.map_err(|_| AutomationError::Unavailable)??;
        Ok(Self { sqlite: true, ..Self::new(path) })
    }

    pub fn with_workspace_root(mut self, root: PathBuf) -> Self {
        self.workspace_root = Some(root);
        self
    }

    pub async fn list(&self) -> Result<Vec<Automation>, AutomationError> {
        self.access(|records| Ok(records.clone()), false).await
    }

    pub async fn set_project_id(
        &self,
        automation_id: String,
        project_id: String,
    ) -> Result<Automation, AutomationError> {
        if project_id.is_empty() || project_id.len() > 128 {
            return Err(AutomationError::Invalid);
        }
        self.access(
            move |records| {
                let record = records
                    .iter_mut()
                    .find(|record| record.id == automation_id)
                    .ok_or(AutomationError::NotFound)?;
                record.project_id = Some(project_id);
                Ok(record.clone())
            },
            true,
        )
        .await
    }

    pub async fn folders(&self) -> Result<Vec<String>, AutomationError> {
        let root = self
            .workspace_root
            .clone()
            .ok_or(AutomationError::Unavailable)?;
        tokio::task::spawn_blocking(move || discover_folders(&root))
            .await
            .map_err(|_| AutomationError::Unavailable)?
    }

    pub async fn claim_next_daily_due(
        &self,
        local_date: String,
        local_time: String,
    ) -> Result<Option<(Automation, AutomationRun)>, AutomationError> {
        if !valid_local_date(&local_date) || !valid_local_time(&local_time) {
            return Err(AutomationError::Invalid);
        }
        self.access(
            move |records| {
                let due = records
                    .iter_mut()
                    .filter(|record| {
                        record.input.enabled
                            && record.input.trigger == AutomationTrigger::Daily
                            && record.input.mode == AutomationMode::Autopilot
                            && record.input.permission_mode == AutomationPermissionMode::AllowAll
                            && record.input.schedule_time.as_deref().is_some_and(|time| {
                                valid_local_time(time) && time <= local_time.as_str()
                            })
                            && record.last_scheduled_date.as_deref() != Some(local_date.as_str())
                            && !has_running_run(record)
                    })
                    .min_by(|left, right| left.input.schedule_time.cmp(&right.input.schedule_time));
                Ok(due.map(|record| {
                    record.last_scheduled_date = Some(local_date);
                    reserve_run(record)
                }))
            },
            true,
        )
        .await
    }

    pub async fn begin_run(
        &self,
        automation_id: String,
    ) -> Result<(Automation, AutomationRun), AutomationError> {
        self.access(
            move |records| {
                let record = records
                    .iter_mut()
                    .find(|record| record.id == automation_id)
                    .ok_or(AutomationError::NotFound)?;
                if has_running_run(record) {
                    return Err(AutomationError::Conflict);
                }
                Ok(reserve_run(record))
            },
            true,
        )
        .await
    }

    pub async fn finish_run(
        &self,
        automation_id: String,
        run_id: String,
        status: AutomationRunStatus,
        session_id: Option<String>,
        summary: Option<String>,
    ) -> Result<AutomationRun, AutomationError> {
        if status == AutomationRunStatus::Running {
            return Err(AutomationError::Invalid);
        }
        self.access(
            move |records| {
                let record = records
                    .iter_mut()
                    .find(|record| record.id == automation_id)
                    .ok_or(AutomationError::NotFound)?;
                let run = record
                    .run_history
                    .iter_mut()
                    .find(|run| run.id == run_id)
                    .ok_or(AutomationError::NotFound)?;
                if run.status != AutomationRunStatus::Running {
                    return Err(AutomationError::Invalid);
                }
                run.finished_at_unix_ms = Some(now_unix_ms());
                run.status = status;
                run.session_id = session_id;
                run.summary = summary.map(|value| value.chars().take(512).collect());
                Ok(run.clone())
            },
            true,
        )
        .await
    }

    pub async fn recover_interrupted_runs(&self) -> Result<(), AutomationError> {
        self.access(
            |records| {
                let finished_at = now_unix_ms();
                for record in records {
                    for run in &mut record.run_history {
                        if run.status == AutomationRunStatus::Running {
                            run.status = AutomationRunStatus::Failed;
                            run.finished_at_unix_ms = Some(finished_at);
                            run.summary = Some("Interrupted by application shutdown".to_owned());
                        }
                    }
                }
                Ok(())
            },
            true,
        )
        .await
    }

    pub async fn save(
        &self,
        id: Option<String>,
        mut input: AutomationInput,
    ) -> Result<Automation, AutomationError> {
        input.name = input.name.trim().to_owned();
        input.prompt = input.prompt.trim().to_owned();
        if input.name.is_empty()
            || input.name.chars().count() > 100
            || input.name.chars().any(char::is_control)
            || input.prompt.is_empty()
            || input.prompt.len() > 8192
        {
            return Err(AutomationError::Invalid);
        }
        match input.trigger {
            AutomationTrigger::Manual => input.schedule_time = None,
            AutomationTrigger::Daily => {
                if !input
                    .schedule_time
                    .as_deref()
                    .is_some_and(valid_local_time)
                    || input.mode != AutomationMode::Autopilot
                    || input.permission_mode != AutomationPermissionMode::AllowAll
                {
                    return Err(AutomationError::Invalid);
                }
            }
        }
        if let Some(folder_path) = input.folder_path.take() {
            let folder_path = normalize_folder_path(&folder_path)?;
            let root = self
                .workspace_root
                .as_deref()
                .ok_or(AutomationError::Unavailable)?;
            validate_folder(root, &folder_path)?;
            input.folder_path = Some(folder_path);
        }
        self.access(
            move |records| {
                if let Some(id) = id {
                    let record = records
                        .iter_mut()
                        .find(|record| record.id == id)
                        .ok_or(AutomationError::NotFound)?;
                    record.input = input;
                    Ok(record.clone())
                } else {
                    if records.len() >= RECORD_LIMIT {
                        return Err(AutomationError::Invalid);
                    }
                    let record = Automation {
                        id: uuid::Uuid::new_v4().to_string(),
                        input,
                        project_id: None,
                        last_scheduled_date: None,
                        run_history: Vec::new(),
                    };
                    records.insert(0, record.clone());
                    Ok(record)
                }
            },
            true,
        )
        .await
    }

    pub async fn delete(&self, id: String) -> Result<(), AutomationError> {
        self.access(
            move |records| {
                let index = records
                    .iter()
                    .position(|record| record.id == id)
                    .ok_or(AutomationError::NotFound)?;
                if has_running_run(&records[index]) {
                    return Err(AutomationError::Conflict);
                }
                records.remove(index);
                Ok(())
            },
            true,
        )
        .await
    }

    async fn access<Output: Send + 'static>(
        &self,
        operation: impl FnOnce(&mut Vec<Automation>) -> Result<Output, AutomationError> + Send + 'static,
        write: bool,
    ) -> Result<Output, AutomationError> {
        let _lock = self.lock.lock().await;
        let path = self.path.clone();
        let sqlite = self.sqlite;
        tokio::task::spawn_blocking(move || {
            if sqlite {
                let mut connection = automation_connection(&path)?;
                let mode = if write { TransactionBehavior::Immediate } else { TransactionBehavior::Deferred };
                let transaction = connection.transaction_with_behavior(mode)
                    .map_err(|_| AutomationError::Unavailable)?;
                let bytes: Vec<u8> = transaction.query_row(
                    "SELECT records_json FROM automation_state WHERE singleton = 1", [], |row| row.get(0),
                ).map_err(|_| AutomationError::Unavailable)?;
                let mut records = serde_json::from_slice(&bytes).map_err(|_| AutomationError::Unavailable)?;
                let output = operation(&mut records)?;
                if write {
                    transaction.execute("UPDATE automation_state SET records_json = ?1 WHERE singleton = 1", [automation_bytes(&records)?])
                        .map_err(|_| AutomationError::Unavailable)?;
                }
                transaction.commit().map_err(|_| AutomationError::Unavailable)?;
                return Ok(output);
            }
            let mut records = read(&path)?;
            let output = operation(&mut records)?;
            if write {
                let parent = path.parent().ok_or(AutomationError::Unavailable)?;
                let mut file = tempfile::NamedTempFile::new_in(parent)
                    .map_err(|_| AutomationError::Unavailable)?;
                let bytes = automation_bytes(&records)?;
                file.write_all(&bytes)
                    .and_then(|()| file.as_file().sync_all())
                    .map_err(|_| AutomationError::Unavailable)?;
                file.persist(path)
                    .map_err(|_| AutomationError::Unavailable)?;
            }
            Ok(output)
        })
        .await
        .map_err(|_| AutomationError::Unavailable)?
    }
}

fn automation_connection(path: &Path) -> Result<Connection, AutomationError> {
    let connection = Connection::open(path).map_err(|_| AutomationError::Unavailable)?;
    connection.busy_timeout(std::time::Duration::from_secs(5)).map_err(|_| AutomationError::Unavailable)?;
    Ok(connection)
}

fn automation_bytes(records: &[Automation]) -> Result<Vec<u8>, AutomationError> {
    let bytes = serde_json::to_vec(records).map_err(|_| AutomationError::Unavailable)?;
    if bytes.len() as u64 > SIZE_LIMIT {
        return Err(AutomationError::Invalid);
    }
    Ok(bytes)
}

fn has_running_run(record: &Automation) -> bool {
    record.run_history.iter().any(|run| run.status == AutomationRunStatus::Running)
}

fn reserve_run(record: &mut Automation) -> (Automation, AutomationRun) {
    let run = AutomationRun {
        id: uuid::Uuid::new_v4().to_string(),
        started_at_unix_ms: now_unix_ms(),
        finished_at_unix_ms: None,
        status: AutomationRunStatus::Running,
        session_id: None,
        summary: None,
    };
    record.run_history.push(run.clone());
    if record.run_history.len() > RUN_HISTORY_LIMIT {
        record.run_history.drain(..record.run_history.len() - RUN_HISTORY_LIMIT);
    }
    (record.clone(), run)
}

fn valid_local_time(value: &str) -> bool {
    if value.len() != 5 || value.as_bytes()[2] != b':' {
        return false;
    }
    let (hour, minute) = (&value[..2], &value[3..]);
    hour.parse::<u8>().is_ok_and(|hour| hour < 24)
        && minute.parse::<u8>().is_ok_and(|minute| minute < 60)
}

fn valid_local_date(value: &str) -> bool {
    let parts = value.split('-').collect::<Vec<_>>();
    parts.len() == 3
        && parts[0].len() == 4
        && parts[0].parse::<u16>().is_ok()
        && parts[1].parse::<u8>().is_ok_and(|month| (1..=12).contains(&month))
        && parts[2].parse::<u8>().is_ok_and(|day| (1..=31).contains(&day))
}

fn normalize_folder_path(value: &str) -> Result<String, AutomationError> {
    let value = value.trim().replace('\\', "/");
    if value.is_empty() || value.chars().count() > 512 || value.chars().any(char::is_control) {
        return Err(AutomationError::Invalid);
    }
    let path = Path::new(&value);
    if path.is_absolute()
        || path
            .components()
            .any(|component| !matches!(component, Component::Normal(_) | Component::CurDir))
    {
        return Err(AutomationError::Invalid);
    }
    let normalized = path
        .components()
        .filter_map(|component| match component {
            Component::Normal(value) => Some(value.to_string_lossy().into_owned()),
            Component::CurDir => None,
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/");
    Ok(if normalized.is_empty() {
        ".".to_owned()
    } else {
        normalized
    })
}

fn validate_folder(root: &Path, relative: &str) -> Result<(), AutomationError> {
    let root = root
        .canonicalize()
        .map_err(|_| AutomationError::Unavailable)?;
    let candidate = if relative == "." {
        root.clone()
    } else {
        root.join(relative)
    };
    let folder = candidate
        .canonicalize()
        .map_err(|_| AutomationError::Invalid)?;
    if !folder.is_dir() || !folder.starts_with(&root) {
        return Err(AutomationError::Invalid);
    }
    if folder
        .strip_prefix(&root)
        .map_err(|_| AutomationError::Invalid)?
        .components()
        .any(|component| {
            BLOCKED_FOLDER_NAMES
                .iter()
                .any(|blocked| component.as_os_str().eq_ignore_ascii_case(blocked))
        })
    {
        return Err(AutomationError::Invalid);
    }
    Ok(())
}

fn discover_folders(root: &Path) -> Result<Vec<String>, AutomationError> {
    let root = root
        .canonicalize()
        .map_err(|_| AutomationError::Unavailable)?;
    if !root.is_dir() {
        return Err(AutomationError::Unavailable);
    }
    let mut folders = vec![".".to_owned()];
    let mut pending = vec![(root.clone(), 0usize)];
    let mut visited = 0usize;
    while let Some((parent, depth)) = pending.pop() {
        if depth >= FOLDER_DEPTH_LIMIT || folders.len() >= FOLDER_RESULT_LIMIT {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&parent) else {
            continue;
        };
        let mut entries = entries.filter_map(Result::ok).collect::<Vec<_>>();
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            visited += 1;
            if visited > FOLDER_ENTRY_LIMIT || folders.len() >= FOLDER_RESULT_LIMIT {
                break;
            }
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if !file_type.is_dir() || file_type.is_symlink() {
                continue;
            }
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.')
                || BLOCKED_FOLDER_NAMES
                    .iter()
                    .any(|blocked| name.eq_ignore_ascii_case(blocked))
            {
                continue;
            }
            let Ok(path) = entry.path().canonicalize() else {
                continue;
            };
            if !path.starts_with(&root) {
                continue;
            }
            let Ok(relative) = path.strip_prefix(&root) else {
                continue;
            };
            folders.push(relative.to_string_lossy().replace('\\', "/"));
            pending.push((path, depth + 1));
        }
    }
    folders.sort();
    if folders.first().is_none_or(|folder| folder != ".") {
        folders.insert(0, ".".to_owned());
    }
    Ok(folders)
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or_default()
}

fn read(path: &Path) -> Result<Vec<Automation>, AutomationError> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err(AutomationError::Unavailable),
    };
    let mut data = Vec::new();
    file.take(SIZE_LIMIT + 1)
        .read_to_end(&mut data)
        .map_err(|_| AutomationError::Unavailable)?;
    if data.len() as u64 > SIZE_LIMIT {
        return Err(AutomationError::Unavailable);
    }
    serde_json::from_slice(&data).map_err(|_| AutomationError::Unavailable)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(name: &str) -> AutomationInput {
        AutomationInput {
            name: name.into(),
            prompt: "Summarize the selected folder".into(),
            folder_path: Some(".".into()),
            ..AutomationInput::default()
        }
    }

    #[tokio::test]
    async fn saves_edits_and_removes_saved_tasks_across_reopen() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("automations.json");
        let store = AutomationStore::new(path.clone()).with_workspace_root(directory.path().into());
        let mut input = input(" Weekly notes ");
        let entry = store.save(None, input.clone()).await.unwrap();
        assert_eq!(entry.input.name, "Weekly notes");
        input.name = "Daily notes".into();
        store.save(Some(entry.id.clone()), input).await.unwrap();
        let reopened = AutomationStore::new(path).with_workspace_root(directory.path().into());
        assert_eq!(reopened.list().await.unwrap()[0].input.name, "Daily notes");
        reopened.delete(entry.id).await.unwrap();
        assert!(store.list().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn daily_claims_are_enabled_approved_and_once_per_local_date() {
        let directory = tempfile::tempdir().unwrap();
        let store = AutomationStore::new(directory.path().join("automations.json"))
            .with_workspace_root(directory.path().into());
        let mut unsafe_daily = input("Unsafe daily review");
        unsafe_daily.trigger = AutomationTrigger::Daily;
        unsafe_daily.schedule_time = Some("09:00".into());
        assert!(matches!(
            store.save(None, unsafe_daily).await,
            Err(AutomationError::Invalid)
        ));

        let mut task = input("Daily folder review");
        task.enabled = true;
        task.trigger = AutomationTrigger::Daily;
        task.schedule_time = Some("09:00".into());
        task.mode = AutomationMode::Autopilot;
        task.permission_mode = AutomationPermissionMode::AllowAll;
        let record = store.save(None, task).await.unwrap();

        assert!(store
            .claim_next_daily_due("2026-11-28".into(), "08:59".into())
            .await
            .unwrap()
            .is_none());
        let (_, manual_run) = store.begin_run(record.id.clone()).await.unwrap();
        assert!(store
            .claim_next_daily_due("2026-11-28".into(), "09:00".into())
            .await
            .unwrap()
            .is_none());
        store.finish_run(record.id.clone(), manual_run.id, AutomationRunStatus::Completed, None, None)
            .await.unwrap();
        let (claimed, run) = store
            .claim_next_daily_due("2026-11-28".into(), "09:01".into())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(claimed.id, record.id);
        assert_eq!(run.status, AutomationRunStatus::Running);
        assert_eq!(store.delete(record.id.clone()).await, Err(AutomationError::Conflict));
        store.finish_run(record.id, run.id, AutomationRunStatus::Completed, None, None)
            .await.unwrap();
        assert!(store
            .claim_next_daily_due("2026-11-28".into(), "23:59".into())
            .await
            .unwrap()
            .is_none());
    }

    #[tokio::test]
    async fn folder_selection_is_workspace_relative_and_skips_private_directories() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(directory.path().join("src")).unwrap();
        std::fs::create_dir_all(directory.path().join(".private")).unwrap();
        std::fs::create_dir_all(directory.path().join("node_modules")).unwrap();
        let store = AutomationStore::new(directory.path().join("automations.json"))
            .with_workspace_root(directory.path().into());

        let folders = store.folders().await.unwrap();
        assert_eq!(folders, [".", "src"]);
        assert!(store.save(None, input("Valid folder")).await.is_ok());

        let mut invalid = input("Absolute folder");
        invalid.folder_path = Some(directory.path().to_string_lossy().into_owned());
        assert!(matches!(
            store.save(None, invalid).await,
            Err(AutomationError::Invalid)
        ));
    }

    #[tokio::test]
    async fn sqlite_import_preserves_runs_and_does_not_restore_deleted_records() {
        let directory = tempfile::tempdir().unwrap();
        let legacy_path = directory.path().join("automations.json");
        let database_path = directory.path().join("projects.db");
        let legacy = AutomationStore::new(legacy_path.clone())
            .with_workspace_root(directory.path().to_path_buf());
        let task = legacy.save(None, input("Existing review")).await.unwrap();
        legacy.set_project_id(task.id.clone(), "project-1".into()).await.unwrap();
        let (_, run) = legacy.begin_run(task.id.clone()).await.unwrap();
        legacy.finish_run(task.id.clone(), run.id, AutomationRunStatus::Completed,
            Some("session-1".into()), None).await.unwrap();

        let migrated = AutomationStore::open_sqlite(database_path.clone(), legacy_path.clone()).await.unwrap();
        let records = migrated.list().await.unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].id, task.id);
        assert_eq!(records[0].project_id.as_deref(), Some("project-1"));
        assert_eq!(records[0].run_history[0].session_id.as_deref(), Some("session-1"));
        migrated.delete(task.id).await.unwrap();

        let reopened = AutomationStore::open_sqlite(database_path, legacy_path).await.unwrap();
        assert!(reopened.list().await.unwrap().is_empty());
        assert_eq!(legacy.list().await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn legacy_records_load_and_run_history_recovers_after_restart() {
        let legacy: Vec<Automation> = serde_json::from_str(
            r#"[{"id":"legacy","name":"Old","prompt":"Run","channel_id":null,"model_profile_id":null}]"#,
        )
        .unwrap();
        assert!(!legacy[0].input.enabled);
        assert_eq!(legacy[0].input.trigger, AutomationTrigger::Manual);
        assert!(legacy[0].run_history.is_empty());

        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("automations.json");
        let store = AutomationStore::new(path.clone()).with_workspace_root(directory.path().into());
        let task = store.save(None, input("Run history")).await.unwrap();
        let (_, completed) = store.begin_run(task.id.clone()).await.unwrap();
        assert!(matches!(
            store.begin_run(task.id.clone()).await,
            Err(AutomationError::Conflict)
        ));
        store
            .finish_run(
                task.id.clone(),
                completed.id.clone(),
                AutomationRunStatus::Completed,
                Some("session-1".into()),
                Some("Finished".into()),
            )
            .await
            .unwrap();
        let (_, interrupted) = store.begin_run(task.id.clone()).await.unwrap();

        let reopened = AutomationStore::new(path).with_workspace_root(directory.path().into());
        reopened.recover_interrupted_runs().await.unwrap();
        let record = reopened.list().await.unwrap().remove(0);
        assert_eq!(record.run_history.len(), 2);
        assert_eq!(record.run_history[0].status, AutomationRunStatus::Completed);
        assert_eq!(record.run_history[0].session_id.as_deref(), Some("session-1"));
        assert_eq!(record.run_history[1].id, interrupted.id);
        assert_eq!(record.run_history[1].status, AutomationRunStatus::Failed);
        assert_eq!(
            record.run_history[1].summary.as_deref(),
            Some("Interrupted by application shutdown")
        );
    }
}
