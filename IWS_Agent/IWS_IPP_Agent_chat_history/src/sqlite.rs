use std::path::{Path, PathBuf};
use std::time::Duration; // iws-agent bound waits for the shared project-file admission lock 2026-12-08-12-45

use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params}; // iws-agent serialize project-file admissions with an immediate SQLite transaction 2026-12-08-12-45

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
const PROJECT_LIMIT: usize = 10_000; // iws-agent share the supported project-count ceiling across storage modes 2026-12-08-13-15
const PROJECT_DIRECTORY_ENTRY_LIMIT: usize = PROJECT_LIMIT; // iws-agent cap raw project-history directory scans 2026-12-08-10-25

#[derive(Clone)]
pub struct ProjectFiles(PathBuf);

impl ProjectFiles {
    pub fn new(directory: PathBuf) -> Self {
        Self(directory)
    }

    fn path(&self, id: &SessionId) -> PathBuf {
        self.0.join(format!("project-{}.db", id.as_str()))
    }

    fn project_file_collection_lock_path(&self) -> Result<PathBuf, HistoryError> { // iws-agent derive one shared lock identity for canonical directory aliases 2026-12-08-13-01
        let directory = std::fs::canonicalize(&self.0).map_err(unavailable)?; // iws-agent normalize aliases before deriving the collection lock path 2026-12-08-13-01
        let mut lock_name = directory.file_name().ok_or(HistoryError::Unavailable)?.to_os_string(); // iws-agent retain native path bytes when naming the lock file 2026-12-08-13-01
        lock_name.push(".iws_project_files_lock.db"); // iws-agent keep lock metadata outside the scanned project directory 2026-12-08-13-01
        Ok(directory.parent().ok_or(HistoryError::Unavailable)?.join(lock_name)) // iws-agent place the stable collection lock beside its data directory 2026-12-08-13-01
    } // iws-agent finish canonical project-file lock path derivation 2026-12-08-13-01

    fn with_project_file_collection_lock<Output>( // iws-agent serialize create and import admission across store handles 2026-12-08-12-45
        &self, // iws-agent scope the lock to this project-file directory 2026-12-08-12-45
        operation: impl FnOnce() -> Result<Output, HistoryError>, // iws-agent run one bounded collection mutation under the lock 2026-12-08-12-45
    ) -> Result<Output, HistoryError> { // iws-agent report admission or storage errors without partial success 2026-12-08-12-45
        let lock_path = self.project_file_collection_lock_path()?; // iws-agent reuse the canonical sidecar path across independent store handles 2026-12-08-13-01
        let mut lock = Connection::open(lock_path).map_err(unavailable)?; // iws-agent use SQLite to coordinate independent processes and store handles 2026-12-08-12-45
        lock.busy_timeout(Duration::from_secs(5)).map_err(unavailable)?; // iws-agent bound contention waits for the collection lock 2026-12-08-12-45
        lock.execute_batch("CREATE TABLE IF NOT EXISTS project_file_collection_lock (singleton INTEGER PRIMARY KEY CHECK (singleton = 1));").map_err(unavailable)?; // iws-agent initialize a stable SQLite lock database outside project capacity 2026-12-08-12-45
        let transaction = lock.transaction_with_behavior(TransactionBehavior::Immediate).map_err(unavailable)?; // iws-agent acquire write admission before checking projected capacity 2026-12-08-12-45
        let output = operation()?; // iws-agent keep validation and publication within the same directory lock 2026-12-08-12-45
        drop(transaction); // iws-agent release other writers after the mutation completes 2026-12-08-12-45
        Ok(output) // iws-agent return only after successful locked publication 2026-12-08-12-45
    } // iws-agent finish project-file collection locking 2026-12-08-12-45

    fn ensure_directory_capacity(&self, additional_entries: usize) -> Result<(), HistoryError> { // iws-agent reserve raw directory slots before project-file publication 2026-12-08-12-45
        let maximum_existing_entries = PROJECT_DIRECTORY_ENTRY_LIMIT.checked_sub(additional_entries).ok_or(HistoryError::Unavailable)?; // iws-agent reject impossible projected raw-entry counts 2026-12-08-12-45
        for (entry_index, entry) in self.0.read_dir().map_err(unavailable)?.enumerate() { // iws-agent inspect at most the remaining bounded directory capacity 2026-12-08-12-45
            if entry_index >= maximum_existing_entries { // iws-agent reserve space for each file that the operation will add 2026-12-08-12-45
                return Err(HistoryError::Unavailable); // iws-agent reject before the projected directory becomes unreadable 2026-12-08-12-45
            } // iws-agent finish projected raw-entry boundary check 2026-12-08-12-45
            let _entry = entry.map_err(unavailable)?; // iws-agent count iterator failures within the same raw-entry budget 2026-12-08-12-45
        } // iws-agent finish bounded project-directory capacity scan 2026-12-08-12-45
        Ok(()) // iws-agent admit only capacity-safe project-file mutations 2026-12-08-12-45
    } // iws-agent finish project-directory capacity validation 2026-12-08-12-45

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
        let query_limit = project_row_limit()?; // iws-agent use the shared project ceiling during migration preflight 2026-12-08-13-15
        let projects = list_projects_with_limit(source, query_limit)?; // iws-agent cap source materialization before migrating per-project files 2026-12-08-12-45
        if projects.len() > PROJECT_LIMIT { // iws-agent reject oversized source collections before any destination publication 2026-12-08-13-15
            return Err(HistoryError::Unavailable); // iws-agent preserve the shared and file-store project ceiling 2026-12-08-13-15
        } // iws-agent finish source project-count validation 2026-12-08-13-15
        validate_project_file_identities(&projects)?; // iws-agent reject filename aliases before project-history migration publication 2026-12-08-18-22
        self.with_project_file_collection_lock(|| { // iws-agent serialize projected capacity checks with concurrent project creation 2026-12-08-12-45
            let mut additional_files = 0usize; // iws-agent count only missing destinations in the bounded import set 2026-12-08-12-45
            for project in &projects { // iws-agent preflight all import destinations before publishing any file 2026-12-08-12-45
                match self.existing_path(&project.project_id) { // iws-agent distinguish existing files from absent destinations 2026-12-08-12-45
                    Ok(_) => {} // iws-agent avoid reserving directory capacity for an existing destination 2026-12-08-12-45
                    Err(HistoryError::SessionNotFound) => { // iws-agent reserve capacity only for a project file not yet present 2026-12-08-12-45
                        additional_files = additional_files.checked_add(1).ok_or(HistoryError::Unavailable)?; // iws-agent guard projected import capacity arithmetic 2026-12-08-12-45
                    } // iws-agent finish missing project destination accounting 2026-12-08-12-45
                    Err(error) => return Err(error), // iws-agent fail closed on invalid or inaccessible existing destinations 2026-12-08-12-45
                } // iws-agent finish project destination capacity preflight 2026-12-08-12-45
            } // iws-agent finish preflight of every imported project destination 2026-12-08-12-45
            self.ensure_directory_capacity(additional_files)?; // iws-agent reject projected raw-entry overflow before import publication 2026-12-08-12-45
            let source_has_sessions = source // iws-agent preserve project-only imports that omit the separate session table 2026-12-09-01-45
                .query_row( // iws-agent detect the source session table without reading persisted session rows 2026-12-09-01-45
                    "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name COLLATE NOCASE = 'agent_sessions')", // iws-agent match SQLite's case-insensitive table identifiers during source schema detection 2026-12-09-08-47
                    [], // iws-agent inspect only the main source schema catalog 2026-12-09-01-45
                    |row| row.get::<_, bool>(0), // iws-agent decode the scalar table-presence result 2026-12-09-01-45
                ) // iws-agent finish source session-table detection 2026-12-09-01-45
                .map_err(unavailable)?; // iws-agent fail closed when the source schema cannot be inspected 2026-12-09-01-45
            let membership_integrity_query = if source_has_sessions { // iws-agent validate session references when the source contains session history 2026-12-09-01-45
                "SELECT EXISTS(SELECT 1 FROM agent_project_sessions AS membership WHERE NOT EXISTS (SELECT 1 FROM agent_projects AS project WHERE project.project_id = membership.project_id) OR NOT EXISTS (SELECT 1 FROM agent_sessions AS session WHERE session.session_id = membership.session_id))" // iws-agent require imported memberships to reference an existing project and session 2026-12-09-01-45
            } else { // iws-agent retain project-only source compatibility when session rows are stored separately 2026-12-09-01-45
                "SELECT EXISTS(SELECT 1 FROM agent_project_sessions AS membership WHERE NOT EXISTS (SELECT 1 FROM agent_projects AS project WHERE project.project_id = membership.project_id))" // iws-agent still reject project orphans without depending on an absent session table 2026-12-09-01-45
            }; // iws-agent finish selecting the available source membership checks 2026-12-09-01-45
            let has_invalid_membership = source // iws-agent detect memberships whose available references would otherwise be omitted 2026-12-09-01-45
                .query_row( // iws-agent keep source-integrity detection scalar and allocation-free 2026-12-09-01-45
                    membership_integrity_query, // iws-agent inspect the complete source membership relation without a per-project parameter 2026-12-09-01-45
                    [], // iws-agent use the parameter-free referential-integrity predicate 2026-12-09-01-45
                    |row| row.get::<_, bool>(0), // iws-agent decode only the invalid-membership presence result 2026-12-09-01-45
                ) // iws-agent finish source membership reference validation 2026-12-09-01-45
                .map_err(unavailable)?; // iws-agent fail closed when legacy membership storage cannot be validated 2026-12-09-01-45
            if has_invalid_membership { // iws-agent reject source rows that cannot be represented in per-project files 2026-12-09-01-45
                return Err(HistoryError::Unavailable); // iws-agent prevent silent data omission and partial migration 2026-12-09-01-45
            } // iws-agent finish invalid membership rejection 2026-12-09-01-45
            let has_duplicate_memberships = source // iws-agent detect duplicate source identities before any destination publication 2026-12-09-07-20
                .query_row( // iws-agent keep malformed-membership detection scalar without materializing source rows 2026-12-09-07-20
                    "SELECT COUNT(*) != COUNT(DISTINCT session_id COLLATE BINARY) FROM agent_project_sessions", // iws-agent compare exact session identities and reject duplicate or null source rows 2026-12-09-07-20
                    [], // iws-agent inspect the complete source membership relation before project-level import 2026-12-09-07-20
                    |row| row.get::<_, bool>(0), // iws-agent decode only the duplicate-membership predicate 2026-12-09-07-20
                ) // iws-agent finish scalar source membership-identity validation 2026-12-09-07-20
                .map_err(unavailable)?; // iws-agent fail closed when source membership uniqueness cannot be verified 2026-12-09-07-20
            if has_duplicate_memberships { // iws-agent reject duplicate source rows that could fake idempotent set equality 2026-12-09-07-20
                return Err(HistoryError::Unavailable); // iws-agent preserve the storage-integrity error contract 2026-12-09-07-20
            } // iws-agent finish duplicate membership rejection 2026-12-09-07-20
            let mut query = source.prepare("SELECT membership.session_id FROM agent_project_sessions AS membership INNER JOIN agent_projects AS project ON project.project_id = membership.project_id").map_err(unavailable)?; // iws-agent scan memberships for imported projects before publishing any destination file 2026-12-08-16-20
            let sessions = query.query_map([], |row| row.get::<_, String>(0)).map_err(unavailable)?; // iws-agent keep the identity preflight incremental without collecting session rows 2026-12-08-16-20
            for session in sessions { // iws-agent validate each imported membership in the source query stream 2026-12-08-16-20
                SessionId::parse(session.map_err(unavailable)?)?; // iws-agent reject malformed persisted IDs before any project file is published 2026-12-08-16-20
            } // iws-agent finish streaming validation of every imported membership 2026-12-08-16-20
            for project in &projects { // iws-agent validate every existing destination before publishing missing project files 2026-12-08-18-22
                let path = match self.existing_path(&project.project_id) { // iws-agent resolve existing destination files after source identity preflight 2026-12-08-18-22
                    Ok(path) => path, // iws-agent retain the existing file for content compatibility checks 2026-12-08-18-22
                    Err(HistoryError::SessionNotFound) => continue, // iws-agent skip destinations already counted as missing 2026-12-08-18-22
                    Err(error) => return Err(error), // iws-agent preserve fail-closed handling for inaccessible destinations 2026-12-08-18-22
                }; // iws-agent finish destination-path preflight 2026-12-08-18-22
                let existing = open_project(&path, false)?; // iws-agent inspect existing project content without mutation 2026-12-08-18-22
                let mut query = source.prepare("SELECT session_id FROM agent_project_sessions WHERE project_id = ?1").map_err(unavailable)?; // iws-agent stream source membership for existing-destination validation 2026-12-08-18-22
                let sessions = query.query_map([project.project_id.as_str()], |row| row.get::<_, String>(0)) // iws-agent compare source membership without materializing a project-sized list 2026-12-08-18-22
                    .map_err(unavailable)? // iws-agent surface source-query setup failures before publication 2026-12-08-18-22
                    .map(|session| session.map_err(unavailable)); // iws-agent preserve typed source-row errors during preflight 2026-12-08-18-22
                validate_existing_project(&existing, project, sessions)?; // iws-agent reject conflicting persisted metadata or memberships before publication 2026-12-08-18-22
            } // iws-agent finish preflight of all existing destination contents 2026-12-08-18-22
            for project in projects { // iws-agent publish only after source and destination capacity preflight 2026-12-08-12-45
                let mut query = source.prepare("SELECT session_id FROM agent_project_sessions WHERE project_id = ?1").map_err(unavailable)?; // iws-agent preserve source session membership for each imported project 2026-12-08-12-45
                let sessions = query.query_map([project.project_id.as_str()], |row| row.get::<_, String>(0)) // iws-agent preserve the source membership query for each imported project 2026-12-08-14-18
                    .map_err(unavailable)? // iws-agent surface source-query setup failures during migration 2026-12-08-14-18
                    .map(|session| session.map_err(unavailable)); // iws-agent convert row errors as each membership is consumed 2026-12-08-15-17
                self.write_new(&project, sessions, true)?; // iws-agent validate and persist each membership incrementally 2026-12-08-15-17
            } // iws-agent finish capacity-checked project migration publication 2026-12-08-12-45
            Ok(()) // iws-agent report successful import after every project has been persisted 2026-12-08-12-45
        }) // iws-agent release the shared lock after capacity validation and import 2026-12-08-12-45
    }

    fn write_new( // iws-agent accept a streamed membership source for project persistence 2026-12-08-15-17
        &self, // iws-agent retain the project-file store as the persistence owner 2026-12-08-15-17
        project: &Project, // iws-agent preserve the validated project metadata input 2026-12-08-15-17
        sessions: impl IntoIterator<Item = Result<String, HistoryError>>, // iws-agent accept one fallible membership row at a time 2026-12-08-15-17
        importing: bool, // iws-agent preserve separate create and idempotent-import behavior 2026-12-08-15-17
    ) -> Result<(), HistoryError> { // iws-agent consume membership rows incrementally instead of retaining a project-sized Vec 2026-12-08-15-17
        let path = self.path(&project.project_id);
        if importing { // iws-agent preserve idempotent import checks while surfacing destination path errors 2026-12-08-18-22
            match self.existing_path(&project.project_id) { // iws-agent distinguish an absent destination from other storage failures 2026-12-08-18-22
                Ok(existing_path) => { // iws-agent validate an existing file before accepting the import 2026-12-08-18-22
                    let existing = open_project(&existing_path, false)?; // iws-agent keep existing project state read-only during migration 2026-12-08-18-22
                    return validate_existing_project(&existing, project, sessions); // iws-agent require metadata and streamed membership equality 2026-12-08-18-22
                } // iws-agent finish existing destination validation 2026-12-08-18-22
                Err(HistoryError::SessionNotFound) => {} // iws-agent allow the caller to stage a genuinely new project file 2026-12-08-18-22
                Err(error) => return Err(error), // iws-agent do not mask inaccessible or malformed destination paths 2026-12-08-18-22
            } // iws-agent finish import destination classification 2026-12-08-18-22
        }
        let temporary = tempfile::NamedTempFile::new_in(&self.0).map_err(unavailable)?;
        let mut database = open_project(temporary.path(), true)?;
        let transaction = database.transaction().map_err(unavailable)?;
        transaction.execute_batch(PROJECT_FILE_SCHEMA).map_err(unavailable)?;
        transaction.execute("INSERT INTO agent_projects VALUES (?1, ?2)", params![project.project_id.as_str(), project.name]).map_err(unavailable)?;
        for session in sessions { // iws-agent insert imported membership rows incrementally inside the private temporary transaction 2026-12-08-15-17
            let session = session?; // iws-agent stop a staged project import on its first source-row error 2026-12-08-15-17
            SessionId::parse(session.clone())?; // iws-agent validate each persisted session identity before writing it 2026-12-08-15-17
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
        self.with_project_file_collection_lock(|| { // iws-agent serialize project creation across independent stores 2026-12-08-12-45
            self.ensure_directory_capacity(1)?; // iws-agent reserve the resulting raw project-file directory entry 2026-12-08-12-45
            self.write_new(&project, std::iter::empty::<Result<String, HistoryError>>(), false)?; // iws-agent create a project with no initial membership stream 2026-12-08-15-17
            Ok(project) // iws-agent return the created project after bounded publication 2026-12-08-12-45
        }) // iws-agent finish the lock-scoped project creation 2026-12-08-12-45
    }

    pub fn rename(&self, id: &SessionId, name: String) -> Result<(), HistoryError> {
        let _existing = self.existing_path(id)?; // iws-agent preserve missing-project errors before acquiring the collection lock 2026-12-08-17-21
        self.with_project_file_collection_lock(|| { // iws-agent serialize project metadata writes with other collection mutations 2026-12-08-17-21
            let path = self.existing_path(id)?; // iws-agent revalidate the destination after serialized admission 2026-12-12-09-01
            let mut database = open_project(&path, true)?; // iws-agent update only the canonical project database 2026-12-12-09-01
            let transaction = database.transaction_with_behavior(TransactionBehavior::Immediate).map_err(unavailable)?; // iws-agent serialize metadata validation with the rename mutation 2026-12-12-09-01
            let has_exact_project_metadata = project_metadata_matches_id(&transaction, id)?; // iws-agent reuse exact filename-bound metadata validation before rename 2026-12-14-19-00
            if !has_exact_project_metadata { // iws-agent reject duplicate or filename-mismatched project rows 2026-12-12-09-01
                return Err(HistoryError::Unavailable); // iws-agent preserve malformed storage without applying a partial rename 2026-12-12-09-01
            } // iws-agent finish project metadata validation before the update 2026-12-12-09-01
            rename_project_with_valid_name(&transaction, id, project_name(&name)?)?; // iws-agent reuse unique-ID validation inside the existing file transaction 2026-12-18-12-50
            transaction.commit().map_err(unavailable) // iws-agent commit only after the single-row update succeeds 2026-12-12-09-01
        }) // iws-agent release the shared collection lock after project rename 2026-12-08-17-21
    }

    pub fn delete(&self, id: &SessionId) -> Result<(), HistoryError> {
        let _existing = self.existing_path(id)?; // iws-agent preserve missing-project errors before acquiring the collection lock 2026-12-08-17-21
        self.with_project_file_collection_lock(|| { // iws-agent serialize membership removal with project moves and session deletion 2026-12-08-17-21
            let path = self.existing_path(id)?; // iws-agent revalidate the canonical project file after serialized admission 2026-12-14-19-00
            let database = open_project(&path, false)?; // iws-agent inspect the file's stored identity before deleting it 2026-12-14-19-00
            if !project_metadata_matches_id(&database, id)? { // iws-agent preserve project history whose metadata conflicts with its filename 2026-12-14-19-00
                return Err(HistoryError::Unavailable); // iws-agent fail closed without removing a mismatched project file 2026-12-14-19-00
            } // iws-agent finish canonical project identity validation before deletion 2026-12-14-19-00
            drop(database); // iws-agent close SQLite before removing the project file on Windows 2026-12-14-19-00
            std::fs::remove_file(path).map_err(unavailable) // iws-agent remove only the validated project file 2026-12-14-19-00
        }) // iws-agent release the shared collection lock after project deletion 2026-12-08-17-21
    }

    pub fn sessions(&self, connection: &Connection, id: &SessionId, limit: u32) -> Result<Vec<SessionSummary>, HistoryError> {
        let path = self.existing_path(id)?; // iws-agent retain the validated project-file path for read validation 2026-12-08-22-55
        with_project(connection, "projects", Some(&path), || { // iws-agent check per-file ownership before exposing project sessions 2026-12-08-22-55
            let sessions = list_sessions(connection, limit, Some(id))?; // iws-agent preserve request-bound validation before inspecting persisted membership 2026-12-08-22-55
            let has_exact_project_metadata = connection // iws-agent require the attached file to contain only its filename-bound project 2026-12-09-05-28
                .query_row( // iws-agent validate project-file identity without materializing metadata rows 2026-12-09-05-28
                    "SELECT COUNT(*) = 1 AND MIN(project_id) = ?1 FROM projects.agent_projects", // iws-agent reject extra rows and mismatched filename identities 2026-12-09-05-28
                    [id.as_str()], // iws-agent bind the requested identity encoded by the canonical project filename 2026-12-09-05-28
                    |row| row.get::<_, bool>(0), // iws-agent read the scalar exact-identity result 2026-12-09-05-28
                ) // iws-agent finish project metadata validation 2026-12-09-05-28
                .map_err(unavailable)?; // iws-agent fail closed when project metadata cannot be inspected 2026-12-09-05-28
            if !has_exact_project_metadata { // iws-agent reject malformed project files before returning session summaries 2026-12-09-05-28
                return Err(HistoryError::Unavailable); // iws-agent preserve the storage-integrity error contract 2026-12-09-05-28
            } // iws-agent finish single-project metadata enforcement 2026-12-09-05-28
            let stored_name = connection.query_row( // iws-agent retrieve the name only after the project identity is exact 2026-12-09-06-34
                "SELECT name FROM projects.agent_projects WHERE project_id = ?1", // iws-agent read metadata from the attached project file 2026-12-09-06-34
                [id.as_str()], // iws-agent bind the requested filename identity 2026-12-09-06-34
                |row| row.get::<_, String>(0), // iws-agent decode only the validated project's name 2026-12-09-06-34
            ).map_err(unavailable)?; // iws-agent fail closed when project name metadata cannot be read 2026-12-09-06-34
            project_name(&stored_name).map_err(|_| HistoryError::Unavailable)?; // iws-agent apply the shared persisted-name contract before serving sessions 2026-12-09-06-34
            let has_invalid_membership = connection // iws-agent inspect ownership and session references through the attached project database 2026-12-09-01-45
                .query_row( // iws-agent detect a membership row assigned to a different project 2026-12-08-22-55
                    "SELECT EXISTS(SELECT 1 FROM projects.agent_project_sessions AS membership WHERE membership.project_id IS NOT ?1 OR NOT EXISTS (SELECT 1 FROM agent_sessions AS session WHERE session.session_id = membership.session_id))", // iws-agent reject wrong-owner and orphaned session rows before returning a project page 2026-12-09-01-45
                    [id.as_str()], // iws-agent bind the project identity encoded by the requested file name 2026-12-09-01-45
                    |row| row.get::<_, bool>(0), // iws-agent read the scalar corruption predicate without materializing memberships 2026-12-09-01-45
                ) // iws-agent finish the bounded project membership validation 2026-12-09-01-45
                .map_err(unavailable)?; // iws-agent report malformed project storage instead of silently omitting sessions 2026-12-09-01-45
            if has_invalid_membership { // iws-agent reject corrupt memberships before constructing a partial project result 2026-12-09-01-45
                return Err(HistoryError::Unavailable); // iws-agent preserve the storage-integrity error contract 2026-12-09-01-45
            } // iws-agent finish project membership integrity validation 2026-12-09-01-45
            Ok(sessions) // iws-agent expose bounded project sessions only after integrity validation 2026-12-09-01-45
        }) // iws-agent detach the project database after validated session listing 2026-12-08-22-55
    }

    fn owner(&self, id: &SessionId) -> Result<Option<PathBuf>, HistoryError> {
        let mut owner = None;
        for (project_id, path) in self.entries()? { // iws-agent retain the canonical project identity from the filename 2026-12-08-21-27
            let database = open_project(&path, false)?; // iws-agent inspect each candidate owner without mutating persisted history 2026-12-08-21-27
            let stored_project_id = database.query_row("SELECT project_id FROM agent_projects LIMIT 1", [], |row| row.get::<_, String>(0)).optional().map_err(unavailable)?; // iws-agent read the sole project identity expected inside this file 2026-12-08-21-27
            let has_extra_project = database.query_row("SELECT EXISTS(SELECT 1 FROM agent_projects LIMIT 1 OFFSET 1)", [], |row| row.get::<_, bool>(0)).map_err(unavailable)?; // iws-agent reject files whose metadata contains multiple project rows 2026-12-08-21-27
            if stored_project_id.as_deref() != Some(project_id.as_str()) || has_extra_project { // iws-agent require file metadata to match its canonical filename identity 2026-12-08-21-27
                return Err(HistoryError::Unavailable); // iws-agent fail closed instead of assigning ownership from a malformed project file 2026-12-08-21-27
            } // iws-agent finish project-file identity validation 2026-12-08-21-27
            let stored_name = database.query_row( // iws-agent read the name after canonical file identity succeeds 2026-12-09-06-34
                "SELECT name FROM agent_projects WHERE project_id = ?1", // iws-agent select the unique project row validated above 2026-12-09-06-34
                [project_id.as_str()], // iws-agent bind the canonical project identity from the filename 2026-12-09-06-34
                |row| row.get::<_, String>(0), // iws-agent decode the persisted project name 2026-12-09-06-34
            ).map_err(unavailable)?; // iws-agent report malformed metadata as unavailable 2026-12-09-06-34
            project_name(&stored_name).map_err(|_| HistoryError::Unavailable)?; // iws-agent apply the shared persisted-name contract before resolving ownership 2026-12-09-06-34
            let mut membership_statement = database // iws-agent bound owner lookup to the rows needed to detect ambiguous ownership 2026-12-12-06-10
                .prepare("SELECT project_id FROM agent_project_sessions WHERE session_id = ?1 LIMIT 2") // iws-agent inspect at most two matching memberships 2026-12-12-06-10
                .map_err(unavailable)?; // iws-agent fail closed when the owner query cannot be prepared 2026-12-12-06-10
            let mut memberships = membership_statement // iws-agent stream matching owner rows without materializing the membership set 2026-12-12-06-10
                .query_map([id.as_str()], |row| row.get::<_, String>(0)) // iws-agent bind the requested session identity as query data 2026-12-12-06-10
                .map_err(unavailable)?; // iws-agent preserve storage errors while opening the membership query 2026-12-12-06-10
            let membership_project_id = memberships // iws-agent read the only owner row that can be accepted 2026-12-12-06-10
                .next() // iws-agent preserve the no-owner result when the query has no rows 2026-12-12-06-10
                .transpose() // iws-agent convert the optional row result without collecting matches 2026-12-12-06-10
                .map_err(unavailable)?; // iws-agent classify malformed first-row values as unavailable storage 2026-12-12-06-10
            if memberships.next().is_some() { // iws-agent detect a duplicate without reading or retaining later rows 2026-12-12-06-10
                return Err(HistoryError::Unavailable); // iws-agent reject ambiguous ownership even when both rows name one project 2026-12-12-06-10
            } // iws-agent finish same-file duplicate membership rejection 2026-12-12-06-10
            if let Some(membership_project_id) = membership_project_id { // iws-agent validate every matching membership before returning an owner 2026-12-08-21-27
                if membership_project_id != project_id.as_str() { // iws-agent reject a session row assigned to a different project 2026-12-08-21-27
                    return Err(HistoryError::Unavailable); // iws-agent preserve the established fail-closed storage behavior 2026-12-08-21-27
                } // iws-agent finish membership project identity validation 2026-12-08-21-27
                if owner.replace(path).is_some() { // iws-agent reject a session that appears in more than one project file 2026-12-08-21-27
                    return Err(HistoryError::Unavailable); // iws-agent keep cross-project ownership conflicts unavailable 2026-12-08-21-27
                } // iws-agent finish unique session-owner detection 2026-12-08-21-27
            } // iws-agent finish candidate membership validation 2026-12-08-21-27
        }
        Ok(owner)
    }

    pub fn update_session(&self, connection: &Connection, id: &SessionId, update: SessionUpdate) -> Result<(), HistoryError> {
        let SessionUpdate::Move { project_id } = update else { return update_session(connection, id, update) };
        let destination = project_id.map(SessionId::parse).transpose()?;
        self.with_project_file_collection_lock(|| { // iws-agent serialize ownership reads and writes across independent project-store handles 2026-12-08-17-21
            let target_path = destination.as_ref().map(|project| self.existing_path(project)).transpose()?; // iws-agent resolve the requested destination inside serialized admission 2026-12-08-17-21
            let previous = self.owner(id)?; // iws-agent read the current owner only after competing collection mutations settle 2026-12-08-17-21
            let exists = connection.query_row("SELECT 1 FROM agent_sessions WHERE session_id = ?1", [id.as_str()], |row| row.get::<_, i64>(0)) // iws-agent look up the shared session row while ownership mutations are excluded 2026-12-08-17-21
                .optional().map_err(unavailable)?.is_some(); // iws-agent verify the session exists while ownership is stable 2026-12-08-17-21
            if !exists { return Err(HistoryError::SessionNotFound); } // iws-agent reject moves for sessions absent from shared history 2026-12-08-17-21
            if previous == target_path { return Ok(()); } // iws-agent preserve no-op moves without rewriting membership 2026-12-08-17-21
            with_project(connection, "old_project", previous.as_deref(), || { // iws-agent attach the current owner only after serialized admission 2026-12-08-17-21
                with_project(connection, "new_project", target_path.as_deref(), || { // iws-agent attach the destination within the same ownership critical section 2026-12-08-17-21
                    let transaction = connection.unchecked_transaction().map_err(unavailable)?; // iws-agent keep source and destination membership changes atomic 2026-12-08-17-21
                    if previous.is_some() { // iws-agent remove exactly the membership observed under the shared lock 2026-12-08-17-21
                        transaction.execute("DELETE FROM old_project.agent_project_sessions WHERE session_id = ?1", [id.as_str()]).map_err(unavailable)?; // iws-agent delete the session from its prior project file 2026-12-08-17-21
                    } // iws-agent finish prior project membership removal 2026-12-08-17-21
                    if let Some(project) = destination { // iws-agent add the session only to the requested project 2026-12-08-17-21
                        changed(transaction.execute( // iws-agent preserve destination validation and unique membership checks 2026-12-08-17-21
                            "INSERT INTO new_project.agent_project_sessions SELECT ?1, project_id FROM new_project.agent_projects WHERE project_id = ?2", // iws-agent resolve the requested destination project within SQLite 2026-12-08-17-21
                            params![id.as_str(), project.as_str()], // iws-agent bind session and project identities as values 2026-12-08-17-21
                        ))?; // iws-agent require exactly one destination project row 2026-12-08-17-21
                    } // iws-agent finish new project membership assignment 2026-12-08-17-21
                    transaction.commit().map_err(unavailable) // iws-agent commit the single-owner transition before releasing admission 2026-12-08-17-21
                }) // iws-agent detach destination and retain collection ownership until commit 2026-12-08-17-21
            }) // iws-agent detach prior owner and complete the serialized move 2026-12-08-17-21
        }) // iws-agent release shared project-file admission after ownership is consistent 2026-12-08-17-21
    }

    pub fn delete_session(&self, connection: &Connection, id: &SessionId) -> Result<(), HistoryError> {
        self.with_project_file_collection_lock(|| { // iws-agent serialize session deletion with moves and project-file removal 2026-12-08-17-21
            let owner = self.owner(id)?; // iws-agent resolve ownership after other collection mutations settle 2026-12-08-17-21
            if let Some(path) = owner { // iws-agent remove a project-owned session from its stable owner 2026-12-08-17-21
                with_project(connection, "projects", Some(&path), || delete_session(connection, id)) // iws-agent delete project membership and shared session state atomically 2026-12-08-17-21
            } else { // iws-agent preserve deletion for sessions without a project owner 2026-12-08-17-21
                changed(connection.execute("DELETE FROM agent_sessions WHERE session_id = ?1", [id.as_str()])) // iws-agent remove only the session row when no membership exists 2026-12-08-17-21
            } // iws-agent finish serialized session deletion routing 2026-12-08-17-21
        }) // iws-agent release shared project-file admission after deletion completes 2026-12-08-17-21
    }
}

