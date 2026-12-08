use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

use crate::{HistoryError, Project, SessionId, SessionSummary, SessionUpdate, project_name};

pub const PROJECT_SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS agent_projects (
        project_id TEXT PRIMARY KEY,
        name TEXT NOT NULL
    );
    CREATE TABLE IF NOT EXISTS agent_project_sessions (
        session_id TEXT PRIMARY KEY REFERENCES agent_sessions(session_id) ON DELETE CASCADE,
        project_id TEXT NOT NULL REFERENCES agent_projects(project_id) ON DELETE CASCADE
    );
    CREATE INDEX IF NOT EXISTS agent_project_members ON agent_project_sessions(project_id);";

const PROJECT_FILE_SCHEMA: &str = "
    CREATE TABLE agent_projects (project_id TEXT PRIMARY KEY, name TEXT NOT NULL);
    CREATE TABLE agent_project_sessions (
        session_id TEXT PRIMARY KEY,
        project_id TEXT NOT NULL REFERENCES agent_projects(project_id) ON DELETE CASCADE
    );";
const PROJECT_DIRECTORY_ENTRY_LIMIT: usize = 10_000; // iws-agent cap raw project-history directory scans 2026-12-08-10-25

#[derive(Clone)]
pub struct ProjectFiles(PathBuf);

impl ProjectFiles {
    pub fn new(directory: PathBuf) -> Self {
        Self(directory)
    }

    fn path(&self, id: &SessionId) -> PathBuf {
        self.0.join(format!("project-{}.db", id.as_str()))
    }

    fn entries(&self) -> Result<Vec<(SessionId, PathBuf)>, HistoryError> {
        let mut files = Vec::new();
        for (entry_index, entry) in self.0.read_dir().map_err(unavailable)?.enumerate() { // iws-agent bound every raw entry inspected during project discovery 2026-12-08-10-25
            if entry_index >= PROJECT_DIRECTORY_ENTRY_LIMIT { // iws-agent accept exactly the configured scan budget 2026-12-08-10-25
                return Err(HistoryError::Unavailable); // iws-agent reject overflow instead of returning partial project data 2026-12-08-10-25
            } // iws-agent finish project directory scan admission 2026-12-08-10-25
            let entry = entry.map_err(unavailable)?; // iws-agent count failed iterator entries inside the raw scan budget 2026-12-08-10-25
            let name = entry.file_name();
            let Some(id) = name.to_str().and_then(|name| name.strip_prefix("project-")).and_then(|name| name.strip_suffix(".db")) else { continue };
            if !entry.file_type().map_err(unavailable)?.is_file() {
                return Err(HistoryError::Unavailable);
            }
            files.push((SessionId::parse(id)?, entry.path()));
        }
        Ok(files)
    }

    fn existing_path(&self, id: &SessionId) -> Result<PathBuf, HistoryError> {
        let path = self.path(id);
        match path.symlink_metadata() {
            Ok(metadata) if metadata.is_file() => Ok(path),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Err(HistoryError::SessionNotFound),
            _ => Err(HistoryError::Unavailable),
        }
    }

    pub fn import(&self, source: &Connection) -> Result<(), HistoryError> {
        for project in list_projects(source)? {
            let mut query = source.prepare("SELECT session_id FROM agent_project_sessions WHERE project_id = ?1").map_err(unavailable)?;
            let sessions = query.query_map([project.project_id.as_str()], |row| row.get::<_, String>(0))
                .map_err(unavailable)?.collect::<rusqlite::Result<Vec<_>>>().map_err(unavailable)?;
            self.write_new(&project, &sessions, true)?;
        }
        Ok(())
    }

    fn write_new(&self, project: &Project, sessions: &[String], importing: bool) -> Result<(), HistoryError> {
        let path = self.path(&project.project_id);
        if importing && self.existing_path(&project.project_id).is_ok() {
            let existing = open_project(&path, false)?;
            let mut query = existing.prepare("SELECT session_id FROM agent_project_sessions ORDER BY session_id").map_err(unavailable)?;
            let membership = query.query_map([], |row| row.get::<_, String>(0)).map_err(unavailable)?
                .collect::<rusqlite::Result<Vec<_>>>().map_err(unavailable)?;
            let mut expected = sessions.to_vec();
            expected.sort_unstable();
            return if list_projects(&existing)? == [project.clone()] && membership == expected {
                Ok(())
            } else {
                Err(HistoryError::Unavailable)
            };
        }
        let temporary = tempfile::NamedTempFile::new_in(&self.0).map_err(unavailable)?;
        let mut database = open_project(temporary.path(), true)?;
        let transaction = database.transaction().map_err(unavailable)?;
        transaction.execute_batch(PROJECT_FILE_SCHEMA).map_err(unavailable)?;
        transaction.execute("INSERT INTO agent_projects VALUES (?1, ?2)", params![project.project_id.as_str(), project.name]).map_err(unavailable)?;
        for session in sessions {
            transaction.execute("INSERT INTO agent_project_sessions VALUES (?1, ?2)", params![session, project.project_id.as_str()]).map_err(unavailable)?;
        }
        transaction.commit().map_err(unavailable)?;
        drop(database);
        temporary.persist_noclobber(path).map_err(unavailable)?;
        Ok(())
    }

