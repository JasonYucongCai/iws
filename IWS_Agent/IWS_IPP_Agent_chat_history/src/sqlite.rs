use rusqlite::{Connection, params};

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
    let mut statement = connection.prepare(
        "SELECT session_id, title, created_at_unix_ms, updated_at_unix_ms FROM agent_sessions
         WHERE ?2 IS NULL OR session_id IN (SELECT session_id FROM agent_project_sessions WHERE project_id = ?2)
         ORDER BY updated_at_unix_ms DESC, session_id LIMIT ?1",
    ).map_err(|_| HistoryError::Unavailable)?;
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