fn validate_project_file_identities(projects: &[Project]) -> Result<(), HistoryError> { // iws-agent reject case aliases that cannot be represented portably as project filenames 2026-12-08-18-22
    let mut identities = std::collections::HashSet::with_capacity(projects.len()); // iws-agent bound identity tracking by the already-capped project collection 2026-12-08-18-22
    for project in projects { // iws-agent validate every imported project before destination publication 2026-12-08-18-22
        if !identities.insert(project.project_id.as_str().to_ascii_lowercase()) { // iws-agent detect IDs that alias on case-insensitive filesystems 2026-12-08-18-22
            return Err(HistoryError::Unavailable); // iws-agent fail closed before colliding files can be published 2026-12-08-18-22
        } // iws-agent finish per-project filename uniqueness check 2026-12-08-18-22
    } // iws-agent finish bounded identity validation 2026-12-08-18-22
    Ok(()) // iws-agent accept only uniquely representable project paths 2026-12-08-18-22
} // iws-agent finish project filename identity validation 2026-12-08-18-22

fn project_metadata_matches_id(connection: &Connection, project_id: &SessionId) -> Result<bool, HistoryError> { // iws-agent share the exact single-row identity check for project-file mutations 2026-12-14-19-00
    connection.query_row( // iws-agent inspect project metadata without materializing rows 2026-12-14-19-00
        "SELECT COUNT(*) = 1 AND MIN(project_id COLLATE BINARY) = ?1 COLLATE BINARY FROM agent_projects", // iws-agent require one stored project ID to exactly match the canonical filename 2026-12-14-19-00
        [project_id.as_str()], // iws-agent bind the expected project identity as query data 2026-12-14-19-00
        |row| row.get::<_, bool>(0), // iws-agent decode only the metadata-integrity predicate 2026-12-14-19-00
    ).map_err(unavailable) // iws-agent fail closed when project identity cannot be verified 2026-12-14-19-00
} // iws-agent finish shared project metadata identity validation 2026-12-14-19-00

fn validate_existing_project( // iws-agent share idempotent destination validation between preflight and publication 2026-12-08-18-22
    existing: &Connection, // iws-agent inspect the existing project file without changing it 2026-12-08-18-22
    project: &Project, // iws-agent compare the imported project metadata 2026-12-08-18-22
    sessions: impl IntoIterator<Item = Result<String, HistoryError>>, // iws-agent consume source memberships incrementally 2026-12-08-18-22
) -> Result<(), HistoryError> { // iws-agent reject inconsistent destinations without allocating a project-sized list 2026-12-08-18-22
    if list_projects(existing)? != [project.clone()] { // iws-agent require exact destination metadata before treating import as idempotent 2026-12-08-18-22
        return Err(HistoryError::Unavailable); // iws-agent preserve conflicting destination state 2026-12-08-18-22
    } // iws-agent finish existing project metadata validation 2026-12-08-18-22
    let existing_membership_count = existing.query_row("SELECT COUNT(*) FROM agent_project_sessions", [], |row| row.get::<_, i64>(0)).map_err(unavailable)?; // iws-agent compare membership cardinality without allocating a destination vector 2026-12-08-18-22
    let mut contains_session = existing.prepare("SELECT EXISTS(SELECT 1 FROM agent_project_sessions WHERE session_id = ?1 AND project_id = ?2)").map_err(unavailable)?; // iws-agent require a destination membership to reference its owning project 2026-12-08-20-25
    let mut imported_membership_count = 0i64; // iws-agent count consumed rows with constant additional memory 2026-12-08-18-22
    for session in sessions { // iws-agent validate and compare one source membership at a time 2026-12-08-18-22
        let session = session?; // iws-agent surface lazy source decoding failures during comparison 2026-12-08-18-22
        SessionId::parse(session.clone())?; // iws-agent reject persisted IDs that later history reads cannot represent 2026-12-08-18-22
        let exists = contains_session.query_row(params![session.as_str(), project.project_id.as_str()], |row| row.get::<_, bool>(0)).map_err(unavailable)?; // iws-agent compare both session and project identity without collecting source IDs 2026-12-08-20-25
        if !exists { // iws-agent detect a changed source membership before accepting an idempotent import 2026-12-08-18-22
            return Err(HistoryError::Unavailable); // iws-agent leave a conflicting published project untouched 2026-12-08-18-22
        } // iws-agent finish per-member destination match validation 2026-12-08-18-22
        imported_membership_count = imported_membership_count.checked_add(1).ok_or(HistoryError::Unavailable)?; // iws-agent reject count overflow without changing persisted state 2026-12-08-18-22
    } // iws-agent finish constant-memory idempotency comparison 2026-12-08-18-22
    if imported_membership_count == existing_membership_count { // iws-agent require source and destination membership cardinality to match 2026-12-08-18-22
        Ok(()) // iws-agent accept only an unchanged imported project 2026-12-08-18-22
    } else { // iws-agent reject source membership removals that were not present in the destination 2026-12-08-18-22
        Err(HistoryError::Unavailable) // iws-agent preserve the prior conflict result without materializing either set 2026-12-08-18-22
    } // iws-agent finish streamed membership-set comparison 2026-12-08-18-22
} // iws-agent finish existing project consistency validation 2026-12-08-18-22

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
    let mut projects = list_projects_with_limit(connection, project_row_limit()?)?; // iws-agent materialize at most one row beyond the shared project ceiling 2026-12-08-13-15
    if projects.len() > PROJECT_LIMIT { // iws-agent reject over-limit legacy collections instead of returning partial data 2026-12-08-13-15
        return Err(HistoryError::Unavailable); // iws-agent fail closed when shared project storage exceeds supported capacity 2026-12-08-13-15
    } // iws-agent finish shared project-list capacity check 2026-12-08-13-15
    validate_project_file_identities(&projects)?; // iws-agent reject duplicate or case-aliased identities before exposing shared project rows 2026-12-13-19-02
    projects.sort_by(|left, right| left.name.to_ascii_lowercase().cmp(&right.name.to_ascii_lowercase()) // iws-agent compare normalized project names 2026-12-08-13-15
        .then_with(|| left.project_id.as_str().cmp(right.project_id.as_str()))); // iws-agent preserve the established case-insensitive project ordering 2026-12-08-13-15
    Ok(projects) // iws-agent return only the complete bounded shared project collection 2026-12-08-13-15
} // iws-agent finish bounded shared project listing 2026-12-08-13-15

fn list_projects_with_limit(connection: &Connection, limit: i64) -> Result<Vec<Project>, HistoryError> { // iws-agent bound project materialization for lists and migrations 2026-12-08-13-15
    let mut statement = connection.prepare("SELECT project_id, name FROM agent_projects LIMIT ?1").map_err(unavailable)?; // iws-agent stop reading at the supplied row ceiling without sorting the full table 2026-12-08-13-15
    let rows = statement.query_map([limit], project_row).map_err(unavailable)?; // iws-agent bind the enforced materialization ceiling directly to SQLite 2026-12-08-13-15
    rows.map(|row| {
        let (id, name) = row.map_err(unavailable)?; // iws-agent validate every project row returned within the ceiling 2026-12-08-13-15
        let name = project_name(&name).map_err(|_| HistoryError::Unavailable)?.to_owned(); // iws-agent validate and normalize persisted project names before exposure or migration 2026-12-08-19-28
        Ok(Project {
            project_id: SessionId::parse(id)?,
            name,
        })
    })
    .collect()
}

fn project_row_limit() -> Result<i64, HistoryError> { // iws-agent use one extra row to distinguish an exact-cap collection from overflow 2026-12-08-13-15
    let limit = PROJECT_LIMIT.checked_add(1).ok_or(HistoryError::Unavailable)?; // iws-agent guard the overflow-detection row calculation 2026-12-08-13-15
    i64::try_from(limit).map_err(|_| HistoryError::Unavailable) // iws-agent keep SQLite's bound parameter within its integer range 2026-12-08-13-15
} // iws-agent finish project row-limit conversion 2026-12-08-13-15

fn project_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<(String, String)> { // iws-agent share typed project-row decoding between bounded and ordinary reads 2026-12-08-12-45
    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)) // iws-agent retain the existing project ID and name column types 2026-12-08-12-45
} // iws-agent finish shared project-row decoder 2026-12-08-12-45