    pub fn list(&self) -> Result<Vec<Project>, HistoryError> {
        let mut projects = Vec::new();
        for (id, path) in self.entries()? {
            let rows = list_projects(&open_project(&path, false)?)?;
            if rows.len() != 1 || rows[0].project_id != id {
                return Err(HistoryError::Unavailable);
            }
            projects.extend(rows);
        }
        projects.sort_by(|left, right| left.name.to_ascii_lowercase().cmp(&right.name.to_ascii_lowercase())
            .then_with(|| left.project_id.as_str().cmp(right.project_id.as_str())));
        Ok(projects)
    }

    pub fn create(&self, name: String) -> Result<Project, HistoryError> {
        let project = Project {
            project_id: SessionId::parse(uuid::Uuid::new_v4().to_string())?,
            name: project_name(&name)?.to_owned(),
        };
        self.write_new(&project, &[], false)?;
        Ok(project)
    }

    pub fn rename(&self, id: &SessionId, name: String) -> Result<(), HistoryError> {
        rename_project(&open_project(&self.existing_path(id)?, true)?, id, name)
    }

    pub fn delete(&self, id: &SessionId) -> Result<(), HistoryError> {
        std::fs::remove_file(self.existing_path(id)?).map_err(unavailable)
    }

    pub fn sessions(&self, connection: &Connection, id: &SessionId, limit: u32) -> Result<Vec<SessionSummary>, HistoryError> {
        with_project(connection, "projects", Some(&self.existing_path(id)?), || list_sessions(connection, limit, Some(id)))
    }

    fn owner(&self, id: &SessionId) -> Result<Option<PathBuf>, HistoryError> {
        let mut owner = None;
        for (_, path) in self.entries()? {
            let found = open_project(&path, false)?.query_row(
                "SELECT EXISTS(SELECT 1 FROM agent_project_sessions WHERE session_id = ?1)", [id.as_str()], |row| row.get::<_, bool>(0),
            ).map_err(unavailable)?;
            if found && owner.replace(path).is_some() {
                return Err(HistoryError::Unavailable);
            }
        }
        Ok(owner)
    }

