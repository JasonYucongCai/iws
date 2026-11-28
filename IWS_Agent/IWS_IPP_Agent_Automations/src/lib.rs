use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AutomationInput {
    pub name: String,
    pub prompt: String,
    pub channel_id: Option<String>,
    pub model_profile_id: Option<String>,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Automation {
    pub id: String,
    #[serde(flatten)]
    pub input: AutomationInput,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutomationError {
    Invalid,
    NotFound,
    Unavailable,
}

const RECORD_LIMIT: usize = 100;
const SIZE_LIMIT: u64 = 2 * 1024 * 1024;

pub struct AutomationStore {
    path: PathBuf,
    lock: tokio::sync::Mutex<()>,
}

impl AutomationStore {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            lock: tokio::sync::Mutex::new(()),
        }
    }

    pub async fn list(&self) -> Result<Vec<Automation>, AutomationError> {
        self.access(|records| Ok(records.clone()), false).await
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
        tokio::task::spawn_blocking(move || {
            let mut records = read(&path)?;
            let output = operation(&mut records)?;
            if write {
                let parent = path.parent().ok_or(AutomationError::Unavailable)?;
                let mut file = tempfile::NamedTempFile::new_in(parent)
                    .map_err(|_| AutomationError::Unavailable)?;
                let bytes =
                    serde_json::to_vec(&records).map_err(|_| AutomationError::Unavailable)?;
                if bytes.len() as u64 > SIZE_LIMIT {
                    return Err(AutomationError::Invalid);
                }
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

    #[tokio::test]
    async fn saves_edits_and_removes_saved_tasks_across_reopen() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("automations.json");
        let store = AutomationStore::new(path.clone());
        let mut input = AutomationInput {
            name: " Weekly notes ".into(),
            prompt: "Summarize the notes".into(),
            channel_id: None,
            model_profile_id: None,
        };
        let entry = store.save(None, input.clone()).await.unwrap();
        assert_eq!(entry.input.name, "Weekly notes");
        input.name = "Daily notes".into();
        store.save(Some(entry.id.clone()), input).await.unwrap();
        let reopened = AutomationStore::new(path);
        assert_eq!(reopened.list().await.unwrap()[0].input.name, "Daily notes");
        reopened.delete(entry.id).await.unwrap();
        assert!(store.list().await.unwrap().is_empty());
    }
}