pub fn create_project(connection: &Connection, name: String) -> Result<Project, HistoryError> {
    let name = project_name(&name)?.to_owned();
    let project_id = SessionId::parse(uuid::Uuid::new_v4().to_string())?;
    let last_project_offset = PROJECT_LIMIT.checked_sub(1).ok_or(HistoryError::Unavailable)?; // iws-agent admit new shared projects only below the inclusive capacity 2026-12-08-13-15
    let last_project_offset = i64::try_from(last_project_offset).map_err(|_| HistoryError::Unavailable)?; // iws-agent bind the count probe within SQLite's integer range 2026-12-08-13-15
    let inserted = connection.execute( // iws-agent enforce shared project capacity in the same atomic statement as creation 2026-12-08-13-15
        "INSERT INTO agent_projects (project_id, name) SELECT ?1, ?2 WHERE NOT EXISTS (SELECT 1 FROM agent_projects LIMIT 1 OFFSET ?3)", // iws-agent probe only as far as the existing project ceiling before insertion 2026-12-08-13-15
        params![project_id.as_str(), name, last_project_offset], // iws-agent serialize concurrent admissions through SQLite's single-statement write lock 2026-12-08-13-15
    ).map_err(unavailable)?; // iws-agent surface database errors rather than treating them as capacity outcomes 2026-12-08-13-15
    if inserted != 1 { // iws-agent distinguish a full project collection from successful creation 2026-12-08-13-15
        return Err(HistoryError::Unavailable); // iws-agent reject capacity overflow without mutating persisted projects 2026-12-08-13-15
    } // iws-agent finish atomic shared project admission 2026-12-08-13-15
    Ok(Project { project_id, name })
}

pub fn rename_project(
    connection: &Connection,
    id: &SessionId,
    name: String,
) -> Result<(), HistoryError> {
    let name = project_name(&name)?; // iws-agent validate the requested label before opening a mutation transaction 2026-12-18-12-50
    let transaction = connection.unchecked_transaction().map_err(unavailable)?; // iws-agent keep identity validation and rename in one SQLite transaction 2026-12-18-12-50
    rename_project_with_valid_name(&transaction, id, name)?; // iws-agent reject missing or ambiguous legacy identities before commit 2026-12-18-12-50
    transaction.commit().map_err(unavailable) // iws-agent publish a rename only after identity and mutation both succeed 2026-12-18-12-50
}

fn rename_project_with_valid_name( // iws-agent share identity-checked rename logic between shared and file-backed transactions 2026-12-18-12-50
    connection: &Connection, // iws-agent accept either the shared connection or its active file transaction 2026-12-18-12-50
    id: &SessionId, // iws-agent bind the one project identity selected by the caller 2026-12-18-12-50
    name: &str, // iws-agent receive a name already validated by the relevant public path 2026-12-18-12-50
) -> Result<(), HistoryError> { // iws-agent return only after a unique identity has been updated 2026-12-18-12-50
    validate_unique_project_identity(connection, id)?; // iws-agent share the exact-ID and alias guard with every project mutation 2026-12-19-05-10
    changed(connection.execute( // iws-agent retain the existing changed-row error mapping 2026-12-19-05-10
        "UPDATE agent_projects SET name = ?2 WHERE project_id = ?1", // iws-agent update only the unique requested project 2026-12-19-05-10
        params![id.as_str(), name], // iws-agent pass the validated label and bounded identity as parameters 2026-12-19-05-10
    )) // iws-agent surface update errors without committing a partial rename 2026-12-19-05-10
} // iws-agent finish shared and file-backed project rename validation 2026-12-18-12-50

fn validate_unique_project_identity( // iws-agent centralize fail-closed checks for ambiguous persisted project IDs 2026-12-19-05-10
    connection: &Connection, // iws-agent check either shared storage or a caller-owned project transaction 2026-12-19-05-10
    id: &SessionId, // iws-agent validate the exact requested project identity 2026-12-19-05-10
) -> Result<(), HistoryError> { // iws-agent distinguish absent projects from malformed identity state 2026-12-19-05-10
    let (identity_count, exact_identity) = connection.query_row( // iws-agent detect missing, duplicate, and case-aliased project IDs before mutation 2026-12-19-05-10
        "SELECT COUNT(*), COALESCE(MIN(project_id COLLATE BINARY) = ?1 COLLATE BINARY, FALSE) FROM agent_projects WHERE project_id = ?1 COLLATE NOCASE", // iws-agent require one exact ID with no ASCII-case alias 2026-12-19-05-10
        [id.as_str()], // iws-agent bind the requested ID without changing persisted identity 2026-12-19-05-10
        |row| Ok((row.get::<_, i64>(0)?, row.get::<_, bool>(1)?)), // iws-agent keep the identity check scalar and allocation-free 2026-12-19-05-10
    ).map_err(unavailable)?; // iws-agent fail closed when project identity cannot be checked 2026-12-19-05-10
    if identity_count == 0 { // iws-agent preserve the existing outcome for a missing project 2026-12-19-05-10
        return Err(HistoryError::SessionNotFound); // iws-agent distinguish absence from malformed persisted identity 2026-12-19-05-10
    } // iws-agent finish missing-project handling 2026-12-19-05-10
    if identity_count != 1 || !exact_identity { // iws-agent refuse to mutate ambiguous shared project records 2026-12-19-05-10
        return Err(HistoryError::Unavailable); // iws-agent preserve malformed legacy rows for recovery 2026-12-19-05-10
    } // iws-agent finish exact project identity validation 2026-12-19-05-10
    Ok(()) // iws-agent permit mutation only when the persisted identity is unique and exact 2026-12-19-05-10
} // iws-agent finish shared project identity preflight 2026-12-19-05-10

pub fn delete_project(connection: &Connection, id: &SessionId) -> Result<(), HistoryError> { // iws-agent reject ambiguous shared identities before destructive deletion 2026-12-19-05-10
    let transaction = connection.unchecked_transaction().map_err(unavailable)?; // iws-agent keep identity validation and deletion atomic 2026-12-19-05-10
    validate_unique_project_identity(&transaction, id)?; // iws-agent preserve malformed shared project rows before deletion 2026-12-19-05-10
    changed(transaction.execute( // iws-agent delete only the verified project row 2026-12-19-05-10
        "DELETE FROM agent_projects WHERE project_id = ?1", // iws-agent match only the exact persisted ID already validated above 2026-12-19-05-10
        [id.as_str()], // iws-agent bind the validated project ID as a SQL parameter 2026-12-19-05-10
    ))?; // iws-agent preserve the not-found outcome if no row was deleted 2026-12-19-05-10
    transaction.commit().map_err(unavailable) // iws-agent publish deletion only after unique identity validation 2026-12-19-05-10
} // iws-agent finish transaction-bound shared project deletion 2026-12-19-05-10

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
        let has_orphaned_membership = connection.query_row( // iws-agent preflight shared project memberships before returning a partial page 2026-12-09-10-13
            "SELECT EXISTS(SELECT 1 FROM agent_project_sessions AS membership WHERE membership.project_id = ?1 AND NOT EXISTS (SELECT 1 FROM agent_sessions AS session WHERE session.session_id = membership.session_id))", // iws-agent detect members that the bounded session query would omit 2026-12-09-10-13
            [project.as_str()], // iws-agent inspect only the requested project's memberships 2026-12-09-10-13
            |row| row.get::<_, bool>(0), // iws-agent keep corruption detection scalar and allocation-free 2026-12-09-10-13
        ).map_err(|_| HistoryError::Unavailable)?; // iws-agent fail closed when referential integrity cannot be checked 2026-12-09-10-13
        if has_orphaned_membership { // iws-agent avoid presenting a valid-looking partial project page 2026-12-09-10-13
            return Err(HistoryError::Unavailable); // iws-agent preserve the storage-integrity error contract 2026-12-09-10-13
        } // iws-agent finish shared-membership referential validation 2026-12-09-10-13
        let has_duplicate_memberships = connection // iws-agent reject duplicate legacy membership identities without materializing rows 2026-12-09-12-35
            .query_row( // iws-agent compare membership row and exact-identity counts in SQLite 2026-12-09-12-35
                "SELECT COUNT(*) != COUNT(DISTINCT session_id COLLATE BINARY) FROM agent_project_sessions WHERE project_id = ?1", // iws-agent detect duplicate or null membership identities for this project 2026-12-09-12-35
                [project.as_str()], // iws-agent inspect only the requested project's memberships 2026-12-09-12-35
                |row| row.get::<_, bool>(0), // iws-agent decode only the scalar uniqueness result 2026-12-09-12-35
            ) // iws-agent finish duplicate-membership validation 2026-12-09-12-35
            .map_err(|_| HistoryError::Unavailable)?; // iws-agent fail closed if uniqueness cannot be verified 2026-12-09-12-35
        if has_duplicate_memberships { // iws-agent prevent malformed membership sets from appearing valid 2026-12-09-12-35
            return Err(HistoryError::Unavailable); // iws-agent preserve the established storage-integrity error 2026-12-09-12-35
        } // iws-agent finish shared-membership uniqueness validation 2026-12-09-12-35
        let mut membership_statement = connection // iws-agent validate every stored identity before applying the page limit 2026-12-09-13-24
            .prepare("SELECT session_id FROM agent_project_sessions WHERE project_id = ?1") // iws-agent stream the requested project's complete membership set 2026-12-09-13-24
            .map_err(unavailable)?; // iws-agent fail closed when the membership query cannot be prepared 2026-12-09-13-24
        let membership_ids = membership_statement // iws-agent retain only the SQLite row iterator 2026-12-09-13-24
            .query_map([project.as_str()], |row| row.get::<_, String>(0)) // iws-agent decode one session identity at a time 2026-12-09-13-24
            .map_err(unavailable)?; // iws-agent preserve database failures as unavailable storage 2026-12-09-13-24
        for membership_id in membership_ids { // iws-agent include members that fall beyond the requested page 2026-12-09-13-24
            SessionId::parse(membership_id.map_err(unavailable)?) // iws-agent reuse the shared bounded session-ID contract 2026-12-09-13-24
                .map_err(|_| HistoryError::Unavailable)?; // iws-agent classify malformed persisted IDs as storage corruption 2026-12-09-13-24
        } // iws-agent finish streaming membership identity validation 2026-12-09-13-24
    }
    if has_invalid_session_summaries(connection, project)? { // iws-agent preflight persisted timestamp and title contracts before pagination 2026-12-17-17-46
        return Err(HistoryError::Unavailable); // iws-agent prevent malformed older summaries from being hidden by a valid page 2026-12-17-17-46
    } // iws-agent finish complete session-summary integrity preflight 2026-12-17-17-46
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
        if updated_at_unix_ms < created_at_unix_ms { // iws-agent reject persisted session summaries whose update predates creation 2026-12-13-14-33
            return Err(HistoryError::Unavailable); // iws-agent fail closed on backward session timestamps 2026-12-13-14-33
        } // iws-agent finish persisted session timestamp ordering check 2026-12-13-14-33
        let title = project_name(&title).map_err(|_| HistoryError::Unavailable)?.to_owned(); // iws-agent validate and normalize stored session titles before exposure 2026-12-13-03-26
        Ok(SessionSummary {
            session_id: SessionId::parse(id).map_err(|_| HistoryError::Unavailable)?, // iws-agent classify malformed stored IDs as unavailable history 2026-12-17-19-01
            title,
            created_at_unix_ms,
            updated_at_unix_ms,
        })
    })
    .collect()
}

fn has_invalid_session_summaries( // iws-agent validate persisted summary fields before page selection 2026-12-17-17-46
    connection: &Connection, // iws-agent inspect the session database without changing its state 2026-12-17-17-46
    project: Option<&SessionId>, // iws-agent restrict validation to the requested project's memberships when present 2026-12-17-17-46
) -> Result<bool, HistoryError> { // iws-agent fail closed when stored fields cannot form a valid summary 2026-12-17-17-46
    let sql = if project.is_some() { // iws-agent retain project-membership validation only for project-scoped reads 2026-12-17-17-46
        "SELECT session.session_id, session.created_at_unix_ms, session.updated_at_unix_ms, session.title FROM agent_sessions AS session WHERE session.session_id IN (SELECT session_id FROM agent_project_sessions WHERE project_id = ?1)" // iws-agent validate the complete persisted summary for the requested project 2026-12-17-19-01
    } else { // iws-agent keep global session reads independent of optional project tables 2026-12-17-17-46
        "SELECT session_id, created_at_unix_ms, updated_at_unix_ms, title FROM agent_sessions" // iws-agent include persisted identity without requiring project tables 2026-12-17-19-01
    }; // iws-agent select the query matching the requested list scope 2026-12-17-17-46
    let mut statement = connection.prepare(sql).map_err(unavailable)?; // iws-agent stream summary rows without materializing another session page 2026-12-17-17-46
    let summaries = match project { // iws-agent bind only the parameter required by the selected query 2026-12-17-17-46
        Some(project) => statement.query_map([project.as_str()], is_invalid_persisted_summary), // iws-agent validate the requested project without allocating Strings 2026-12-17-17-46
        None => statement.query_map([], is_invalid_persisted_summary), // iws-agent validate shared history without requiring membership tables 2026-12-17-17-46
    }.map_err(unavailable)?; // iws-agent fail closed when the summary scan cannot be started 2026-12-17-17-46
    for invalid in summaries { // iws-agent include rows hidden beyond the caller's pagination limit 2026-12-17-17-46
        if invalid.map_err(unavailable)? { // iws-agent stop at the first malformed persisted summary 2026-12-17-17-46
            return Ok(true); // iws-agent reject the complete result scope when any summary field is invalid 2026-12-17-17-46
        } // iws-agent finish one row's integrity result 2026-12-17-17-46
    } // iws-agent finish streaming validation of the requested summary scope 2026-12-17-17-46
    Ok(false) // iws-agent admit pagination only when every stored summary is valid 2026-12-17-17-46
} // iws-agent finish persisted session-summary preflight 2026-12-17-17-46

fn is_invalid_persisted_summary(row: &rusqlite::Row<'_>) -> rusqlite::Result<bool> { // iws-agent validate stored types and values without allocating a String 2026-12-17-17-46
    let session_id_is_valid = match row.get_ref(0)? { // iws-agent preserve the stored identity type for borrowed validation 2026-12-17-19-01
        rusqlite::types::ValueRef::Text(bytes) => std::str::from_utf8(bytes).map(SessionId::is_valid).unwrap_or(false), // iws-agent reuse the bounded ID contract without allocating a String 2026-12-17-19-01
        _ => false, // iws-agent reject non-text or invalid UTF-8 persisted identities 2026-12-17-19-01
    }; // iws-agent finish persisted session-ID validation 2026-12-17-19-01
    let timestamps_are_valid = match (row.get_ref(1)?, row.get_ref(2)?) { // iws-agent preserve SQLite storage types for both timestamps 2026-12-17-19-01
        (rusqlite::types::ValueRef::Integer(created), rusqlite::types::ValueRef::Integer(updated)) => created >= 0 && updated >= created, // iws-agent retain the nonnegative monotonic timestamp contract 2026-12-17-17-46
        _ => false, // iws-agent reject fractional, textual, and null timestamp storage 2026-12-17-17-46
    }; // iws-agent finish persisted timestamp validation 2026-12-17-17-46
    let title_is_valid = match row.get_ref(3)? { // iws-agent preserve the SQLite title value type 2026-12-17-19-01
        rusqlite::types::ValueRef::Text(bytes) => std::str::from_utf8(bytes) // iws-agent validate borrowed SQLite text without copying large fields 2026-12-17-17-46
            .map(|title| project_name(title).is_ok()) // iws-agent reuse the exact normalized title contract 2026-12-17-17-46
            .unwrap_or(false), // iws-agent reject stored text that is not valid UTF-8 2026-12-17-17-46
        _ => false, // iws-agent reject non-text title storage instead of silently coercing it 2026-12-17-17-46
    }; // iws-agent finish persisted title validation 2026-12-17-17-46
    Ok(!session_id_is_valid || !timestamps_are_valid || !title_is_valid) // iws-agent reject any row that cannot form a valid session summary 2026-12-17-19-01
} // iws-agent finish persisted session-summary row validation 2026-12-17-17-46

fn changed(result: rusqlite::Result<usize>) -> Result<(), HistoryError> {
    match result.map_err(|_| HistoryError::Unavailable)? {
        0 => Err(HistoryError::SessionNotFound),
        _ => Ok(()),
    }
}

#[cfg(test)] // iws-agent exercise bounded project-history storage behavior 2026-12-08-10-25
mod tests { // iws-agent isolate project directory scan regressions 2026-12-08-10-25
    use super::{create_project, list_projects, HistoryError, ProjectFiles, SessionId, SessionUpdate}; // iws-agent test shared and per-file project limits through their owner module 2026-12-08-17-21
    use rusqlite::Connection; // iws-agent build isolated source snapshots for project collection tests 2026-12-08-13-16
    use std::sync::{Arc, Barrier}; // iws-agent synchronize independent shared-project creation attempts 2026-12-08-13-16
    use std::time::Duration; // iws-agent bound SQLite contention in shared-project concurrency tests 2026-12-08-13-16

    #[test] // iws-agent reject ambiguous shared project identity before rename 2026-12-18-10-56
    fn shared_project_rename_rejects_duplicate_ids_without_mutation() { // iws-agent preserve malformed legacy project rows on rename 2026-12-18-10-56
        let connection = Connection::open_in_memory().unwrap(); // iws-agent isolate a legacy shared-project database 2026-12-18-10-56
        connection.execute_batch("CREATE TABLE agent_projects (project_id TEXT, name TEXT NOT NULL); INSERT INTO agent_projects VALUES ('project-one', 'One'), ('project-one', 'Duplicate');").unwrap(); // iws-agent permit duplicate IDs as in a malformed legacy schema 2026-12-18-10-56
        let project_id = SessionId::parse("project-one").unwrap(); // iws-agent request the duplicated shared project identity 2026-12-18-10-56
        let result = super::rename_project(&connection, &project_id, "Renamed".to_owned()); // iws-agent exercise the legacy shared-table mutation path 2026-12-18-10-56
        let mut statement = connection.prepare("SELECT name FROM agent_projects ORDER BY rowid").unwrap(); // iws-agent inspect every row without assuming a primary key 2026-12-18-10-56
        let names = statement.query_map([], |row| row.get::<_, String>(0)).unwrap().collect::<Result<Vec<_>, _>>().unwrap(); // iws-agent verify the malformed project rows remain unchanged 2026-12-18-10-56
        assert_eq!(result, Err(HistoryError::Unavailable)); // iws-agent fail closed instead of renaming every duplicate identity 2026-12-18-10-56
        assert_eq!(names, vec!["One".to_owned(), "Duplicate".to_owned()]); // iws-agent preserve all original names after rejected mutation 2026-12-18-10-56
    } // iws-agent finish duplicate shared-project rename regression 2026-12-18-10-56

    #[test] // iws-agent reject case-aliased shared project IDs before rename 2026-12-18-13-01
    fn shared_project_rename_rejects_case_alias_without_mutation() { // iws-agent keep legacy case-insensitive identities unambiguous 2026-12-18-13-01
        let connection = Connection::open_in_memory().unwrap(); // iws-agent isolate a case-aliased shared-project fixture 2026-12-18-13-01
        connection.execute_batch("CREATE TABLE agent_projects (project_id TEXT, name TEXT NOT NULL); INSERT INTO agent_projects VALUES ('project-one', 'One'), ('PROJECT-ONE', 'Alias');").unwrap(); // iws-agent store two binary IDs that alias under the shared ASCII identity rule 2026-12-18-13-01
        let project_id = SessionId::parse("project-one").unwrap(); // iws-agent request the canonical spelling of the aliased identity 2026-12-18-13-01
        let result = super::rename_project(&connection, &project_id, "Renamed".to_owned()); // iws-agent exercise the legacy shared-table rename boundary 2026-12-18-13-01
        let names = connection.prepare("SELECT name FROM agent_projects ORDER BY rowid").unwrap().query_map([], |row| row.get::<_, String>(0)).unwrap().collect::<Result<Vec<_>, _>>().unwrap(); // iws-agent verify neither case-alias row was changed 2026-12-18-13-01
        assert_eq!(result, Err(HistoryError::Unavailable)); // iws-agent fail closed instead of mutating an ambiguous identity 2026-12-18-13-01
        assert_eq!(names, vec!["One".to_owned(), "Alias".to_owned()]); // iws-agent preserve the original case-alias names for recovery 2026-12-18-13-01
    } // iws-agent finish case-aliased shared-project rename regression 2026-12-18-13-01