    pub fn update_session(&self, connection: &Connection, id: &SessionId, update: SessionUpdate) -> Result<(), HistoryError> {
        let SessionUpdate::Move { project_id } = update else { return update_session(connection, id, update) };
        let destination = project_id.map(SessionId::parse).transpose()?;
        let target_path = destination.as_ref().map(|project| self.existing_path(project)).transpose()?;
        let previous = self.owner(id)?;
        let exists = connection.query_row("SELECT 1 FROM agent_sessions WHERE session_id = ?1", [id.as_str()], |row| row.get::<_, i64>(0))
            .optional().map_err(unavailable)?.is_some();
        if !exists { return Err(HistoryError::SessionNotFound); }
        if previous == target_path { return Ok(()); }
        with_project(connection, "old_project", previous.as_deref(), || {
            with_project(connection, "new_project", target_path.as_deref(), || {
                let transaction = connection.unchecked_transaction().map_err(unavailable)?;
                if previous.is_some() {
                    transaction.execute("DELETE FROM old_project.agent_project_sessions WHERE session_id = ?1", [id.as_str()]).map_err(unavailable)?;
                }
                if let Some(project) = destination {
                    changed(transaction.execute("INSERT INTO new_project.agent_project_sessions
                        SELECT ?1, project_id FROM new_project.agent_projects WHERE project_id = ?2", params![id.as_str(), project.as_str()]))?;
                }
                transaction.commit().map_err(unavailable)
            })
        })
    }

    pub fn delete_session(&self, connection: &Connection, id: &SessionId) -> Result<(), HistoryError> {
        let owner = self.owner(id)?;
        if let Some(path) = owner {
            with_project(connection, "projects", Some(&path), || delete_session(connection, id))
        } else {
            changed(connection.execute("DELETE FROM agent_sessions WHERE session_id = ?1", [id.as_str()]))
        }
    }
}

fn unavailable<Error>(_: Error) -> HistoryError {
    HistoryError::Unavailable
}

fn open_project(path: &Path, write: bool) -> Result<Connection, HistoryError> {
    let mode = if write { OpenFlags::SQLITE_OPEN_READ_WRITE } else { OpenFlags::SQLITE_OPEN_READ_ONLY };
    Connection::open_with_flags(path, mode).map_err(unavailable)
}

fn with_project<Output>(connection: &Connection, alias: &str, path: Option<&Path>, action: impl FnOnce() -> Result<Output, HistoryError>) -> Result<Output, HistoryError> {
    let Some(path) = path else { return action() };
    let path = path.to_str().ok_or(HistoryError::Unavailable)?;
    connection.execute(&format!("ATTACH DATABASE ?1 AS {alias}"), [path]).map_err(unavailable)?;
    let result = action();
    connection.execute_batch(&format!("DETACH DATABASE {alias}")).map_err(unavailable)?;
    result
}

pub fn delete_session(connection: &Connection, id: &SessionId) -> Result<(), HistoryError> {
    let transaction = connection.unchecked_transaction().map_err(|_| HistoryError::Unavailable)?;
    transaction.execute("DELETE FROM agent_project_sessions WHERE session_id = ?1", [id.as_str()])
        .map_err(|_| HistoryError::Unavailable)?;
    changed(transaction.execute(
        "DELETE FROM agent_sessions WHERE session_id = ?1",
        [id.as_str()],
    ))?;
    transaction.commit().map_err(|_| HistoryError::Unavailable)
}

pub fn update_session(
    connection: &Connection,
    id: &SessionId,
    update: SessionUpdate,
) -> Result<(), HistoryError> {
    match update {
        SessionUpdate::Rename { name } => changed(connection.execute(
            "UPDATE agent_sessions SET title = ?2 WHERE session_id = ?1",
            params![id.as_str(), project_name(&name)?],
        )),
        SessionUpdate::Move { project_id } => {
            let exists = connection
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM agent_sessions WHERE session_id = ?1)",
                    [id.as_str()],
                    |row| row.get::<_, bool>(0),
                )
                .map_err(|_| HistoryError::Unavailable)?;
            if !exists {
                return Err(HistoryError::SessionNotFound);
            }
            if let Some(project_id) = project_id {
                let project_id = SessionId::parse(project_id)?;
                changed(connection.execute(
                    "INSERT INTO agent_project_sessions (session_id, project_id)
                     SELECT ?1, project_id FROM agent_projects WHERE project_id = ?2
                     ON CONFLICT(session_id) DO UPDATE SET project_id = excluded.project_id",
                    params![id.as_str(), project_id.as_str()],
                ))
            } else {
                connection
                    .execute(
                        "DELETE FROM agent_project_sessions WHERE session_id = ?1",
                        [id.as_str()],
                    )
                    .map(|_| ())
                    .map_err(|_| HistoryError::Unavailable)
            }
        }
    }
}

pub fn list_projects(connection: &Connection) -> Result<Vec<Project>, HistoryError> {
    let mut statement = connection
        .prepare(
            "SELECT project_id, name FROM agent_projects ORDER BY name COLLATE NOCASE, project_id",
        )
        .map_err(|_| HistoryError::Unavailable)?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|_| HistoryError::Unavailable)?;
    rows.map(|row| {
        let (id, name) = row.map_err(|_| HistoryError::Unavailable)?;
        Ok(Project {
            project_id: SessionId::parse(id)?,
            name,
        })
    })
    .collect()
}

pub fn create_project(connection: &Connection, name: String) -> Result<Project, HistoryError> {
    let name = project_name(&name)?.to_owned();
    let project_id = SessionId::parse(uuid::Uuid::new_v4().to_string())?;
    changed(connection.execute(
        "INSERT INTO agent_projects (project_id, name) VALUES (?1, ?2)",
        params![project_id.as_str(), name],
    ))?;
    Ok(Project { project_id, name })
}

pub fn rename_project(
    connection: &Connection,
    id: &SessionId,
    name: String,
) -> Result<(), HistoryError> {
    changed(connection.execute(
        "UPDATE agent_projects SET name = ?2 WHERE project_id = ?1",
        params![id.as_str(), project_name(&name)?],
    ))
}

pub fn delete_project(connection: &Connection, id: &SessionId) -> Result<(), HistoryError> {
    changed(connection.execute(
        "DELETE FROM agent_projects WHERE project_id = ?1",
        [id.as_str()],
    ))
}