    #[test] // iws-agent preserve valid and missing shared-project rename outcomes 2026-12-18-10-56
    fn shared_project_rename_preserves_unique_and_missing_outcomes() { // iws-agent cover the supported legacy rename contract 2026-12-18-10-56
        let connection = Connection::open_in_memory().unwrap(); // iws-agent isolate valid shared-project metadata from persistent history 2026-12-18-10-56
        connection.execute_batch("CREATE TABLE agent_projects (project_id TEXT PRIMARY KEY, name TEXT NOT NULL); INSERT INTO agent_projects VALUES ('project-one', 'One');").unwrap(); // iws-agent create a valid single-row shared project 2026-12-18-10-56
        let project_id = SessionId::parse("project-one").unwrap(); // iws-agent address the existing project by its valid ID 2026-12-18-10-56
        super::rename_project(&connection, &project_id, "Renamed".to_owned()).unwrap(); // iws-agent retain successful rename behavior for a unique identity 2026-12-18-10-56
        let name = connection.query_row("SELECT name FROM agent_projects WHERE project_id = ?1", [project_id.as_str()], |row| row.get::<_, String>(0)).unwrap(); // iws-agent read the updated name through the normal key 2026-12-18-10-56
        assert_eq!(name, "Renamed"); // iws-agent verify the unique project was renamed 2026-12-18-10-56
        let missing_id = SessionId::parse("missing-project").unwrap(); // iws-agent address an absent but valid project identity 2026-12-18-10-56
        assert_eq!(super::rename_project(&connection, &missing_id, "Missing".to_owned()), Err(HistoryError::SessionNotFound)); // iws-agent preserve the existing not-found outcome 2026-12-18-10-56
    } // iws-agent finish shared-project rename compatibility regression 2026-12-18-10-56

    #[test] // iws-agent reject shared-project deletion when the legacy ID is duplicated 2026-12-19-05-02
    fn shared_project_delete_rejects_duplicate_ids_without_mutation() { // iws-agent preserve every row when deletion identity is ambiguous 2026-12-19-05-02
        let connection = Connection::open_in_memory().unwrap(); // iws-agent isolate a malformed shared project collection 2026-12-19-05-02
        connection.execute_batch("CREATE TABLE agent_projects (project_id TEXT, name TEXT NOT NULL); INSERT INTO agent_projects VALUES ('project-one', 'One'), ('project-one', 'Duplicate');").unwrap(); // iws-agent model a legacy table without an identity constraint 2026-12-19-05-02
        let project_id = SessionId::parse("project-one").unwrap(); // iws-agent address the duplicated project identity 2026-12-19-05-02
        let result = super::delete_project(&connection, &project_id); // iws-agent exercise shared-table deletion against duplicate rows 2026-12-19-05-02
        let mut statement = connection.prepare("SELECT name FROM agent_projects ORDER BY rowid").unwrap(); // iws-agent inspect rows without assuming a primary key 2026-12-19-05-02
        let names = statement.query_map([], |row| row.get::<_, String>(0)).unwrap().collect::<Result<Vec<_>, _>>().unwrap(); // iws-agent verify both original records remain available 2026-12-19-05-02
        assert_eq!(result, Err(HistoryError::Unavailable)); // iws-agent fail closed instead of deleting ambiguous project records 2026-12-19-05-02
        assert_eq!(names, vec!["One".to_owned(), "Duplicate".to_owned()]); // iws-agent preserve every malformed row for recovery 2026-12-19-05-02
    } // iws-agent finish duplicate shared-project deletion regression 2026-12-19-05-02

    #[test] // iws-agent reject shared-project deletion when the legacy ID has a case alias 2026-12-19-05-02
    fn shared_project_delete_rejects_case_alias_without_mutation() { // iws-agent preserve case-aliased project rows for recovery 2026-12-19-05-02
        let connection = Connection::open_in_memory().unwrap(); // iws-agent isolate a malformed case-aliased project collection 2026-12-19-05-02
        connection.execute_batch("CREATE TABLE agent_projects (project_id TEXT, name TEXT NOT NULL); INSERT INTO agent_projects VALUES ('project-one', 'One'), ('PROJECT-ONE', 'Alias');").unwrap(); // iws-agent model IDs that collide under the existing ASCII identity rule 2026-12-19-05-02
        let project_id = SessionId::parse("project-one").unwrap(); // iws-agent address one spelling of the ambiguous project identity 2026-12-19-05-02
        let result = super::delete_project(&connection, &project_id); // iws-agent exercise shared-table deletion against a case alias 2026-12-19-05-02
        let mut statement = connection.prepare("SELECT project_id, name FROM agent_projects ORDER BY rowid").unwrap(); // iws-agent inspect IDs and names without assuming a primary key 2026-12-19-05-02
        let rows = statement.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))).unwrap().collect::<Result<Vec<_>, _>>().unwrap(); // iws-agent verify neither binary identity was changed or removed 2026-12-19-05-02
        assert_eq!(result, Err(HistoryError::Unavailable)); // iws-agent reject a delete whose target aliases another project 2026-12-19-05-02
        assert_eq!(rows, vec![("project-one".to_owned(), "One".to_owned()), ("PROJECT-ONE".to_owned(), "Alias".to_owned())]); // iws-agent preserve both distinct stored rows exactly 2026-12-19-05-02
    } // iws-agent finish case-aliased shared-project deletion regression 2026-12-19-05-02

    #[test] // iws-agent preserve normal shared-project deletion and missing-project outcomes 2026-12-19-05-02
    fn shared_project_delete_preserves_unique_and_missing_outcomes() { // iws-agent keep valid deletion behavior while distinguishing absence 2026-12-19-05-02
        let connection = Connection::open_in_memory().unwrap(); // iws-agent isolate valid shared-project deletion behavior 2026-12-19-05-02
        connection.execute_batch("CREATE TABLE agent_projects (project_id TEXT PRIMARY KEY, name TEXT NOT NULL); INSERT INTO agent_projects VALUES ('project-one', 'One');").unwrap(); // iws-agent create one valid project with a unique identity 2026-12-19-05-02
        let project_id = SessionId::parse("project-one").unwrap(); // iws-agent address the valid project for deletion 2026-12-19-05-02
        super::delete_project(&connection, &project_id).unwrap(); // iws-agent retain successful deletion of one valid project 2026-12-19-05-02
        let remaining = connection.query_row("SELECT COUNT(*) FROM agent_projects", [], |row| row.get::<_, i64>(0)).unwrap(); // iws-agent confirm the valid row was removed 2026-12-19-05-02
        assert_eq!(remaining, 0); // iws-agent preserve the established successful-delete result 2026-12-19-05-02
        assert_eq!(super::delete_project(&connection, &project_id), Err(HistoryError::SessionNotFound)); // iws-agent preserve the existing not-found result for repeated deletion 2026-12-19-05-02
    } // iws-agent finish shared-project deletion compatibility regression 2026-12-19-05-02

    #[test] // iws-agent reject shared project pages that would hide orphan memberships 2026-12-09-10-13
    fn shared_project_sessions_reject_orphan_memberships() { // iws-agent cover the legacy shared-table read path 2026-12-09-10-13
        let connection = Connection::open_in_memory().unwrap(); // iws-agent isolate malformed legacy membership data 2026-12-09-10-13
        connection.execute_batch("PRAGMA foreign_keys = OFF; CREATE TABLE agent_sessions (session_id TEXT PRIMARY KEY, title TEXT NOT NULL, created_at_unix_ms INTEGER NOT NULL, updated_at_unix_ms INTEGER NOT NULL);").unwrap(); // iws-agent permit an orphan row in the compatibility fixture 2026-12-09-10-13
        connection.execute_batch(super::PROJECT_SCHEMA).unwrap(); // iws-agent create the production shared membership schema 2026-12-09-10-13
        connection.execute("INSERT INTO agent_sessions VALUES ('session-present', 'Present', 1, 1)", []).unwrap(); // iws-agent retain one resolvable membership for a partial-page regression 2026-12-09-10-13
        connection.execute("INSERT INTO agent_projects VALUES ('project-one', 'One')", []).unwrap(); // iws-agent provide the requested project identity 2026-12-09-10-13
        connection.execute_batch("INSERT INTO agent_project_sessions VALUES ('session-present', 'project-one'), ('session-orphan', 'project-one');").unwrap(); // iws-agent pair a valid member with an unresolvable legacy row 2026-12-09-10-13
        let project = SessionId::parse("project-one").unwrap(); // iws-agent use a valid project identifier for the read 2026-12-09-10-13
        assert_eq!(super::list_sessions(&connection, 20, Some(&project)).unwrap_err(), HistoryError::Unavailable); // iws-agent reject the whole page instead of returning a partial membership set 2026-12-09-10-13
    } // iws-agent finish shared-table orphan-membership regression 2026-12-09-10-13

    #[test] // iws-agent reject duplicate identities in legacy shared project reads 2026-12-09-12-35
    fn shared_project_sessions_reject_duplicate_memberships() { // iws-agent cover malformed legacy tables without uniqueness constraints 2026-12-09-12-35
        let connection = Connection::open_in_memory().unwrap(); // iws-agent isolate duplicate shared membership data 2026-12-09-12-35
        connection.execute_batch("CREATE TABLE agent_sessions (session_id TEXT PRIMARY KEY, title TEXT NOT NULL, created_at_unix_ms INTEGER NOT NULL, updated_at_unix_ms INTEGER NOT NULL); CREATE TABLE agent_projects (project_id TEXT PRIMARY KEY, name TEXT NOT NULL); CREATE TABLE agent_project_sessions (session_id TEXT NOT NULL, project_id TEXT NOT NULL);").unwrap(); // iws-agent model a legacy relation that permits duplicate rows 2026-12-09-12-35
        connection.execute("INSERT INTO agent_sessions VALUES ('session-one', 'One', 1, 1)", []).unwrap(); // iws-agent provide one resolvable session identity 2026-12-09-12-35
        connection.execute("INSERT INTO agent_projects VALUES ('project-one', 'One')", []).unwrap(); // iws-agent provide the requested project identity 2026-12-09-12-35
        connection.execute_batch("INSERT INTO agent_project_sessions VALUES ('session-one', 'project-one'), ('session-one', 'project-one');").unwrap(); // iws-agent make duplicate membership rows visible only to the integrity check 2026-12-09-12-35
        let project = SessionId::parse("project-one").unwrap(); // iws-agent use a valid project identifier for the read 2026-12-09-12-35
        assert_eq!(super::list_sessions(&connection, 20, Some(&project)).unwrap_err(), HistoryError::Unavailable); // iws-agent reject corrupt storage instead of silently treating duplicates as a valid set 2026-12-09-12-35
    } // iws-agent finish duplicate legacy-membership regression 2026-12-09-12-35

    #[test] // iws-agent reject invalid project membership IDs hidden beyond the page limit 2026-12-09-13-24
    fn shared_project_sessions_reject_invalid_ids_before_pagination() { // iws-agent preflight all project identities before returning a bounded page 2026-12-09-13-24
        let connection = Connection::open_in_memory().unwrap(); // iws-agent isolate malformed legacy session identities 2026-12-09-13-24
        connection.execute_batch("CREATE TABLE agent_sessions (session_id TEXT PRIMARY KEY, title TEXT NOT NULL, created_at_unix_ms INTEGER NOT NULL, updated_at_unix_ms INTEGER NOT NULL);").unwrap(); // iws-agent create a session table that permits path-like text identities 2026-12-09-13-24
        connection.execute_batch(super::PROJECT_SCHEMA).unwrap(); // iws-agent create project and membership tables with ordinary keys 2026-12-09-13-24
        connection.execute_batch("INSERT INTO agent_sessions VALUES ('session-new', 'Newest', 2, 2), ('bad/path', 'Older', 1, 1);").unwrap(); // iws-agent place an invalid older identity beyond the one-row page 2026-12-09-13-24
        connection.execute("INSERT INTO agent_projects VALUES ('project-one', 'One')", []).unwrap(); // iws-agent provide the valid requested project 2026-12-09-13-24
        connection.execute_batch("INSERT INTO agent_project_sessions VALUES ('session-new', 'project-one'), ('bad/path', 'project-one');").unwrap(); // iws-agent associate both visible and hidden identities with the project 2026-12-09-13-24
        let project = SessionId::parse("project-one").unwrap(); // iws-agent use a valid project ID for the bounded read 2026-12-09-13-24
        assert_eq!(super::list_sessions(&connection, 1, Some(&project)).unwrap_err(), HistoryError::Unavailable); // iws-agent reject malformed storage instead of returning a plausible page 2026-12-09-13-24
    } // iws-agent finish invalid shared-membership identity regression 2026-12-09-13-24

    #[test] // iws-agent reject invalid stored session titles before exposure 2026-12-13-03-26
    fn shared_session_list_rejects_malformed_persisted_titles() { // iws-agent align persisted session reads with the rename text contract 2026-12-13-03-26
        let invalid_titles = [" \t ".to_owned(), "Bad\nTitle".to_owned(), "x".repeat(101)]; // iws-agent cover blank, control-bearing, and over-limit stored titles 2026-12-13-03-26
        for (index, title) in invalid_titles.into_iter().enumerate() { // iws-agent test each malformed persisted label independently 2026-12-13-03-26
            let connection = Connection::open_in_memory().unwrap(); // iws-agent isolate one malformed title record 2026-12-13-03-26
            connection.execute_batch("CREATE TABLE agent_sessions (session_id TEXT PRIMARY KEY, title TEXT NOT NULL, created_at_unix_ms INTEGER NOT NULL, updated_at_unix_ms INTEGER NOT NULL);").unwrap(); // iws-agent create the shared session fields used by listing 2026-12-13-03-26
            connection.execute("INSERT INTO agent_sessions VALUES (?1, ?2, 1, 1)", rusqlite::params![format!("session-{index}"), title]).unwrap(); // iws-agent seed one malformed but structurally readable title 2026-12-13-03-26
            assert_eq!(super::list_sessions(&connection, 20, None).unwrap_err(), HistoryError::Unavailable); // iws-agent fail closed instead of returning invalid stored text 2026-12-13-03-26
        } // iws-agent finish malformed persisted-title boundary coverage 2026-12-13-03-26
    } // iws-agent finish shared session title preflight regression 2026-12-13-03-26

    #[test] // iws-agent normalize valid legacy session-title whitespace before exposure 2026-12-13-03-26
    fn shared_session_list_normalizes_persisted_titles() { // iws-agent preserve the same normalization used by session rename 2026-12-13-03-26
        let connection = Connection::open_in_memory().unwrap(); // iws-agent isolate a valid legacy title with surrounding whitespace 2026-12-13-03-26
        connection.execute_batch("CREATE TABLE agent_sessions (session_id TEXT PRIMARY KEY, title TEXT NOT NULL, created_at_unix_ms INTEGER NOT NULL, updated_at_unix_ms INTEGER NOT NULL);").unwrap(); // iws-agent create the shared session fields used by listing 2026-12-13-03-26
        connection.execute("INSERT INTO agent_sessions VALUES ('session-one', '  Existing title  ', 1, 1)", []).unwrap(); // iws-agent seed accepted text that the write path would already trim 2026-12-13-03-26
        let sessions = super::list_sessions(&connection, 20, None).unwrap(); // iws-agent read the bounded summary through the shared public path 2026-12-13-03-26
        assert_eq!(sessions[0].title, "Existing title"); // iws-agent keep legacy display values consistent with normalized writes 2026-12-13-03-26
    } // iws-agent finish persisted session-title normalization regression 2026-12-13-03-26

    #[test] // iws-agent reject persisted session summaries whose update predates creation 2026-12-13-14-33
    fn shared_session_list_rejects_backward_update_timestamps() { // iws-agent cover the shared session-summary read boundary 2026-12-13-14-33
        let connection = Connection::open_in_memory().unwrap(); // iws-agent isolate malformed session timestamps from persistent history 2026-12-13-14-33
        connection.execute_batch("CREATE TABLE agent_sessions (session_id TEXT PRIMARY KEY, title TEXT NOT NULL, created_at_unix_ms INTEGER NOT NULL, updated_at_unix_ms INTEGER NOT NULL);").unwrap(); // iws-agent create a minimal session table for list_sessions 2026-12-13-14-33
        connection.execute("INSERT INTO agent_sessions VALUES ('session-one', 'Session', 10, 9)", []).unwrap(); // iws-agent seed nonnegative timestamps with an impossible ordering 2026-12-13-14-33
        assert_eq!(super::list_sessions(&connection, 20, None).unwrap_err(), HistoryError::Unavailable); // iws-agent prevent malformed temporal metadata from reaching SessionSummary 2026-12-13-14-33
        connection.execute("UPDATE agent_sessions SET updated_at_unix_ms = created_at_unix_ms", []).unwrap(); // iws-agent move the fixture to the inclusive equal-time boundary 2026-12-13-14-33
        let sessions = super::list_sessions(&connection, 20, None).unwrap(); // iws-agent verify equal creation/update times remain valid 2026-12-13-14-33
        assert_eq!(sessions[0].created_at_unix_ms, sessions[0].updated_at_unix_ms); // iws-agent preserve the exact allowed timestamp boundary 2026-12-13-14-33
    } // iws-agent finish timestamp-order regression 2026-12-13-14-33

    #[test] // iws-agent reject malformed session timestamps hidden beyond a result page 2026-12-14-09-00
    fn session_lists_reject_hidden_invalid_timestamps() { // iws-agent cover shared and file-backed bounded listing 2026-12-14-09-00
        let invalid_cases = [ // iws-agent isolate each timestamp-contract violation from the other cases 2026-12-14-09-00
            ("backward", rusqlite::types::Value::Integer(10), rusqlite::types::Value::Integer(9)), // iws-agent reject update times earlier than creation 2026-12-14-09-00
            ("negative", rusqlite::types::Value::Integer(-1), rusqlite::types::Value::Integer(-1)), // iws-agent reject timestamps that cannot convert to u64 2026-12-14-09-00
            ("fractional", rusqlite::types::Value::Real(1.5), rusqlite::types::Value::Real(1.5)), // iws-agent reject non-integer timestamp storage 2026-12-14-09-00
        ]; // iws-agent finish invalid persisted timestamp cases 2026-12-14-09-00
        for (case, created_at, updated_at) in &invalid_cases { // iws-agent verify each malformed row is checked beyond the visible page 2026-12-14-09-00
            let connection = Connection::open_in_memory().unwrap(); // iws-agent isolate one legacy history boundary case 2026-12-14-09-00
            connection.execute_batch("CREATE TABLE agent_sessions (session_id TEXT PRIMARY KEY, title TEXT NOT NULL, created_at_unix_ms INTEGER NOT NULL, updated_at_unix_ms INTEGER NOT NULL);").unwrap(); // iws-agent create the session schema used by both listing paths 2026-12-14-09-00
            connection.execute("INSERT INTO agent_sessions VALUES ('session-new', 'Newest', 20, 20)", []).unwrap(); // iws-agent place a valid row at the head of the requested page 2026-12-14-09-00
            connection.execute("INSERT INTO agent_sessions VALUES (?1, ?2, ?3, ?4)", rusqlite::params![format!("session-{case}"), format!("Older {case}"), created_at.clone(), updated_at.clone()]).unwrap(); // iws-agent seed one malformed row below the valid page item 2026-12-14-09-00
            assert_eq!(super::list_sessions(&connection, 1, None).unwrap_err(), HistoryError::Unavailable); // iws-agent reject malformed global history instead of returning a plausible page 2026-12-14-09-00
            let directory = tempfile::tempdir().unwrap(); // iws-agent isolate per-project storage from real history files 2026-12-14-09-00
            let project_directory = directory.path().join("projects"); // iws-agent create a dedicated project-file collection root 2026-12-14-09-00
            std::fs::create_dir_all(&project_directory).unwrap(); // iws-agent prepare the temporary collection directory 2026-12-14-09-00
            let projects = ProjectFiles::new(project_directory); // iws-agent exercise the production file-backed listing adapter 2026-12-14-09-00
            let project = projects.create("Project".to_owned()).unwrap(); // iws-agent create one valid project without memberships 2026-12-14-09-00
            let project_file = Connection::open(projects.path(&project.project_id)).unwrap(); // iws-agent open the temporary membership database 2026-12-14-09-00
            let invalid_session_id = format!("session-{case}"); // iws-agent retain the malformed identity while seeding project membership 2026-12-14-09-00
            for session_id in ["session-new", invalid_session_id.as_str()] { // iws-agent include the visible row and its malformed older member 2026-12-14-09-00
                project_file.execute("INSERT INTO agent_project_sessions VALUES (?1, ?2)", rusqlite::params![session_id, project.project_id.as_str()]).unwrap(); // iws-agent bind each session to the generated project identity 2026-12-14-09-00
            } // iws-agent finish the project membership fixture 2026-12-14-09-00
            drop(project_file); // iws-agent close the membership database before attaching it for the read 2026-12-14-09-00
            assert_eq!(projects.sessions(&connection, &project.project_id, 1).unwrap_err(), HistoryError::Unavailable); // iws-agent reject malformed file-backed history before returning its newest page 2026-12-14-09-00
        } // iws-agent finish shared and per-project timestamp pagination coverage 2026-12-14-09-00
    } // iws-agent finish timestamp pre-pagination regression 2026-12-14-09-00

    #[test] // iws-agent reject malformed stored titles hidden beyond a session page 2026-12-17-17-46
    fn session_lists_reject_hidden_invalid_titles() { // iws-agent cover shared and file-backed title integrity before pagination 2026-12-17-17-46
        let invalid_titles = [" \t ".to_owned(), "Bad\nTitle".to_owned(), "x".repeat(101)]; // iws-agent cover blank, control-bearing, and over-limit hidden titles 2026-12-17-17-46
        for (index, title) in invalid_titles.into_iter().enumerate() { // iws-agent verify each title-contract violation independently 2026-12-17-17-46
            let connection = Connection::open_in_memory().unwrap(); // iws-agent isolate malformed legacy session text 2026-12-17-17-46
            connection.execute_batch("CREATE TABLE agent_sessions (session_id TEXT PRIMARY KEY, title TEXT NOT NULL, created_at_unix_ms INTEGER NOT NULL, updated_at_unix_ms INTEGER NOT NULL);").unwrap(); // iws-agent create the shared session schema used by both listing paths 2026-12-17-17-46
            let invalid_session_id = format!("session-invalid-title-{index}"); // iws-agent retain a valid identity for the hidden malformed row 2026-12-17-17-46
            connection.execute("INSERT INTO agent_sessions VALUES ('session-new', 'Newest', 2, 2)", []).unwrap(); // iws-agent place a valid row at the head of the one-row page 2026-12-17-17-46
            connection.execute("INSERT INTO agent_sessions VALUES (?1, ?2, 1, 1)", rusqlite::params![invalid_session_id, title]).unwrap(); // iws-agent place invalid title data behind the requested page 2026-12-17-17-46
            let directory = tempfile::tempdir().unwrap(); // iws-agent isolate project-file storage from persistent history 2026-12-17-17-46
            let project_directory = directory.path().join("projects"); // iws-agent create a dedicated file-backed project collection 2026-12-17-17-46
            std::fs::create_dir_all(&project_directory).unwrap(); // iws-agent prepare the temporary project-file directory 2026-12-17-17-46
            let projects = ProjectFiles::new(project_directory); // iws-agent exercise the production file-backed listing adapter 2026-12-17-17-46
            let project = projects.create("Project".to_owned()).unwrap(); // iws-agent create a valid project before attaching its memberships 2026-12-17-17-46
            let project_file = Connection::open(projects.path(&project.project_id)).unwrap(); // iws-agent add memberships to the project-local database 2026-12-17-17-46
            for session_id in ["session-new", invalid_session_id.as_str()] { // iws-agent include both the visible and malformed hidden sessions 2026-12-17-17-46
                project_file.execute("INSERT INTO agent_project_sessions VALUES (?1, ?2)", rusqlite::params![session_id, project.project_id.as_str()]).unwrap(); // iws-agent associate each session with the valid project 2026-12-17-17-46
            } // iws-agent finish project membership setup 2026-12-17-17-46
            drop(project_file); // iws-agent close the project database before the read adapter attaches it 2026-12-17-17-46
            let shared_result = super::list_sessions(&connection, 1, None); // iws-agent list the global page without exposing the malformed title 2026-12-17-17-46
            let project_result = projects.sessions(&connection, &project.project_id, 1); // iws-agent list the project page while its malformed title remains hidden 2026-12-17-17-46
            assert!(matches!(shared_result, Err(HistoryError::Unavailable))); // iws-agent reject malformed global history instead of returning a plausible page 2026-12-17-17-46
            assert!(matches!(project_result, Err(HistoryError::Unavailable))); // iws-agent reject malformed project history before returning its newest page 2026-12-17-17-46
        } // iws-agent finish the title-integrity pagination cases 2026-12-17-17-46
    } // iws-agent finish hidden persisted-title regression 2026-12-17-17-46

    #[test] // iws-agent reject malformed persisted session IDs before bounded listing 2026-12-17-19-01
    fn shared_session_list_rejects_malformed_persisted_ids() { // iws-agent check hidden IDs and persisted-error classification 2026-12-17-19-01
        for (case, invalid_updated_at) in [("hidden", 10), ("visible", 30)] { // iws-agent put invalid identity on either side of the one-row page 2026-12-17-19-01
            let connection = Connection::open_in_memory().unwrap(); // iws-agent isolate malformed legacy session identity 2026-12-17-19-01
            connection.execute_batch("CREATE TABLE agent_sessions (session_id TEXT PRIMARY KEY, title TEXT NOT NULL, created_at_unix_ms INTEGER NOT NULL, updated_at_unix_ms INTEGER NOT NULL);").unwrap(); // iws-agent create the shared session schema used by listing 2026-12-17-19-01
            connection.execute("INSERT INTO agent_sessions VALUES ('session-new', 'Newest', 20, 20)", []).unwrap(); // iws-agent seed one valid page result 2026-12-17-19-01
            connection.execute("INSERT INTO agent_sessions VALUES ('bad/path', 'Invalid ID', ?1, ?1)", [invalid_updated_at]).unwrap(); // iws-agent persist a path-bearing ID as malformed legacy state 2026-12-17-19-01
            let result = super::list_sessions(&connection, 1, None); // iws-agent exercise the global list with the invalid identity hidden or selected 2026-12-17-19-01
            assert_eq!(result.unwrap_err(), HistoryError::Unavailable, "{case} persisted ID"); // iws-agent classify malformed stored identity as unavailable 2026-12-17-19-01
        } // iws-agent finish hidden and visible persisted-ID cases 2026-12-17-19-01
    } // iws-agent finish malformed persisted session-ID regression 2026-12-17-19-01

    fn seed_shared_projects(connection: &Connection, count: usize) { // iws-agent prepare bounded and over-limit legacy project collections 2026-12-08-13-16
        connection.execute_batch("BEGIN IMMEDIATE").unwrap(); // iws-agent seed project rows in one deterministic transaction 2026-12-08-13-16
        for index in 0..count { // iws-agent populate the requested legacy project boundary 2026-12-08-13-16
            connection.execute("INSERT INTO agent_projects VALUES (?1, ?2)", rusqlite::params![format!("project-{index}"), format!("Project {index}")]).unwrap(); // iws-agent use valid IDs and names for shared-table fixtures 2026-12-08-13-16
        } // iws-agent finish project row seeding 2026-12-08-13-16
        connection.execute_batch("COMMIT").unwrap(); // iws-agent publish all fixture rows together 2026-12-08-13-16
    } // iws-agent finish shared-project test setup 2026-12-08-13-16

    #[test] // iws-agent reject legacy shared project lists above the file-backed collection ceiling 2026-12-08-13-16
    fn shared_project_list_rejects_collection_overflow() { // iws-agent prevent unbounded legacy project-list materialization 2026-12-08-13-16
        let connection = Connection::open_in_memory().unwrap(); // iws-agent keep the over-limit shared collection isolated 2026-12-08-13-16
        connection.execute_batch(super::PROJECT_SCHEMA).unwrap(); // iws-agent create the production shared project schema 2026-12-08-13-16
        seed_shared_projects(&connection, 10_001); // iws-agent exceed the supported project collection by one row 2026-12-08-13-16
        assert_eq!(list_projects(&connection).unwrap_err(), HistoryError::Unavailable); // iws-agent fail closed instead of returning an over-limit list 2026-12-08-13-16
    } // iws-agent finish shared project-list boundary regression 2026-12-08-13-16

    #[test] // iws-agent reject duplicate identities in shared project listings 2026-12-13-19-02
    fn shared_project_list_rejects_duplicate_project_identities() { // iws-agent cover exact duplicates and filesystem case aliases in legacy data 2026-12-13-19-02
        for [first_id, second_id] in [ // iws-agent exercise both identity collision forms independently 2026-12-13-19-02
            ["project-one", "project-one"], // iws-agent reproduce an exact duplicate without a legacy uniqueness constraint 2026-12-13-19-02
            ["project-one", "PROJECT-ONE"], // iws-agent reproduce a case alias that collides on case-insensitive filesystems 2026-12-13-19-02
        ] { // iws-agent finish the bounded duplicate identity cases 2026-12-13-19-02
            let connection = Connection::open_in_memory().unwrap(); // iws-agent isolate each malformed shared project collection 2026-12-13-19-02
            connection.execute_batch("CREATE TABLE agent_projects (project_id TEXT NOT NULL, name TEXT NOT NULL);").unwrap(); // iws-agent model a legacy table without the current primary-key constraint 2026-12-13-19-02
            for (project_id, name) in [(first_id, "First"), (second_id, "Second")] { // iws-agent persist both conflicting project rows 2026-12-13-19-02
                connection.execute("INSERT INTO agent_projects VALUES (?1, ?2)", [project_id, name]).unwrap(); // iws-agent bypass validated writes to reproduce malformed persisted state 2026-12-13-19-02
            } // iws-agent finish seeding one malformed project collection 2026-12-13-19-02
            assert_eq!(list_projects(&connection).unwrap_err(), HistoryError::Unavailable); // iws-agent prevent duplicate project identities from being exposed 2026-12-13-19-02
        } // iws-agent finish exact and case-insensitive duplicate regressions 2026-12-13-19-02
    } // iws-agent finish shared project identity integrity regression 2026-12-13-19-02

    #[test] // iws-agent enforce the same inclusive project ceiling for shared-table creation 2026-12-08-13-16
    fn shared_project_create_enforces_collection_limit() { // iws-agent prevent legacy shared tables from exceeding the list ceiling 2026-12-08-13-16
        let connection = Connection::open_in_memory().unwrap(); // iws-agent keep the exact-boundary collection isolated 2026-12-08-13-16
        connection.execute_batch(super::PROJECT_SCHEMA).unwrap(); // iws-agent create the production shared project schema 2026-12-08-13-16
        seed_shared_projects(&connection, 9_999); // iws-agent leave exactly one supported project slot available 2026-12-08-13-16
        create_project(&connection, "Last project".to_owned()).unwrap(); // iws-agent accept creation at the inclusive project ceiling 2026-12-08-13-16
        assert_eq!(list_projects(&connection).unwrap().len(), 10_000); // iws-agent preserve the exact supported project count 2026-12-08-13-16
        assert_eq!(create_project(&connection, "Overflow".to_owned()), Err(HistoryError::Unavailable)); // iws-agent reject a create that would exceed the list ceiling 2026-12-08-13-16
        assert_eq!(list_projects(&connection).unwrap().len(), 10_000); // iws-agent keep rejected creates from mutating shared project state 2026-12-08-13-16
    } // iws-agent finish shared project-create boundary regression 2026-12-08-13-16

    #[test] // iws-agent keep concurrent legacy project creates within the shared collection ceiling 2026-12-08-13-16
    fn concurrent_shared_project_creates_respect_collection_limit() { // iws-agent close the cross-connection project-count race 2026-12-08-13-16
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate the shared SQLite project database 2026-12-08-13-16
        let path = root.path().join("projects.db"); // iws-agent share one legacy database between independent connections 2026-12-08-13-16
        let connection = Connection::open(&path).unwrap(); // iws-agent initialize the shared project database 2026-12-08-13-16
        connection.execute_batch(super::PROJECT_SCHEMA).unwrap(); // iws-agent create the production shared project schema 2026-12-08-13-16
        seed_shared_projects(&connection, 9_999); // iws-agent leave one project slot for competing creates 2026-12-08-13-16
        drop(connection); // iws-agent ensure worker threads use independent SQLite connections 2026-12-08-13-16
        let barrier = Arc::new(Barrier::new(3)); // iws-agent start both writers from the same boundary 2026-12-08-13-16
        let writers = (0..2).map(|index| { // iws-agent launch two independent project creation requests 2026-12-08-13-16
            let path = path.clone(); // iws-agent give each writer the same database path 2026-12-08-13-16
            let barrier = Arc::clone(&barrier); // iws-agent synchronize both writers and the test thread 2026-12-08-13-16
            std::thread::spawn(move || { // iws-agent execute each create through its own SQLite connection 2026-12-08-13-16
                let connection = Connection::open(path).unwrap(); // iws-agent avoid sharing a connection between writer threads 2026-12-08-13-16
                connection.busy_timeout(Duration::from_secs(5)).unwrap(); // iws-agent allow serialized SQLite writers to finish within the test bound 2026-12-08-13-16
                barrier.wait(); // iws-agent release both create requests together 2026-12-08-13-16
                create_project(&connection, format!("Concurrent {index}")) // iws-agent exercise production shared-project admission 2026-12-08-13-16
            }) // iws-agent finish one independent create worker 2026-12-08-13-16
        }).collect::<Vec<_>>(); // iws-agent retain both creation results for exact-cap verification 2026-12-08-13-16
        barrier.wait(); // iws-agent release both writers after their connections are ready 2026-12-08-13-16
        let results = writers.into_iter().map(|writer| writer.join().unwrap()).collect::<Vec<_>>(); // iws-agent gather both concurrent admission results 2026-12-08-13-16
        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1); // iws-agent admit exactly one writer into the final slot 2026-12-08-13-16
        assert_eq!(results.iter().filter(|result| matches!(result, Err(HistoryError::Unavailable))).count(), 1); // iws-agent reject the competing writer with the storage-capacity error 2026-12-08-13-16
        let connection = Connection::open(path).unwrap(); // iws-agent verify the persisted total from a fresh connection 2026-12-08-13-16
        assert_eq!(list_projects(&connection).unwrap().len(), 10_000); // iws-agent prove concurrent creates do not cross the inclusive ceiling 2026-12-08-13-16
    } // iws-agent finish concurrent shared-project admission regression 2026-12-08-13-16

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

    #[test] // iws-agent verify project admission preserves the discovery capacity contract 2026-12-08-12-41
    fn project_file_admission_preserves_directory_capacity() { // iws-agent reject create/import overflow before the history directory becomes unreadable 2026-12-08-12-41
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate the project directory and its sibling lock database 2026-12-08-12-54
        let project_directory = root.path().join("projects"); // iws-agent keep admission lock metadata outside the scanned directory 2026-12-08-12-54
        std::fs::create_dir(&project_directory).unwrap(); // iws-agent create the project collection used by capacity checks 2026-12-08-12-54
        for index in 0..9_999 { // iws-agent leave exactly one raw entry available for a project database 2026-12-08-12-41
            std::fs::create_dir(project_directory.join(format!("unrelated-{index}"))).unwrap(); // iws-agent count unrelated entries against project capacity 2026-12-08-12-54
        } // iws-agent finish the projected-capacity fixture setup 2026-12-08-12-41
        let projects = ProjectFiles::new(project_directory); // iws-agent exercise the production per-file project store 2026-12-08-12-54
        let source = Connection::open_in_memory().unwrap(); // iws-agent create a temporary SQLite import source 2026-12-08-12-41
        source.execute_batch(super::PROJECT_FILE_SCHEMA).unwrap(); // iws-agent use the exact per-project table contract for imports 2026-12-08-12-41
        source.execute("INSERT INTO agent_projects VALUES ('source-one', 'One'), ('source-two', 'Two')", []).unwrap(); // iws-agent prepare two missing destination files over the remaining capacity 2026-12-08-12-41
        assert_eq!(projects.import(&source).unwrap_err(), HistoryError::Unavailable); // iws-agent reject an over-cap multi-file import before publishing a partial set 2026-12-08-12-41
        assert!(projects.list().unwrap().is_empty()); // iws-agent keep the collection readable after the rejected import 2026-12-08-12-41
        source.execute("DELETE FROM agent_projects WHERE project_id = 'source-two'", []).unwrap(); // iws-agent retain one source project for exact-cap import acceptance 2026-12-08-12-54
        projects.import(&source).unwrap(); // iws-agent allow import when the final file reaches the raw-entry ceiling exactly 2026-12-08-12-54
        let imported = projects.list().unwrap(); // iws-agent read the exact-cap imported collection 2026-12-08-12-54
        assert_eq!(imported.len(), 1); // iws-agent verify exactly one imported database was published 2026-12-08-12-54
        assert_eq!(imported[0].name, "One"); // iws-agent verify the admitted source project remains readable 2026-12-08-12-54
        assert_eq!(projects.create("over capacity".to_owned()).unwrap_err(), HistoryError::Unavailable); // iws-agent reject creation when the raw directory is already full 2026-12-08-12-54
        assert_eq!(projects.list().unwrap(), imported); // iws-agent preserve the imported project after capacity rejection 2026-12-08-12-54
        projects.delete(&projects.list().unwrap()[0].project_id).unwrap(); // iws-agent free one raw entry before testing create at the exact boundary 2026-12-08-12-54
        let created = projects.create("last project".to_owned()).unwrap(); // iws-agent accept creation when the result reaches the exact raw-entry limit 2026-12-08-12-54
        assert_eq!(projects.list().unwrap(), vec![created.clone()]); // iws-agent verify exact-cap creation remains discoverable 2026-12-08-12-54
        assert_eq!(projects.create("over capacity".to_owned()).unwrap_err(), HistoryError::Unavailable); // iws-agent reject a create that would exceed the scan limit 2026-12-08-12-54
        assert_eq!(projects.list().unwrap(), vec![created]); // iws-agent preserve the prior project after capacity rejection 2026-12-08-12-54
    } // iws-agent finish project file admission capacity regression 2026-12-08-12-54

    #[test] // iws-agent reject imported project sets larger than the per-file discovery ceiling 2026-12-08-12-50
    fn project_import_rejects_source_overflow_before_publication() { // iws-agent bound source materialization and avoid partial migration 2026-12-08-12-50
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate both the project directory and its sibling lock database 2026-12-08-12-50
        let project_directory = root.path().join("projects"); // iws-agent keep admission lock metadata outside the scanned directory 2026-12-08-12-50
        std::fs::create_dir(&project_directory).unwrap(); // iws-agent create the empty destination for oversized-source rejection 2026-12-08-12-50
        let projects = ProjectFiles::new(project_directory); // iws-agent exercise the production import admission path 2026-12-08-12-50
        let source = Connection::open_in_memory().unwrap(); // iws-agent prepare an isolated SQLite source with excess projects 2026-12-08-12-50
        source.execute_batch(super::PROJECT_FILE_SCHEMA).unwrap(); // iws-agent reuse the valid per-project storage schema 2026-12-08-12-50
        source.execute_batch("BEGIN IMMEDIATE").unwrap(); // iws-agent make the 10,001-row fixture efficient and deterministic 2026-12-08-12-50
        for index in 0..=10_000 { // iws-agent exceed the supported imported project count by one 2026-12-08-12-50
            source.execute("INSERT INTO agent_projects VALUES (?1, ?2)", rusqlite::params![format!("source-{index}"), format!("Project {index}")]).unwrap(); // iws-agent populate only valid source identities and names 2026-12-08-12-50
        } // iws-agent finish the oversized source fixture 2026-12-08-12-50
        source.execute_batch("COMMIT").unwrap(); // iws-agent publish all fixture rows before exercising import 2026-12-08-12-50
        assert_eq!(projects.import(&source).unwrap_err(), HistoryError::Unavailable); // iws-agent reject over-limit source collections before destination writes 2026-12-08-12-50
        assert!(projects.list().unwrap().is_empty()); // iws-agent verify source overflow leaves no partial project files 2026-12-08-12-50
    } // iws-agent finish bounded project-source import regression 2026-12-08-12-50

    #[test] // iws-agent reject malformed persisted session IDs before project-file migration 2026-12-08-14-18
    fn project_import_rejects_invalid_session_ids_before_publication() { // iws-agent avoid persisting membership IDs rejected by history reads 2026-12-08-14-18
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate project-file migration output 2026-12-08-14-18
        let project_directory = root.path().join("projects"); // iws-agent keep project files separate from the source database 2026-12-08-14-18
        std::fs::create_dir(&project_directory).unwrap(); // iws-agent create the destination directory 2026-12-08-14-18
        let projects = ProjectFiles::new(project_directory); // iws-agent exercise the production migration path 2026-12-08-14-18
        let source = Connection::open_in_memory().unwrap(); // iws-agent model an existing shared history database 2026-12-08-14-18
        source.execute_batch("CREATE TABLE agent_sessions (session_id TEXT PRIMARY KEY);").unwrap(); // iws-agent satisfy the source membership foreign key 2026-12-08-14-18
        source.execute_batch(super::PROJECT_SCHEMA).unwrap(); // iws-agent create the shared project and membership tables 2026-12-08-14-18
        source.execute("INSERT INTO agent_projects VALUES ('project-one', 'One'), ('project-two', 'Two')", []).unwrap(); // iws-agent place valid and invalid memberships in separate projects to detect partial migration 2026-12-08-16-20
        source.execute("INSERT INTO agent_sessions VALUES ('valid-session'), ('bad/path')", []).unwrap(); // iws-agent seed one valid and one malformed persisted identity 2026-12-08-16-20
        source.execute("INSERT INTO agent_project_sessions VALUES ('valid-session', 'project-one'), ('bad/path', 'project-two')", []).unwrap(); // iws-agent make a valid project precede an invalid project during migration 2026-12-08-16-20
        assert_eq!(projects.import(&source).unwrap_err(), HistoryError::InvalidSessionId); // iws-agent require migration to enforce the typed session-ID contract 2026-12-08-14-18
        assert!(projects.list().unwrap().is_empty()); // iws-agent prove a rejected membership does not publish a project file 2026-12-08-14-18
    } // iws-agent finish invalid persisted session-ID migration regression 2026-12-08-14-18

    #[test] // iws-agent reject orphaned source memberships before publishing project files 2026-12-09-00-43
    fn project_import_rejects_orphan_memberships_before_publication() { // iws-agent prevent migration from silently dropping memberships without a project 2026-12-09-00-43
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate project migration output 2026-12-09-00-43
        let project_directory = root.path().join("projects"); // iws-agent retain the private file-backed destination 2026-12-09-00-43
        std::fs::create_dir(&project_directory).unwrap(); // iws-agent create an empty project-file collection 2026-12-09-00-43
        let projects = ProjectFiles::new(project_directory); // iws-agent exercise the production project import path 2026-12-09-00-43
        let source = Connection::open_in_memory().unwrap(); // iws-agent isolate a legacy source with inconsistent membership data 2026-12-09-00-43
        source.execute_batch("CREATE TABLE agent_sessions (session_id TEXT PRIMARY KEY); PRAGMA foreign_keys = OFF;").unwrap(); // iws-agent allow construction of a persisted orphan membership fixture 2026-12-09-00-43
        source.execute_batch(super::PROJECT_SCHEMA).unwrap(); // iws-agent reuse the shared project-history schema 2026-12-09-00-43
        source.execute("INSERT INTO agent_projects VALUES ('project-one', 'One')", []).unwrap(); // iws-agent place a valid project before the orphan row 2026-12-09-00-43
        source.execute("INSERT INTO agent_sessions VALUES ('valid-session'), ('orphan-session')", []).unwrap(); // iws-agent keep both membership session identities valid 2026-12-09-00-43
        source.execute("INSERT INTO agent_project_sessions VALUES ('valid-session', 'project-one'), ('orphan-session', 'missing-project')", []).unwrap(); // iws-agent pair one valid membership with one missing-project reference 2026-12-09-00-43
        assert_eq!(projects.import(&source).unwrap_err(), HistoryError::Unavailable); // iws-agent fail closed instead of silently ignoring the orphan membership 2026-12-09-00-43
        assert!(projects.list().unwrap().is_empty()); // iws-agent prove preflight rejection publishes no partial project files 2026-12-09-00-43
    } // iws-agent finish orphan-membership migration regression 2026-12-09-00-43

    #[test] // iws-agent reject source memberships whose session rows are missing before publication 2026-12-09-01-45
    fn project_import_rejects_memberships_without_sessions_before_publication() { // iws-agent prevent migration from publishing memberships that history cannot resolve 2026-12-09-01-45
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate project migration output for the orphan-session case 2026-12-09-01-45
        let project_directory = root.path().join("projects"); // iws-agent retain the private file-backed destination 2026-12-09-01-45
        std::fs::create_dir(&project_directory).unwrap(); // iws-agent create an empty project-file collection 2026-12-09-01-45
        let projects = ProjectFiles::new(project_directory); // iws-agent exercise the production project import path 2026-12-09-01-45
        let source = Connection::open_in_memory().unwrap(); // iws-agent isolate a legacy source with an orphaned session membership 2026-12-09-01-45
        source.execute_batch("CREATE TABLE agent_sessions (session_id TEXT PRIMARY KEY); PRAGMA foreign_keys = OFF;").unwrap(); // iws-agent permit inconsistent legacy membership data in the fixture 2026-12-09-01-45
        source.execute_batch(super::PROJECT_SCHEMA).unwrap(); // iws-agent reuse the shared project-history schema 2026-12-09-01-45
        source.execute("INSERT INTO agent_projects VALUES ('project-one', 'One')", []).unwrap(); // iws-agent seed a valid project destination 2026-12-09-01-45
        source.execute("INSERT INTO agent_project_sessions VALUES ('orphan-session', 'project-one')", []).unwrap(); // iws-agent create a valid project membership with no session row 2026-12-09-01-45
        assert_eq!(projects.import(&source).unwrap_err(), HistoryError::Unavailable); // iws-agent reject unresolvable memberships before publishing project files 2026-12-09-01-45
        assert!(projects.list().unwrap().is_empty()); // iws-agent verify rejected migration left no partial destination 2026-12-09-01-45
    } // iws-agent finish orphan-session migration regression 2026-12-09-01-45

    #[test] // iws-agent detect mixed-case SQLite session table names during import 2026-12-09-08-47
    fn project_import_rejects_orphan_memberships_with_case_variant_session_table() { // iws-agent preserve orphan-session checks for valid case-insensitive SQLite identifiers 2026-12-09-08-47
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate project migration output for the case-variant schema 2026-12-09-08-47
        let project_directory = root.path().join("projects"); // iws-agent retain a private destination for rejected imports 2026-12-09-08-47
        std::fs::create_dir(&project_directory).unwrap(); // iws-agent create an empty project-file collection 2026-12-09-08-47
        let projects = ProjectFiles::new(project_directory); // iws-agent exercise the production project import path 2026-12-09-08-47
        let source = Connection::open_in_memory().unwrap(); // iws-agent isolate a source using a mixed-case session table name 2026-12-09-08-47
        source.execute_batch("CREATE TABLE Agent_Sessions (session_id TEXT PRIMARY KEY); PRAGMA foreign_keys = OFF;").unwrap(); // iws-agent model SQLite's case-insensitive table identity without enforcing fixture references 2026-12-09-08-47
        source.execute_batch(super::PROJECT_SCHEMA).unwrap(); // iws-agent create the shared membership schema against the case-variant table 2026-12-09-08-47
        source.execute("INSERT INTO agent_projects VALUES ('project-one', 'One')", []).unwrap(); // iws-agent provide the project referenced by the membership 2026-12-09-08-47
        source.execute("INSERT INTO agent_project_sessions VALUES ('orphan-session', 'project-one')", []).unwrap(); // iws-agent create a valid membership with no matching session row 2026-12-09-08-47
        assert_eq!(projects.import(&source).unwrap_err(), HistoryError::Unavailable); // iws-agent reject the orphan before publishing its project file 2026-12-09-08-47
        assert!(projects.list().unwrap().is_empty()); // iws-agent verify the failed import publishes no destination 2026-12-09-08-47
    } // iws-agent finish case-insensitive session table migration regression 2026-12-09-08-47

    #[test] // iws-agent reject per-file memberships that no longer resolve to session records 2026-12-09-01-45
    fn project_sessions_reject_memberships_without_session_rows() { // iws-agent prevent corrupt membership from being returned as a partial page 2026-12-09-01-45
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate project-file read validation 2026-12-09-01-45
        let project_directory = root.path().join("projects"); // iws-agent retain the project-file collection directory 2026-12-09-01-45
        std::fs::create_dir(&project_directory).unwrap(); // iws-agent create the directory before writing project membership 2026-12-09-01-45
        let projects = ProjectFiles::new(project_directory); // iws-agent exercise production per-file project reads 2026-12-09-01-45
        let project = super::Project { // iws-agent create one valid project with a mixed membership fixture 2026-12-09-01-45
            project_id: SessionId::parse("project-one").unwrap(), // iws-agent use a stable valid project identity 2026-12-09-01-45
            name: "One".to_owned(), // iws-agent retain valid project metadata 2026-12-09-01-45
        }; // iws-agent finish the project fixture 2026-12-09-01-45
        projects.write_new(&project, [Ok("session-present".to_owned()), Ok("session-orphan".to_owned())], false).unwrap(); // iws-agent persist one resolvable and one orphaned membership 2026-12-09-01-45
        let connection = Connection::open_in_memory().unwrap(); // iws-agent isolate shared session summaries from per-file memberships 2026-12-09-01-45
        connection.execute_batch("CREATE TABLE agent_sessions (session_id TEXT PRIMARY KEY, title TEXT NOT NULL, created_at_unix_ms INTEGER NOT NULL, updated_at_unix_ms INTEGER NOT NULL);").unwrap(); // iws-agent provide the session table used by project listing 2026-12-09-01-45
        connection.execute("INSERT INTO agent_sessions VALUES ('session-present', 'Present', 1, 1)", []).unwrap(); // iws-agent leave the second project member without a session record 2026-12-09-01-45
        assert_eq!( // iws-agent fail closed instead of returning the visible subset 2026-12-09-01-45
            projects.sessions(&connection, &project.project_id, 20).unwrap_err(), // iws-agent read through the production file-backed listing path 2026-12-09-01-45
            HistoryError::Unavailable // iws-agent preserve the storage-integrity error contract 2026-12-09-01-45
        ); // iws-agent finish the orphan-session read assertion 2026-12-09-01-45
    } // iws-agent finish file-backed orphan-session read regression 2026-12-09-01-45

    #[test] // iws-agent reject file-backed project files with extra metadata rows 2026-12-09-05-28
    fn project_sessions_reject_extra_project_metadata_rows() { // iws-agent prevent direct session reads from exposing malformed project files 2026-12-09-05-28
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate project-file read validation 2026-12-09-05-28
        let project_directory = root.path().join("projects"); // iws-agent retain the per-project collection path 2026-12-09-05-28
        std::fs::create_dir(&project_directory).unwrap(); // iws-agent create the project collection before writing its file 2026-12-09-05-28
        let projects = ProjectFiles::new(project_directory); // iws-agent exercise the production file-backed session path 2026-12-09-05-28
        let project = super::Project { // iws-agent create one valid project and membership before corrupting metadata 2026-12-09-05-28
            project_id: SessionId::parse("project-one").unwrap(), // iws-agent use the identity encoded by the project filename 2026-12-09-05-28
            name: "One".to_owned(), // iws-agent retain a valid project name 2026-12-09-05-28
        }; // iws-agent finish the valid project fixture 2026-12-09-05-28
        projects.write_new(&project, [Ok("session-one".to_owned())], false).unwrap(); // iws-agent persist one valid project membership 2026-12-09-05-28
        let project_file = Connection::open(projects.path(&project.project_id)).unwrap(); // iws-agent mutate only the isolated project database 2026-12-09-05-28
        project_file.execute("INSERT INTO agent_projects VALUES ('extra-project', 'Extra')", []).unwrap(); // iws-agent add metadata that violates the one-project-per-file invariant 2026-12-09-05-28
        drop(project_file); // iws-agent close the corrupted database before the read path attaches it 2026-12-09-05-28
        let connection = Connection::open_in_memory().unwrap(); // iws-agent isolate session records from per-project metadata 2026-12-09-05-28
        connection.execute_batch("CREATE TABLE agent_sessions (session_id TEXT PRIMARY KEY, title TEXT NOT NULL, created_at_unix_ms INTEGER NOT NULL, updated_at_unix_ms INTEGER NOT NULL);").unwrap(); // iws-agent provide the shared session table required by project listing 2026-12-09-05-28
        connection.execute("INSERT INTO agent_sessions VALUES ('session-one', 'Session', 1, 1)", []).unwrap(); // iws-agent ensure the valid membership would otherwise be returned 2026-12-09-05-28
        assert_eq!( // iws-agent require malformed project-file metadata to fail closed 2026-12-09-05-28
            projects.sessions(&connection, &project.project_id, 20).unwrap_err(), // iws-agent read directly without relying on a preceding project list 2026-12-09-05-28
            HistoryError::Unavailable // iws-agent preserve the persisted-storage integrity error 2026-12-09-05-28
        ); // iws-agent finish extra project metadata rejection assertion 2026-12-09-05-28
    } // iws-agent finish malformed project metadata session-read regression 2026-12-09-05-28

    #[test] // iws-agent reject malformed project names during direct file-backed reads 2026-12-09-06-34
    fn project_reads_reject_malformed_project_names() { // iws-agent ensure ownership and session reads honor project-name validation 2026-12-09-06-34
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate malformed project metadata from real history 2026-12-09-06-34
        let project_directory = root.path().join("projects"); // iws-agent retain the temporary project-file directory 2026-12-09-06-34
        std::fs::create_dir(&project_directory).unwrap(); // iws-agent create the directory required by project-file persistence 2026-12-09-06-34
        let projects = ProjectFiles::new(project_directory.clone()); // iws-agent exercise the production file-backed readers 2026-12-09-06-34
        let project = super::Project { // iws-agent seed one valid project and membership before corrupting its name 2026-12-09-06-34
            project_id: SessionId::parse("project-one").unwrap(), // iws-agent use the identity encoded by the canonical filename 2026-12-09-06-34
            name: "One".to_owned(), // iws-agent create metadata valid before the targeted corruption 2026-12-09-06-34
        }; // iws-agent finish the valid project fixture 2026-12-09-06-34
        projects.write_new(&project, std::iter::once(Ok("session-one".to_owned())), false).unwrap(); // iws-agent persist the valid file and owner relation 2026-12-09-06-34
        let destination_path = project_directory.join("project-project-one.db"); // iws-agent locate the isolated project database 2026-12-09-06-34
        let destination = Connection::open(&destination_path).unwrap(); // iws-agent open only the temporary project database for corruption 2026-12-09-06-34
        destination.execute("UPDATE agent_projects SET name = ?1 WHERE project_id = ?2", ["bad\nname", "project-one"]).unwrap(); // iws-agent create persisted metadata rejected by the shared project-name contract 2026-12-09-06-34
        drop(destination); // iws-agent close the malformed project file before production reads 2026-12-09-06-34
        let connection = Connection::open_in_memory().unwrap(); // iws-agent isolate the shared session-summary database 2026-12-09-06-34
        connection.execute_batch("CREATE TABLE agent_sessions (session_id TEXT PRIMARY KEY, title TEXT NOT NULL, created_at_unix_ms INTEGER NOT NULL, updated_at_unix_ms INTEGER NOT NULL);").unwrap(); // iws-agent provide the session table used by file-backed listing 2026-12-09-06-34
        connection.execute("INSERT INTO agent_sessions VALUES ('session-one', 'Session one', 1, 1)", []).unwrap(); // iws-agent ensure a valid membership would otherwise be returned 2026-12-09-06-34
        let owner = projects.owner(&SessionId::parse("session-one").unwrap()); // iws-agent check mutation-path ownership discovery against malformed metadata 2026-12-09-06-34
        let sessions = projects.sessions(&connection, &project.project_id, 20); // iws-agent check direct project-session reads against the same malformed metadata 2026-12-09-06-34
        assert_eq!(owner.unwrap_err(), HistoryError::Unavailable); // iws-agent reject malformed metadata before routing a session mutation 2026-12-09-06-34
        assert_eq!(sessions.unwrap_err(), HistoryError::Unavailable); // iws-agent reject malformed metadata before exposing project sessions 2026-12-09-06-34
    } // iws-agent finish direct project-name validation regression 2026-12-09-06-34

    #[test] // iws-agent reject malformed persisted project names on shared and per-file reads 2026-12-08-19-27
    fn persisted_project_names_reject_malformed_values() { // iws-agent enforce the normal project-name contract when reading stored rows 2026-12-08-19-27
        let invalid_names = vec![ // iws-agent exercise every persisted project-name rejection category 2026-12-08-19-27
            String::new(), // iws-agent reject blank persisted project names 2026-12-08-19-27
            "  \t".to_owned(), // iws-agent reject names that normalize to blank 2026-12-08-19-27
            "bad\nname".to_owned(), // iws-agent reject control-bearing persisted names 2026-12-08-19-27
            "x".repeat(101), // iws-agent reject names beyond the 100-character contract 2026-12-08-19-27
        ]; // iws-agent finish invalid project-name fixture list 2026-12-08-19-27
        for (index, name) in invalid_names.into_iter().enumerate() { // iws-agent check all invalid names against both persisted layouts 2026-12-08-19-27
            let project_id = format!("project-{index}"); // iws-agent use a valid stable project identity for each fixture 2026-12-08-19-27
            let connection = Connection::open_in_memory().unwrap(); // iws-agent isolate malformed shared-table project data 2026-12-08-19-27
            connection.execute_batch(super::PROJECT_SCHEMA).unwrap(); // iws-agent create the normal shared project schema 2026-12-08-19-27
            connection.execute("INSERT INTO agent_projects VALUES (?1, ?2)", rusqlite::params![project_id.as_str(), name.as_str()]).unwrap(); // iws-agent seed persisted names without the normal validated write path 2026-12-08-19-27
            assert_eq!(list_projects(&connection).unwrap_err(), HistoryError::Unavailable); // iws-agent fail closed before exposing invalid shared project metadata 2026-12-08-19-27
            let root = tempfile::tempdir().unwrap(); // iws-agent isolate malformed per-file project data 2026-12-08-19-27
            let project_directory = root.path().join("projects"); // iws-agent retain the private file-backed collection path 2026-12-08-19-27
            std::fs::create_dir(&project_directory).unwrap(); // iws-agent create the per-file project directory 2026-12-08-19-27
            let projects = ProjectFiles::new(project_directory); // iws-agent exercise the normal file-backed read path 2026-12-08-19-27
            let record = super::Project { project_id: SessionId::parse(project_id).unwrap(), name }; // iws-agent create a malformed persisted record fixture 2026-12-08-19-27
            projects.write_new(&record, std::iter::empty::<Result<String, HistoryError>>(), false).unwrap(); // iws-agent persist malformed state through the low-level migration writer 2026-12-08-19-27
            assert_eq!(projects.list().unwrap_err(), HistoryError::Unavailable); // iws-agent fail closed before exposing invalid per-file project metadata 2026-12-08-19-27
        } // iws-agent finish malformed persisted project-name checks 2026-12-08-19-27
    } // iws-agent finish persisted project-name validation regression 2026-12-08-19-27

    #[test] // iws-agent preserve the inclusive Unicode project-name character limit on reads 2026-12-08-19-27
    fn persisted_project_names_accept_the_exact_character_limit() { // iws-agent keep persisted reads aligned with the 100-character write bound 2026-12-08-19-27
        let name = "界".repeat(100); // iws-agent distinguish character limits from UTF-8 byte limits 2026-12-08-19-27
        let connection = Connection::open_in_memory().unwrap(); // iws-agent isolate the exact-boundary project record 2026-12-08-19-27
        connection.execute_batch(super::PROJECT_SCHEMA).unwrap(); // iws-agent create the normal shared project schema 2026-12-08-19-27
        connection.execute("INSERT INTO agent_projects VALUES ('project-boundary', ?1)", [&name]).unwrap(); // iws-agent seed a persisted name at exactly 100 Unicode characters 2026-12-08-19-27
        assert_eq!(list_projects(&connection).unwrap()[0].name, name); // iws-agent preserve valid boundary data exactly 2026-12-08-19-27
    } // iws-agent finish persisted project-name boundary regression 2026-12-08-19-27

    #[test] // iws-agent preflight malformed project names before publishing imported files 2026-12-08-19-27
    fn project_import_rejects_malformed_names_before_publication() { // iws-agent prevent invalid later metadata from creating a partial project import 2026-12-08-19-27
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate imported project files 2026-12-08-19-27
        let project_directory = root.path().join("projects"); // iws-agent retain the destination path for empty-state verification 2026-12-08-19-27
        std::fs::create_dir(&project_directory).unwrap(); // iws-agent create the destination collection 2026-12-08-19-27
        let projects = ProjectFiles::new(project_directory); // iws-agent exercise the production import path 2026-12-08-19-27
        let source = Connection::open_in_memory().unwrap(); // iws-agent keep the shared history source isolated 2026-12-08-19-27
        source.execute_batch(super::PROJECT_SCHEMA).unwrap(); // iws-agent create the shared project schema 2026-12-08-19-27
        source.execute("INSERT INTO agent_projects VALUES ('valid-project', 'Valid'), ('invalid-project', 'bad\nname')", []).unwrap(); // iws-agent make malformed persisted metadata follow a valid import candidate 2026-12-08-19-27
        assert_eq!(projects.import(&source).unwrap_err(), HistoryError::Unavailable); // iws-agent reject the complete source before project-file publication 2026-12-08-19-27
        assert!(projects.list().unwrap().is_empty()); // iws-agent prove a rejected name leaves no earlier project file behind 2026-12-08-19-27
    } // iws-agent finish malformed project import preflight regression 2026-12-08-19-27

    #[test] // iws-agent preflight existing project conflicts before publishing missing files 2026-12-08-18-22
    fn project_import_preflights_existing_conflicts_before_publication() { // iws-agent prevent known destination conflicts from leaving a partial migration 2026-12-08-18-22
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate conflicting and missing project destinations 2026-12-08-18-22
        let project_directory = root.path().join("projects"); // iws-agent retain the project-file collection path 2026-12-08-18-22
        std::fs::create_dir(&project_directory).unwrap(); // iws-agent create the destination collection 2026-12-08-18-22
        let projects = ProjectFiles::new(project_directory); // iws-agent exercise the production project migration path 2026-12-08-18-22
        let existing = super::Project { // iws-agent seed one destination whose persisted metadata conflicts with the source 2026-12-08-18-22
            project_id: SessionId::parse("existing-project").unwrap(), // iws-agent reuse the source project's exact file identity 2026-12-08-18-22
            name: "Original".to_owned(), // iws-agent retain destination metadata that must not be overwritten 2026-12-08-18-22
        }; // iws-agent finish existing project fixture 2026-12-08-18-22
        projects.write_new(&existing, std::iter::empty::<Result<String, HistoryError>>(), false).unwrap(); // iws-agent publish the existing destination before import preflight 2026-12-08-18-22
        let source = Connection::open_in_memory().unwrap(); // iws-agent keep the shared history source isolated 2026-12-08-18-22
        source.execute_batch(super::PROJECT_SCHEMA).unwrap(); // iws-agent create the normal shared project schema 2026-12-08-18-22
        source.execute("INSERT INTO agent_projects VALUES ('new-project', 'New')", []).unwrap(); // iws-agent make a valid missing destination precede the conflict 2026-12-08-18-22
        source.execute("INSERT INTO agent_projects VALUES ('existing-project', 'Conflicting')", []).unwrap(); // iws-agent add an existing-path metadata conflict after the missing destination 2026-12-08-18-22

        assert_eq!(projects.import(&source).unwrap_err(), HistoryError::Unavailable); // iws-agent reject a known pre-existing destination conflict 2026-12-08-18-22
        assert_eq!(projects.list().unwrap(), vec![existing]); // iws-agent prove import rejected before publishing the earlier missing project 2026-12-08-18-22
    } // iws-agent finish existing project conflict preflight regression 2026-12-08-18-22

    #[test] // iws-agent reject project IDs that alias on case-insensitive filesystems before publication 2026-12-08-18-22
    fn project_import_rejects_case_insensitive_project_id_aliases_before_publication() { // iws-agent prevent project file paths from colliding during migration 2026-12-08-18-22
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate the project-file migration destination 2026-12-08-18-22
        let project_directory = root.path().join("projects"); // iws-agent retain the destination path for empty-state verification 2026-12-08-18-22
        std::fs::create_dir(&project_directory).unwrap(); // iws-agent create an empty per-project collection 2026-12-08-18-22
        let projects = ProjectFiles::new(project_directory); // iws-agent exercise the production project migration path 2026-12-08-18-22
        let source = Connection::open_in_memory().unwrap(); // iws-agent keep the shared source database isolated 2026-12-08-18-22
        source.execute_batch(super::PROJECT_SCHEMA).unwrap(); // iws-agent create the normal shared project schema 2026-12-08-18-22
        source.execute("INSERT INTO agent_projects VALUES ('case-alias', 'Lower'), ('CASE-ALIAS', 'Upper')", []).unwrap(); // iws-agent seed distinct SQLite identities that map to one portable filename 2026-12-08-18-22

        assert_eq!(projects.import(&source).unwrap_err(), HistoryError::Unavailable); // iws-agent reject case-aliasing project paths 2026-12-08-18-22
        assert!(projects.list().unwrap().is_empty()); // iws-agent verify invalid identities publish no partial project files 2026-12-08-18-22
    } // iws-agent finish case-insensitive project identity migration regression 2026-12-08-18-22

    #[test] // iws-agent preserve large project imports and idempotent comparison with streamed membership 2026-12-08-15-17
    fn project_import_streams_large_membership_and_checks_idempotency() { // iws-agent avoid materializing project-sized membership vectors during migration 2026-12-08-15-17
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate the streamed project import fixture 2026-12-08-15-17
        let project_directory = root.path().join("projects"); // iws-agent retain the destination path for membership verification 2026-12-08-15-17
        std::fs::create_dir(&project_directory).unwrap(); // iws-agent create an empty destination directory 2026-12-08-15-17
        let projects = ProjectFiles::new(project_directory.clone()); // iws-agent exercise the production per-file import implementation 2026-12-08-15-17
        let source = Connection::open_in_memory().unwrap(); // iws-agent keep the shared legacy source database isolated 2026-12-08-15-17
        source.execute_batch("PRAGMA foreign_keys = ON; CREATE TABLE agent_sessions (session_id TEXT PRIMARY KEY);").unwrap(); // iws-agent enforce the source schema's unique session identity contract 2026-12-08-15-17
        source.execute_batch(super::PROJECT_SCHEMA).unwrap(); // iws-agent create the production shared project schema 2026-12-08-15-17
        source.execute("INSERT INTO agent_projects VALUES ('project-one', 'One')", []).unwrap(); // iws-agent seed one valid project before its memberships 2026-12-08-15-17
        source.execute_batch("BEGIN IMMEDIATE").unwrap(); // iws-agent seed a larger membership set efficiently in one transaction 2026-12-08-15-17
        for index in 0..2_000 { // iws-agent exercise membership beyond the public page-size limit 2026-12-08-15-17
            let session_id = format!("session-{index}"); // iws-agent generate valid stable membership IDs for the fixture 2026-12-08-15-17
            source.execute("INSERT INTO agent_sessions VALUES (?1)", [&session_id]).unwrap(); // iws-agent satisfy the shared membership foreign key 2026-12-08-15-17
            source.execute("INSERT INTO agent_project_sessions VALUES (?1, 'project-one')", [&session_id]).unwrap(); // iws-agent seed one membership without keeping a collection in the test 2026-12-08-15-17
        } // iws-agent finish the large membership fixture 2026-12-08-15-17
        source.execute_batch("COMMIT").unwrap(); // iws-agent publish all shared memberships before migration 2026-12-08-15-17
        projects.import(&source).unwrap(); // iws-agent stream the complete membership into a private destination transaction 2026-12-08-15-17
        projects.import(&source).unwrap(); // iws-agent accept an identical import without collecting either membership set 2026-12-08-15-17
        let destination_path = project_directory.join("project-project-one.db"); // iws-agent locate the imported project database 2026-12-08-15-17
        let destination_count = || { // iws-agent read destination membership cardinality using a scalar query 2026-12-08-15-17
            let destination = Connection::open(&destination_path).unwrap(); // iws-agent inspect persisted membership with an independent connection 2026-12-08-15-17
            destination.query_row("SELECT COUNT(*) FROM agent_project_sessions", [], |row| row.get::<_, i64>(0)).unwrap() // iws-agent avoid loading the imported membership rows in the assertion 2026-12-08-15-17
        }; // iws-agent finish the destination membership-count probe 2026-12-08-15-17
        assert_eq!(destination_count(), 2_000); // iws-agent verify the streamed import preserved every source membership 2026-12-08-15-17
        source.execute("DELETE FROM agent_project_sessions WHERE session_id = 'session-0'", []).unwrap(); // iws-agent make the source membership set conflict with the published destination 2026-12-08-15-17
        assert_eq!(projects.import(&source).unwrap_err(), HistoryError::Unavailable); // iws-agent reject changed source membership during constant-memory idempotency validation 2026-12-08-15-17
        assert_eq!(destination_count(), 2_000); // iws-agent preserve the prior destination after a conflicting import 2026-12-08-15-17
    } // iws-agent finish streamed membership import and idempotency regression 2026-12-08-15-17

    #[test] // iws-agent reject duplicate legacy membership rows during import 2026-12-09-07-20
    fn project_import_rejects_duplicate_memberships_during_idempotency() { // iws-agent ensure duplicate source rows cannot hide a missing destination membership 2026-12-09-07-20
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate the malformed source and existing destination 2026-12-09-07-20
        let project_directory = root.path().join("projects"); // iws-agent retain the per-project collection path 2026-12-09-07-20
        std::fs::create_dir(&project_directory).unwrap(); // iws-agent create the destination directory before publication 2026-12-09-07-20
        let projects = ProjectFiles::new(project_directory.clone()); // iws-agent exercise the production import implementation 2026-12-09-07-20
        let project = super::Project { // iws-agent seed one destination with two distinct memberships 2026-12-09-07-20
            project_id: SessionId::parse("project-one").unwrap(), // iws-agent use the canonical project identity 2026-12-09-07-20
            name: "One".to_owned(), // iws-agent retain source-compatible project metadata 2026-12-09-07-20
        }; // iws-agent finish the existing project fixture 2026-12-09-07-20
        projects.write_new(&project, [Ok("session-one".to_owned()), Ok("session-two".to_owned())], false).unwrap(); // iws-agent persist the complete destination membership set 2026-12-09-07-20
        let source = Connection::open_in_memory().unwrap(); // iws-agent isolate a malformed legacy source schema 2026-12-09-07-20
        source.execute_batch("CREATE TABLE agent_sessions (session_id TEXT PRIMARY KEY); CREATE TABLE agent_projects (project_id TEXT PRIMARY KEY, name TEXT NOT NULL); CREATE TABLE agent_project_sessions (session_id TEXT NOT NULL, project_id TEXT NOT NULL);").unwrap(); // iws-agent permit duplicate source rows to reproduce legacy corruption 2026-12-09-07-20
        source.execute("INSERT INTO agent_projects VALUES ('project-one', 'One')", []).unwrap(); // iws-agent keep source metadata identical to the existing destination 2026-12-09-07-20
        source.execute("INSERT INTO agent_sessions VALUES ('session-one'), ('session-two')", []).unwrap(); // iws-agent satisfy all available source-session references 2026-12-09-07-20
        source.execute("INSERT INTO agent_project_sessions VALUES ('session-one', 'project-one'), ('session-one', 'project-one')", []).unwrap(); // iws-agent duplicate one membership while omitting the other 2026-12-09-07-20
        assert_eq!( // iws-agent reject malformed source membership instead of reporting an idempotent import 2026-12-09-07-20
            projects.import(&source).unwrap_err(), // iws-agent exercise full source and destination preflight 2026-12-09-07-20
            HistoryError::Unavailable // iws-agent preserve the established fail-closed storage error 2026-12-09-07-20
        ); // iws-agent finish duplicate-membership import assertion 2026-12-09-07-20
        let destination_path = project_directory.join("project-project-one.db"); // iws-agent locate the original project after rejected import 2026-12-09-07-20
        let destination = Connection::open(&destination_path).unwrap(); // iws-agent inspect persisted membership through an independent connection 2026-12-09-07-20
        let mut query = destination.prepare("SELECT session_id FROM agent_project_sessions ORDER BY session_id").unwrap(); // iws-agent read the exact destination membership set without modifying it 2026-12-09-07-20
        let memberships = query.query_map([], |row| row.get::<_, String>(0)).unwrap().collect::<Result<Vec<_>, _>>().unwrap(); // iws-agent materialize only the two-row regression fixture 2026-12-09-07-20
        assert_eq!(memberships, vec!["session-one".to_owned(), "session-two".to_owned()]); // iws-agent prove a rejected import preserves the full destination 2026-12-09-07-20
    } // iws-agent finish duplicate source membership regression 2026-12-09-07-20

    #[test] // iws-agent reject existing memberships assigned to a different project 2026-12-08-20-25
    fn project_import_rejects_membership_with_wrong_project_id() { // iws-agent require idempotent imports to match the complete membership relation 2026-12-08-20-25
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate the destination project and source snapshot 2026-12-08-20-25
        let project_directory = root.path().join("projects"); // iws-agent retain the per-project storage directory 2026-12-08-20-25
        std::fs::create_dir(&project_directory).unwrap(); // iws-agent create the file-backed project collection 2026-12-08-20-25
        let projects = ProjectFiles::new(project_directory.clone()); // iws-agent test the production migration path 2026-12-08-20-25
        let project = super::Project { // iws-agent seed one existing project with a member 2026-12-08-20-25
            project_id: SessionId::parse("project-one").unwrap(), // iws-agent use a valid stable project ID 2026-12-08-20-25
            name: "One".to_owned(), // iws-agent keep source and destination metadata identical 2026-12-08-20-25
        }; // iws-agent finish the existing project fixture 2026-12-08-20-25
        projects.write_new(&project, std::iter::once(Ok("session-one".to_owned())), false).unwrap(); // iws-agent persist one valid destination membership before corruption 2026-12-08-20-25
        let destination_path = project_directory.join("project-project-one.db"); // iws-agent locate the imported project database 2026-12-08-20-25
        let destination = Connection::open(&destination_path).unwrap(); // iws-agent open the existing file for a malformed legacy-state fixture 2026-12-08-20-25
        destination.execute_batch("PRAGMA foreign_keys = OFF;").unwrap(); // iws-agent model a persisted row that bypassed disabled SQLite foreign-key checks 2026-12-08-20-25
        destination.execute("UPDATE agent_project_sessions SET project_id = 'other-project' WHERE session_id = 'session-one'", []).unwrap(); // iws-agent make the stored member point away from its owning project 2026-12-08-20-25
        drop(destination); // iws-agent release the malformed file before production import opens it 2026-12-08-20-25
        let source = Connection::open_in_memory().unwrap(); // iws-agent create an isolated shared-history migration source 2026-12-08-20-25
        source.execute_batch("CREATE TABLE agent_sessions (session_id TEXT PRIMARY KEY); PRAGMA foreign_keys = ON;").unwrap(); // iws-agent enable source foreign keys for a valid membership fixture 2026-12-08-20-25
        source.execute_batch(super::PROJECT_SCHEMA).unwrap(); // iws-agent create the normal shared project and membership tables 2026-12-08-20-25
        source.execute("INSERT INTO agent_projects VALUES ('project-one', 'One')", []).unwrap(); // iws-agent preserve exact source and destination project metadata 2026-12-08-20-25
        source.execute("INSERT INTO agent_sessions VALUES ('session-one')", []).unwrap(); // iws-agent satisfy the shared membership foreign key 2026-12-08-20-25
        source.execute("INSERT INTO agent_project_sessions VALUES ('session-one', 'project-one')", []).unwrap(); // iws-agent require the source membership to reference its owning project 2026-12-08-20-25

        assert_eq!(projects.import(&source).unwrap_err(), HistoryError::Unavailable); // iws-agent reject a corrupt destination instead of accepting it as idempotent 2026-12-08-20-25
        let destination = Connection::open(&destination_path).unwrap(); // iws-agent inspect the original file after the rejected import 2026-12-08-20-25
        let stored_project_id = destination.query_row("SELECT project_id FROM agent_project_sessions WHERE session_id = 'session-one'", [], |row| row.get::<_, String>(0)).unwrap(); // iws-agent verify import did not rewrite inconsistent persisted state 2026-12-08-20-25
        assert_eq!(stored_project_id, "other-project"); // iws-agent keep failed migration fail-closed and non-mutating 2026-12-08-20-25
    } // iws-agent finish wrong-project membership import regression 2026-12-08-20-25

    #[test] // iws-agent reject per-file ownership rows that name a different project 2026-12-08-21-27
    fn project_owner_rejects_membership_with_wrong_project_id() { // iws-agent ensure owner discovery validates the full membership identity 2026-12-08-21-27
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate the project-file ownership fixture 2026-12-08-21-27
        let project_directory = root.path().join("projects"); // iws-agent retain the project-file collection directory 2026-12-08-21-27
        std::fs::create_dir(&project_directory).unwrap(); // iws-agent create the project collection before writing its file 2026-12-08-21-27
        let projects = ProjectFiles::new(project_directory.clone()); // iws-agent exercise production owner discovery 2026-12-08-21-27
        let project = super::Project { // iws-agent create a valid project before corrupting its stored membership 2026-12-08-21-27
            project_id: SessionId::parse("project-one").unwrap(), // iws-agent use a stable, valid project identity 2026-12-08-21-27
            name: "One".to_owned(), // iws-agent retain valid project metadata 2026-12-08-21-27
        }; // iws-agent finish the project fixture 2026-12-08-21-27
        projects.write_new(&project, std::iter::once(Ok("session-one".to_owned())), false).unwrap(); // iws-agent persist one valid owner relation before corruption 2026-12-08-21-27
        let destination_path = project_directory.join("project-project-one.db"); // iws-agent locate the project's canonical file 2026-12-08-21-27
        let destination = Connection::open(&destination_path).unwrap(); // iws-agent open the file for a malformed legacy-state fixture 2026-12-08-21-27
        destination.execute_batch("PRAGMA foreign_keys = OFF;").unwrap(); // iws-agent model persisted data created without foreign-key enforcement 2026-12-08-21-27
        destination.execute("UPDATE agent_project_sessions SET project_id = 'other-project' WHERE session_id = 'session-one'", []).unwrap(); // iws-agent corrupt only the membership's owning project identity 2026-12-08-21-27
        drop(destination); // iws-agent close the fixture before production owner discovery 2026-12-08-21-27

        assert_eq!( // iws-agent require inconsistent ownership metadata to fail closed 2026-12-08-21-27
            projects.owner(&SessionId::parse("session-one").unwrap()).unwrap_err(), // iws-agent query ownership through the production path 2026-12-08-21-27
            HistoryError::Unavailable // iws-agent preserve the established malformed-storage error 2026-12-08-21-27
        ); // iws-agent finish the membership-owner consistency assertion 2026-12-08-21-27
    } // iws-agent finish wrong-project owner discovery regression 2026-12-08-21-27

    #[test] // iws-agent reject duplicate ownership rows in one project file 2026-12-12-06-10
    fn project_owner_rejects_duplicate_memberships_in_one_file() { // iws-agent prevent owner lookup from silently accepting the first duplicate 2026-12-12-06-10
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate a malformed project-file ownership fixture 2026-12-12-06-10
        let project_directory = root.path().join("projects"); // iws-agent retain the per-project collection directory 2026-12-12-06-10
        std::fs::create_dir(&project_directory).unwrap(); // iws-agent create the collection before writing the malformed file 2026-12-12-06-10
        let destination_path = project_directory.join("project-project-one.db"); // iws-agent use the canonical filename for the stored project ID 2026-12-12-06-10
        let destination = Connection::open(&destination_path).unwrap(); // iws-agent construct a legacy file whose membership table permits duplicates 2026-12-12-06-10
        destination.execute_batch("CREATE TABLE agent_projects (project_id TEXT PRIMARY KEY, name TEXT NOT NULL); CREATE TABLE agent_project_sessions (session_id TEXT, project_id TEXT); INSERT INTO agent_projects VALUES ('project-one', 'One'); INSERT INTO agent_project_sessions VALUES ('session-one', 'project-one'), ('session-one', 'project-one');").unwrap(); // iws-agent persist duplicate rows that the normal primary key would prevent 2026-12-12-06-10
        drop(destination); // iws-agent release the malformed file before production owner discovery 2026-12-12-06-10
        let projects = ProjectFiles::new(project_directory); // iws-agent exercise the production owner lookup path 2026-12-12-06-10
        let session_id = SessionId::parse("session-one").unwrap(); // iws-agent query ownership for the duplicated identity 2026-12-12-06-10

        assert_eq!(projects.owner(&session_id), Err(HistoryError::Unavailable)); // iws-agent fail closed instead of returning the first duplicate row 2026-12-12-06-10
    } // iws-agent finish duplicate project-file membership regression 2026-12-12-06-10

    #[test] // iws-agent preserve project history when its stored identity disagrees with the filename 2026-12-14-19-00
    fn project_delete_rejects_mismatched_metadata_without_removing_file() { // iws-agent prevent deletion from discarding a differently identified project database 2026-12-14-19-00
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate a malformed project-file deletion fixture 2026-12-14-19-00
        let project_directory = root.path().join("projects"); // iws-agent retain the per-project collection path 2026-12-14-19-00
        std::fs::create_dir(&project_directory).unwrap(); // iws-agent create the project collection before writing its file 2026-12-14-19-00
        let destination_path = project_directory.join("project-project-one.db"); // iws-agent use the requested project's canonical filename 2026-12-14-19-00
        let destination = Connection::open(&destination_path).unwrap(); // iws-agent seed persisted metadata that names a different project 2026-12-14-19-00
        destination.execute_batch("CREATE TABLE agent_projects (project_id TEXT NOT NULL, name TEXT NOT NULL); INSERT INTO agent_projects VALUES ('other-project', 'Other');").unwrap(); // iws-agent model a legacy file whose content conflicts with its filename 2026-12-14-19-00
        drop(destination); // iws-agent close the malformed database before production deletion 2026-12-14-19-00
        let projects = ProjectFiles::new(project_directory); // iws-agent exercise the production per-file project store 2026-12-14-19-00
        let project_id = SessionId::parse("project-one").unwrap(); // iws-agent request deletion by the identity encoded in the filename 2026-12-14-19-00

        assert_eq!(projects.delete(&project_id), Err(HistoryError::Unavailable)); // iws-agent reject deletion when persisted identity cannot be trusted 2026-12-14-19-00
        assert!(destination_path.is_file()); // iws-agent verify rejected deletion leaves the history file in place 2026-12-14-19-00
        let destination = Connection::open(&destination_path).unwrap(); // iws-agent inspect persisted state after deletion was rejected 2026-12-14-19-00
        let stored_project_id = destination.query_row("SELECT project_id FROM agent_projects", [], |row| row.get::<_, String>(0)).unwrap(); // iws-agent verify the mismatched metadata was not rewritten or discarded 2026-12-14-19-00
        assert_eq!(stored_project_id, "other-project"); // iws-agent preserve the original project identity for recovery 2026-12-14-19-00
    } // iws-agent finish malformed project-file deletion regression 2026-12-14-19-00

    #[test] // iws-agent reject malformed project metadata before rename mutation 2026-12-12-09-01
    fn project_rename_rejects_duplicate_metadata_without_mutation() { // iws-agent preserve malformed project files when rename is rejected 2026-12-12-09-01
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate the project-file rename fixture 2026-12-12-09-01
        let project_directory = root.path().join("projects"); // iws-agent retain the per-project collection directory 2026-12-12-09-01
        std::fs::create_dir(&project_directory).unwrap(); // iws-agent create the collection before writing the malformed file 2026-12-12-09-01
        let destination_path = project_directory.join("project-project-one.db"); // iws-agent use the canonical filename for the requested ID 2026-12-12-09-01
        let destination = Connection::open(&destination_path).unwrap(); // iws-agent construct legacy metadata without the normal primary-key constraint 2026-12-12-09-01
        destination.execute_batch("CREATE TABLE agent_projects (project_id TEXT, name TEXT NOT NULL); INSERT INTO agent_projects VALUES ('project-one', 'One'), ('project-one', 'Two');").unwrap(); // iws-agent persist duplicate project rows that permit a multi-row rename 2026-12-12-09-01
        drop(destination); // iws-agent close the malformed database before the production operation 2026-12-12-09-01
        let projects = ProjectFiles::new(project_directory); // iws-agent exercise the production project-file rename path 2026-12-12-09-01
        let project_id = SessionId::parse("project-one").unwrap(); // iws-agent request the identity encoded by the project filename 2026-12-12-09-01

        let result = projects.rename(&project_id, "Renamed".to_owned()); // iws-agent capture whether malformed metadata was accepted 2026-12-12-09-01
        let destination = Connection::open(&destination_path).unwrap(); // iws-agent verify the file after the attempted rename 2026-12-12-09-01
        let names = destination // iws-agent inspect all duplicate rows without assuming a primary key 2026-12-12-09-01
            .prepare("SELECT name FROM agent_projects ORDER BY rowid") // iws-agent retain row order for the unchanged-state assertion 2026-12-12-09-01
            .unwrap() // iws-agent require the persisted metadata query to prepare 2026-12-12-09-01
            .query_map([], |row| row.get::<_, String>(0)) // iws-agent read each malformed metadata name 2026-12-12-09-01
            .unwrap() // iws-agent require the persisted rows to remain readable 2026-12-12-09-01
            .collect::<Result<Vec<_>, _>>() // iws-agent collect the two-row test fixture for an exact comparison 2026-12-12-09-01
            .unwrap(); // iws-agent finish verification of persisted project names 2026-12-12-09-01

        assert_eq!(result, Err(HistoryError::Unavailable)); // iws-agent reject ambiguous metadata before applying the rename 2026-12-12-09-01
        assert_eq!(names, vec!["One".to_owned(), "Two".to_owned()]); // iws-agent ensure a rejected rename leaves every row unchanged 2026-12-12-09-01
    } // iws-agent finish malformed project-metadata rename regression 2026-12-12-09-01

    #[test] // iws-agent preserve rename behavior for a valid project file 2026-12-12-09-01
    fn project_rename_updates_valid_metadata() { // iws-agent confirm validated single-row metadata still commits 2026-12-12-09-01
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate the valid project-file rename fixture 2026-12-12-09-01
        let project_directory = root.path().join("projects"); // iws-agent retain the per-project collection directory 2026-12-12-09-01
        std::fs::create_dir(&project_directory).unwrap(); // iws-agent create the collection before project creation 2026-12-12-09-01
        let projects = ProjectFiles::new(project_directory.clone()); // iws-agent exercise production project creation and rename 2026-12-12-09-01
        let project = projects.create("One".to_owned()).unwrap(); // iws-agent create valid single-row metadata using the normal schema 2026-12-12-09-01

        projects.rename(&project.project_id, "Renamed".to_owned()).unwrap(); // iws-agent retain successful rename behavior for valid metadata 2026-12-12-09-01
        let destination_path = project_directory.join(format!("project-{}.db", project.project_id.as_str())); // iws-agent locate the canonical file created for the project 2026-12-12-09-01
        let destination = Connection::open(&destination_path).unwrap(); // iws-agent inspect the committed project name 2026-12-12-09-01
        let name = destination.query_row("SELECT name FROM agent_projects", [], |row| row.get::<_, String>(0)).unwrap(); // iws-agent read the sole valid project metadata row 2026-12-12-09-01

        assert_eq!(name, "Renamed"); // iws-agent verify the rename transaction committed the requested name 2026-12-12-09-01
    } // iws-agent finish valid project-metadata rename regression 2026-12-12-09-01

    #[test] // iws-agent reject project-session reads with a mismatched persisted owner 2026-12-08-22-55
    fn project_sessions_reject_membership_with_wrong_project_id() { // iws-agent prevent corrupt membership from appearing as an empty project result 2026-12-08-22-55
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate the project-file read fixture 2026-12-08-22-55
        let project_directory = root.path().join("projects"); // iws-agent retain the project-file collection directory 2026-12-08-22-55
        std::fs::create_dir(&project_directory).unwrap(); // iws-agent create the directory before writing project membership 2026-12-08-22-55
        let projects = ProjectFiles::new(project_directory.clone()); // iws-agent exercise the production project-session read path 2026-12-08-22-55
        let project = super::Project { // iws-agent create a valid project before corrupting its membership 2026-12-08-22-55
            project_id: SessionId::parse("project-one").unwrap(), // iws-agent use a stable, valid project identity 2026-12-08-22-55
            name: "One".to_owned(), // iws-agent retain valid project metadata 2026-12-08-22-55
        }; // iws-agent finish the project fixture 2026-12-08-22-55
        projects.write_new(&project, std::iter::once(Ok("session-one".to_owned())), false).unwrap(); // iws-agent persist one valid owner relation before corruption 2026-12-08-22-55
        let connection = Connection::open_in_memory().unwrap(); // iws-agent isolate the shared session-summary database 2026-12-08-22-55
        connection.execute_batch("CREATE TABLE agent_sessions (session_id TEXT PRIMARY KEY, title TEXT NOT NULL, created_at_unix_ms INTEGER NOT NULL, updated_at_unix_ms INTEGER NOT NULL);").unwrap(); // iws-agent provide the shared session fields used by project listing 2026-12-08-22-55
        connection.execute("INSERT INTO agent_sessions VALUES ('session-one', 'Session one', 1, 1)", []).unwrap(); // iws-agent ensure a valid session would appear for the correct membership 2026-12-08-22-55
        let destination_path = project_directory.join("project-project-one.db"); // iws-agent locate the project's canonical file 2026-12-08-22-55
        let destination = Connection::open(&destination_path).unwrap(); // iws-agent open the file for a malformed legacy-state fixture 2026-12-08-22-55
        destination.execute_batch("PRAGMA foreign_keys = OFF;").unwrap(); // iws-agent model persisted data created without foreign-key enforcement 2026-12-08-22-55
        destination.execute("UPDATE agent_project_sessions SET project_id = 'other-project' WHERE session_id = 'session-one'", []).unwrap(); // iws-agent corrupt only the membership's owning project identity 2026-12-08-22-55
        drop(destination); // iws-agent close the malformed fixture before project-session listing 2026-12-08-22-55

        assert_eq!( // iws-agent fail closed instead of silently omitting the inconsistent session 2026-12-08-22-55
            projects.sessions(&connection, &project.project_id, 20).unwrap_err(), // iws-agent read the project through the production listing path 2026-12-08-22-55
            HistoryError::Unavailable // iws-agent preserve the established malformed-storage error 2026-12-08-22-55
        ); // iws-agent finish the project-session membership integrity assertion 2026-12-08-22-55
    } // iws-agent finish mismatched-owner project-session read regression 2026-12-08-22-55

    #[test] // iws-agent reject project files whose metadata disagrees with their filename 2026-12-08-21-27
    fn project_owner_rejects_file_with_mismatched_project_id() { // iws-agent ensure owner discovery validates the canonical file identity 2026-12-08-21-27
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate the project-file identity fixture 2026-12-08-21-27
        let project_directory = root.path().join("projects"); // iws-agent retain the project-file collection directory 2026-12-08-21-27
        std::fs::create_dir(&project_directory).unwrap(); // iws-agent create the project collection before writing its file 2026-12-08-21-27
        let projects = ProjectFiles::new(project_directory.clone()); // iws-agent exercise production owner discovery 2026-12-08-21-27
        let project = super::Project { // iws-agent create a valid project before changing its stored identity 2026-12-08-21-27
            project_id: SessionId::parse("project-one").unwrap(), // iws-agent use the identity encoded by its filename 2026-12-08-21-27
            name: "One".to_owned(), // iws-agent retain valid project metadata 2026-12-08-21-27
        }; // iws-agent finish the project fixture 2026-12-08-21-27
        projects.write_new(&project, std::iter::once(Ok("session-one".to_owned())), false).unwrap(); // iws-agent persist a valid project and membership before corruption 2026-12-08-21-27
        let destination_path = project_directory.join("project-project-one.db"); // iws-agent retain the canonical filename while changing its contents 2026-12-08-21-27
        let destination = Connection::open(&destination_path).unwrap(); // iws-agent open the file for a malformed legacy-state fixture 2026-12-08-21-27
        destination.execute_batch("PRAGMA foreign_keys = OFF;").unwrap(); // iws-agent model persisted data created without foreign-key enforcement 2026-12-08-21-27
        destination.execute("UPDATE agent_projects SET project_id = 'other-project' WHERE project_id = 'project-one'", []).unwrap(); // iws-agent make file metadata disagree with the canonical filename 2026-12-08-21-27
        drop(destination); // iws-agent close the fixture before production owner discovery 2026-12-08-21-27

        assert_eq!( // iws-agent require file identity mismatch to fail closed 2026-12-08-21-27
            projects.owner(&SessionId::parse("session-one").unwrap()).unwrap_err(), // iws-agent query ownership through the production path 2026-12-08-21-27
            HistoryError::Unavailable // iws-agent preserve the established malformed-storage error 2026-12-08-21-27
        ); // iws-agent finish the canonical file identity assertion 2026-12-08-21-27
    } // iws-agent finish mismatched file metadata owner discovery regression 2026-12-08-21-27

    static PROJECT_MOVE_WAITING_ON_FILE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false); // iws-agent let the deterministic concurrency regression observe a blocked SQLite write 2026-12-08-17-21

    fn signal_project_move_wait(_: i32) -> bool { // iws-agent signal that the first move is blocked by its destination database 2026-12-08-17-21
        PROJECT_MOVE_WAITING_ON_FILE.store(true, std::sync::atomic::Ordering::SeqCst); // iws-agent publish the busy-handler observation to the test thread 2026-12-08-17-21
        std::thread::sleep(Duration::from_millis(5)); // iws-agent keep retrying until the test releases the destination database 2026-12-08-17-21
        true // iws-agent ask SQLite to retry the write after lock release 2026-12-08-17-21
    } // iws-agent finish the SQLite busy-handler signal 2026-12-08-17-21

    #[test] // iws-agent verify concurrent project moves share collection admission 2026-12-08-17-21
    fn project_moves_serialize_membership_ownership() { // iws-agent prevent independent stores from assigning one session to multiple projects 2026-12-08-17-21
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate project files and the shared session database 2026-12-08-17-21
        let directory = root.path().join("projects"); // iws-agent create a dedicated project-file collection 2026-12-08-17-21
        std::fs::create_dir(&directory).unwrap(); // iws-agent prepare the directory required by project admission 2026-12-08-17-21
        let projects = ProjectFiles::new(directory.clone()); // iws-agent share one project collection across independent connections 2026-12-08-17-21
        let first_project = projects.create("First".to_owned()).unwrap(); // iws-agent create the destination whose write will be delayed 2026-12-08-17-21
        let second_project = projects.create("Second".to_owned()).unwrap(); // iws-agent create a competing project destination 2026-12-08-17-21
        let history_path = root.path().join("history.db"); // iws-agent model the shared session database used by both writers 2026-12-08-17-21
        let connection = Connection::open(&history_path).unwrap(); // iws-agent initialize the primary session database 2026-12-08-17-21
        connection.execute_batch("CREATE TABLE agent_sessions (session_id TEXT PRIMARY KEY);").unwrap(); // iws-agent provide the session identity lookup required by project moves 2026-12-08-17-21
        let session_id = SessionId::parse("session-one").unwrap(); // iws-agent use one valid identity for both competing moves 2026-12-08-17-21
        connection.execute("INSERT INTO agent_sessions VALUES (?1)", [session_id.as_str()]).unwrap(); // iws-agent make the session available before either move begins 2026-12-08-17-21
        drop(connection); // iws-agent give each competing writer an independent SQLite connection 2026-12-08-17-21
        let first_project_path = directory.join(format!("project-{}.db", first_project.project_id.as_str())); // iws-agent target the first project's independent SQLite file 2026-12-08-17-21
        let blocker = Connection::open(first_project_path).unwrap(); // iws-agent hold the first destination while its move is in flight 2026-12-08-17-21
        blocker.execute_batch("BEGIN IMMEDIATE").unwrap(); // iws-agent force the first move to pause after observing current ownership 2026-12-08-17-21
        PROJECT_MOVE_WAITING_ON_FILE.store(false, std::sync::atomic::Ordering::SeqCst); // iws-agent reset the one-test busy-handler observation 2026-12-08-17-21
        let first_projects = projects.clone(); // iws-agent give the first writer an independent project-store handle 2026-12-08-17-21
        let first_history_path = history_path.clone(); // iws-agent let the first writer open its own session connection 2026-12-08-17-21
        let first_session_id = session_id.clone(); // iws-agent preserve the same session identity across both requests 2026-12-08-17-21
        let first_project_id = first_project.project_id.as_str().to_owned(); // iws-agent move the first request into the locked destination 2026-12-08-17-21
        let first_move = std::thread::spawn(move || { // iws-agent execute the first ownership change on a separate thread 2026-12-08-17-21
            let connection = Connection::open(first_history_path).unwrap(); // iws-agent use an independent primary database connection for the first move 2026-12-08-17-21
            connection.busy_handler(Some(signal_project_move_wait)).unwrap(); // iws-agent observe retries while the first destination remains locked 2026-12-08-17-21
            first_projects.update_session(&connection, &first_session_id, SessionUpdate::Move { // iws-agent attempt the first session-to-project assignment 2026-12-08-17-21
                project_id: Some(first_project_id), // iws-agent choose the destination held by the test 2026-12-08-17-21
            }) // iws-agent finish the first move request 2026-12-08-17-21
        }); // iws-agent finish the first independent move worker 2026-12-08-17-21
        let mut first_is_waiting = false; // iws-agent retain whether the first move reached the deterministic blocking point 2026-12-08-17-21
        for _ in 0..400 { // iws-agent wait up to two seconds for the first SQLite write to block 2026-12-08-17-21
            if PROJECT_MOVE_WAITING_ON_FILE.load(std::sync::atomic::Ordering::SeqCst) { // iws-agent check the busy-handler observation before racing another move 2026-12-08-17-21
                first_is_waiting = true; // iws-agent record that the first move has reached its blocked destination write 2026-12-08-17-21
                break; // iws-agent begin the competing move only after the first reaches the write boundary 2026-12-08-17-21
            } // iws-agent finish the blocked-write observation check 2026-12-08-17-21
            std::thread::sleep(Duration::from_millis(5)); // iws-agent keep polling bounded while the first worker prepares 2026-12-08-17-21
        } // iws-agent finish the bounded wait for the first blocked write 2026-12-08-17-21
        let (started_sender, started_receiver) = std::sync::mpsc::channel(); // iws-agent wait until the competing move begins before checking serialization 2026-12-08-17-21
        let (finished_sender, finished_receiver) = std::sync::mpsc::channel(); // iws-agent observe whether the competing move completes before the first settles 2026-12-08-17-21
        let second_projects = projects.clone(); // iws-agent give the competing writer its own project-store handle 2026-12-08-17-21
        let second_history_path = history_path.clone(); // iws-agent let the competing writer open a separate session connection 2026-12-08-17-21
        let second_session_id = session_id.clone(); // iws-agent target the same session from both independent writers 2026-12-08-17-21
        let second_project_id = second_project.project_id.as_str().to_owned(); // iws-agent move the competing request to the second destination 2026-12-08-17-21
        let second_move = std::thread::spawn(move || { // iws-agent start the competing ownership change 2026-12-08-17-21
            let connection = Connection::open(second_history_path).unwrap(); // iws-agent use an independent primary database connection for the competing move 2026-12-08-17-21
            let _ = started_sender.send(()); // iws-agent signal that the competing move is about to execute 2026-12-08-17-21
            let result = second_projects.update_session(&connection, &second_session_id, SessionUpdate::Move { // iws-agent attempt a competing session-to-project assignment 2026-12-08-17-21
                project_id: Some(second_project_id), // iws-agent choose a different project than the blocked first request 2026-12-08-17-21
            }); // iws-agent finish the competing move request 2026-12-08-17-21
            let _ = finished_sender.send(()); // iws-agent expose completion before the first destination is released 2026-12-08-17-21
            result // iws-agent return the competing move outcome for assertion 2026-12-08-17-21
        }); // iws-agent finish the competing move worker 2026-12-08-17-21
        started_receiver.recv_timeout(Duration::from_secs(2)).unwrap(); // iws-agent ensure the second request started while the first write is blocked 2026-12-08-17-21
        let second_finished_early = finished_receiver.recv_timeout(Duration::from_millis(250)).is_ok(); // iws-agent detect bypass of the shared membership admission lock 2026-12-08-17-21
        blocker.execute_batch("COMMIT").unwrap(); // iws-agent release the first destination so both serialized moves can finish 2026-12-08-17-21
        assert_eq!(first_move.join().unwrap(), Ok(())); // iws-agent require the first ownership update to complete 2026-12-08-17-21
        assert_eq!(second_move.join().unwrap(), Ok(())); // iws-agent require the competing ownership update to complete after admission 2026-12-08-17-21
        assert!(first_is_waiting); // iws-agent prove the test exercised contention on the destination rather than scheduler order 2026-12-08-17-21
        assert!(!second_finished_early); // iws-agent require the second move to wait until the first ownership decision commits 2026-12-08-17-21
        let expected_owner = directory.join(format!("project-{}.db", second_project.project_id.as_str())); // iws-agent determine the final destination after the second serialized move 2026-12-08-17-21
        assert_eq!(projects.owner(&session_id).unwrap(), Some(expected_owner)); // iws-agent prove one final owner remains after both independent moves 2026-12-08-17-21
    } // iws-agent finish serialized project ownership regression 2026-12-08-17-21

    #[test] // iws-agent verify independent project-store writers contend on the shared lock database 2026-12-08-13-01
    fn project_file_collection_lock_excludes_other_writers() { // iws-agent prevent concurrent create/import operations from bypassing capacity checks 2026-12-08-13-01
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate the shared lock database from persistent workspace state 2026-12-08-13-01
        let project_directory = root.path().join("projects"); // iws-agent create a dedicated collection lock identity 2026-12-08-13-01
        std::fs::create_dir(&project_directory).unwrap(); // iws-agent ensure the locked project directory exists 2026-12-08-13-01
        let projects = ProjectFiles::new(project_directory); // iws-agent exercise lock acquisition through the production helper 2026-12-08-13-01
        let lock_path = projects.project_file_collection_lock_path().unwrap(); // iws-agent open a second connection to the same canonical lock database 2026-12-08-13-01
        projects.with_project_file_collection_lock(|| { // iws-agent hold collection admission while probing a competing writer 2026-12-08-13-01
            let mut competing = Connection::open(lock_path).map_err(|_| HistoryError::Unavailable)?; // iws-agent create an independent SQLite connection to the shared lock 2026-12-08-13-01
            competing.busy_timeout(std::time::Duration::ZERO).map_err(|_| HistoryError::Unavailable)?; // iws-agent make contention observable without delaying the regression 2026-12-08-13-01
            assert!(competing.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).is_err()); // iws-agent require the active collection lock to exclude another writer 2026-12-08-13-01
            Ok(()) // iws-agent report successful lock exclusion to the outer test 2026-12-08-13-01
        }).unwrap(); // iws-agent finish the lock exclusion regression 2026-12-08-13-01
    } // iws-agent finish project-file lock regression 2026-12-08-13-01
} // iws-agent finish project history storage tests 2026-12-08-10-25