pub fn list_sessions(
    connection: &Connection,
    limit: u32,
    project: Option<&SessionId>,
) -> Result<Vec<SessionSummary>, HistoryError> {
    if !(1..=200).contains(&limit) {
        return Err(HistoryError::Rejected);
    }
    if let Some(project) = project {
        let exists = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM agent_projects WHERE project_id = ?1)",
                [project.as_str()],
                |row| row.get::<_, bool>(0),
            )
            .map_err(|_| HistoryError::Unavailable)?;
        if !exists {
            return Err(HistoryError::SessionNotFound);
        }
    }
    let sql = if project.is_some() {
        "SELECT session_id, title, created_at_unix_ms, updated_at_unix_ms FROM agent_sessions
         WHERE session_id IN (SELECT session_id FROM agent_project_sessions WHERE project_id = ?2)
         ORDER BY updated_at_unix_ms DESC, session_id LIMIT ?1"
    } else {
        "SELECT session_id, title, created_at_unix_ms, updated_at_unix_ms FROM agent_sessions
         WHERE ?2 IS NULL ORDER BY updated_at_unix_ms DESC, session_id LIMIT ?1"
    };
    let mut statement = connection.prepare(sql).map_err(unavailable)?;
    let rows = statement
        .query_map(params![limit, project.map(SessionId::as_str)], |row| {
            let created_at_unix_ms = row.get::<_, i64>(2)?;
            let updated_at_unix_ms = row.get::<_, i64>(3)?;
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                u64::try_from(created_at_unix_ms).map_err(|error| {
                    rusqlite::Error::FromSqlConversionFailure(
                        2,
                        rusqlite::types::Type::Integer,
                        Box::new(error),
                    )
                })?,
                u64::try_from(updated_at_unix_ms).map_err(|error| {
                    rusqlite::Error::FromSqlConversionFailure(
                        3,
                        rusqlite::types::Type::Integer,
                        Box::new(error),
                    )
                })?,
            ))
        })
        .map_err(|_| HistoryError::Unavailable)?;
    rows.map(|row| {
        let (id, title, created_at_unix_ms, updated_at_unix_ms) =
            row.map_err(|_| HistoryError::Unavailable)?;
        Ok(SessionSummary {
            session_id: SessionId::parse(id)?,
            title,
            created_at_unix_ms,
            updated_at_unix_ms,
        })
    })
    .collect()
}

fn changed(result: rusqlite::Result<usize>) -> Result<(), HistoryError> {
    match result.map_err(|_| HistoryError::Unavailable)? {
        0 => Err(HistoryError::SessionNotFound),
        _ => Ok(()),
    }
}

#[cfg(test)] // iws-agent exercise bounded project-history storage behavior 2026-12-08-10-25
mod tests { // iws-agent isolate project directory scan regressions 2026-12-08-10-25
    use super::{HistoryError, ProjectFiles}; // iws-agent test the public project-file collection through its owner module 2026-12-08-10-25

    #[test] // iws-agent verify project scans accept the exact entry ceiling and reject overflow 2026-12-08-10-25
    fn project_directory_scan_rejects_raw_entry_overflow() { // iws-agent guard project scans against oversized directories 2026-12-08-10-25
        let directory = tempfile::tempdir().unwrap(); // iws-agent isolate raw entries in temporary storage 2026-12-08-10-25
        for index in 0..10_000 { // iws-agent populate the inclusive raw-entry scan boundary 2026-12-08-10-25
            std::fs::create_dir(directory.path().join(format!("unrelated-{index}"))).unwrap(); // iws-agent count unrelated entries as part of the scan budget 2026-12-08-10-25
        } // iws-agent finish exact-boundary directory setup 2026-12-08-10-25
        let projects = ProjectFiles::new(directory.path().to_path_buf()); // iws-agent use the project store on the isolated directory 2026-12-08-10-25
        assert!(projects.list().unwrap().is_empty()); // iws-agent preserve the inclusive exact raw-entry limit 2026-12-08-10-25
        std::fs::create_dir(directory.path().join("unrelated-overflow")).unwrap(); // iws-agent add one raw entry beyond the scan budget 2026-12-08-10-25
        assert_eq!( // iws-agent require over-limit project scans to fail closed 2026-12-08-10-25
            projects.list().unwrap_err(), // iws-agent inspect the bounded public list result 2026-12-08-10-25
            HistoryError::Unavailable // iws-agent retain the established storage failure type 2026-12-08-10-25
        ); // iws-agent finish overflow rejection assertion 2026-12-08-10-25
    } // iws-agent finish project directory scan regression 2026-12-08-10-25
} // iws-agent finish project history storage tests 2026-12-08-10-25
