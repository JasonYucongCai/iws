// si_core/src/schema.cpp
// Implementation of the SI v4.0.0 corpus schema (protocol Section 3.2): documents table built from
// section_specs, assets/history/run tables, documents_fts with sync triggers, and metadata helpers.
// Linked to: schema.hpp, protocol.hpp (section_specs, kSchemaVersion, kProtocolVersion), sqlite.hpp, text.hpp.
#include "si/core/schema.hpp"

#include <stdexcept>

#include "si/core/protocol.hpp"
#include "si/core/text.hpp"

namespace si::core {
namespace {

// Builds the "(SI_ID, title, content)" VALUES tuple for documents_fts from a trigger row alias (new/old).
// Used by: create_corpus_schema search triggers.
std::string fts_values(std::string_view row) {
    const std::string r(row);
    return "(" + r + ".SI_ID, " + r + ".SI_Section_1_1, " + r + ".SI_Section_1_2 || char(10) || " + r +
           ".SI_Section_1_4 || char(10) || " + r + ".SI_Section_1_8 || char(10) || " + r +
           ".SI_Section_2 || char(10) || " + r + ".SI_Section_3 || char(10) || " + r +
           ".SI_Section_4 || char(10) || " + r + ".SI_Section_5_1)";
}

}  // namespace

// id_i, SI_ID, one column per section_specs() entry, then bookkeeping columns; mirrors create_corpus_schema.
// Called by: si_operation verify_operation, tests.
const std::vector<std::string>& document_columns() {
    // Computes the column list once.
    static const std::vector<std::string> columns = [] {
        std::vector<std::string> names = {"id_i", "SI_ID"};
        for (const auto& spec : section_specs()) names.emplace_back(spec.column);
        for (const char* extra : {"source_path", "source_sha256", "original_markdown", "is_book_index",
                                  "facsimile_sha256", "updated_at"}) {
            names.emplace_back(extra);
        }
        return names;
    }();
    return columns;
}

// Executes the full v4 DDL in one batch (section columns from section_specs; 5.2 is a BLOB).
// Called by: create_corpus, migrate.cpp migrate_corpus.
void create_corpus_schema(Database& db) {
    std::string documents =
        "CREATE TABLE documents (\n"
        "    id_i INTEGER PRIMARY KEY AUTOINCREMENT,\n"
        "    SI_ID TEXT NOT NULL UNIQUE,\n";
    for (const auto& spec : section_specs()) {
        documents += "    " + std::string(spec.column) + (spec.blob ? " BLOB,\n" : " TEXT NOT NULL DEFAULT '',\n");
    }
    documents +=
        "    source_path TEXT NOT NULL DEFAULT '',\n"
        "    source_sha256 TEXT NOT NULL DEFAULT '',\n"
        "    original_markdown TEXT NOT NULL DEFAULT '',\n"
        "    is_book_index INTEGER NOT NULL DEFAULT 0,\n"
        "    facsimile_sha256 TEXT NOT NULL DEFAULT '',\n"
        "    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))\n"
        ");\n";

    db.exec("CREATE TABLE metadata (key TEXT PRIMARY KEY, value TEXT NOT NULL);\n" + documents +
            "CREATE INDEX documents_source_path ON documents(source_path);\n"
            "CREATE TABLE assets (\n"
            "    path TEXT PRIMARY KEY,\n"
            "    sha256 TEXT NOT NULL,\n"
            "    size INTEGER NOT NULL,\n"
            "    archive_owner TEXT REFERENCES documents(SI_ID),\n"
            "    data BLOB,\n"
            "    CHECK (archive_owner IS NOT NULL OR data IS NOT NULL)\n"
            ");\n"
            "CREATE TABLE preserved_files (path TEXT PRIMARY KEY, sha256 TEXT NOT NULL, data BLOB NOT NULL);\n"
            "CREATE TABLE source_inventory (path TEXT PRIMARY KEY, sha256 TEXT NOT NULL, size INTEGER NOT NULL, "
            "kind TEXT NOT NULL);\n"
            "CREATE TABLE processing_runs (\n"
            "    id INTEGER PRIMARY KEY AUTOINCREMENT,\n"
            "    SI_ID TEXT NOT NULL REFERENCES documents(SI_ID),\n"
            "    run_id TEXT NOT NULL,\n"
            "    summary TEXT NOT NULL,\n"
            "    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),\n"
            "    UNIQUE(SI_ID, run_id)\n"
            ");\n"
            "CREATE TABLE section_history (\n"
            "    id INTEGER PRIMARY KEY AUTOINCREMENT,\n"
            "    SI_ID TEXT NOT NULL REFERENCES documents(SI_ID),\n"
            "    section TEXT NOT NULL,\n"
            "    previous_value TEXT NOT NULL,\n"
            "    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))\n"
            ");\n"
            "CREATE INDEX section_history_document ON section_history(SI_ID);\n"
            "CREATE VIRTUAL TABLE documents_fts USING fts5(SI_ID UNINDEXED, title, content);\n"
            "CREATE TRIGGER documents_search_insert AFTER INSERT ON documents BEGIN\n"
            "    INSERT INTO documents_fts VALUES " +
            fts_values("new") +
            ";\n"
            "END;\n"
            "CREATE TRIGGER documents_search_update AFTER UPDATE ON documents BEGIN\n"
            "    DELETE FROM documents_fts WHERE SI_ID = old.SI_ID;\n"
            "    INSERT INTO documents_fts VALUES " +
            fts_values("new") +
            ";\n"
            "END;\n"
            "CREATE TRIGGER documents_search_delete AFTER DELETE ON documents BEGIN\n"
            "    DELETE FROM documents_fts WHERE SI_ID = old.SI_ID;\n"
            "END;\n");
}

// INSERT ... ON CONFLICT upsert. Called by: create_corpus, migrate.cpp migrate_corpus.
void set_metadata(Database& db, std::string_view key, std::string_view value) {
    auto stmt = db.prepare("INSERT INTO metadata(key, value) VALUES (?1, ?2) "
                           "ON CONFLICT(key) DO UPDATE SET value = excluded.value");
    stmt.bind(1, key).bind(2, value);
    stmt.step();
}

// Returns "" when the key is missing. Called by: require_v4, service.cpp, migrate.cpp, verify_operation.
std::string get_metadata(Database& db, std::string_view key) {
    auto stmt = db.prepare("SELECT value FROM metadata WHERE key = ?1");
    stmt.bind(1, key);
    return stmt.step() ? stmt.column_text(0) : std::string();
}

// Ordered by rowid (insertion order). Called by: si_operation read_operations ("info").
std::vector<std::pair<std::string, std::string>> all_metadata(Database& db) {
    std::vector<std::pair<std::string, std::string>> items;
    auto stmt = db.prepare("SELECT key, value FROM metadata ORDER BY rowid");
    while (stmt.step()) items.emplace_back(stmt.column_text(0), stmt.column_text(1));
    return items;
}

// Rejects non-SI databases and legacy (v3) corpora, pointing users to "iws_si migrate". Called by: open_corpus.
void require_v4(Database& db) {
    if (!db.table_exists("metadata") || !db.table_exists("documents")) {
        throw std::runtime_error("Not an SI corpus database (missing metadata or documents)");
    }
    const std::string version = get_metadata(db, "schema_version");
    if (version != kSchemaVersion) {
        throw std::runtime_error("Corpus schema_version is '" + version + "'; SI v4.0.0 requires '" +
                                 std::string(kSchemaVersion) + "'. Migrate it with iws_si migrate.");
    }
}

// Opens read-only or read-write, validates v4, and enables foreign keys for writers.
// Called by: service.cpp execute/"map-register", migrate.cpp.
Database open_corpus(const std::filesystem::path& path, bool writable) {
    if (!std::filesystem::is_regular_file(path)) throw std::runtime_error("Corpus not found: " + path_to_utf8(path));
    Database db(path, writable ? Database::Mode::ReadWrite : Database::Mode::ReadOnly);
    require_v4(db);
    if (writable) db.exec("PRAGMA foreign_keys = ON");
    return db;
}

// Creates the file, schema, and initial metadata (schema_version, protocol, corpus_key, title, created_at_utc)
// in one transaction. Called by: si_operation write_operations ("create-corpus").
Database create_corpus(const std::filesystem::path& path, std::string_view corpus_key, std::string_view title) {
    if (std::filesystem::exists(path)) throw std::runtime_error("Corpus already exists: " + path_to_utf8(path));
    if (path.has_parent_path()) std::filesystem::create_directories(path.parent_path());
    Database db(path, Database::Mode::Create);
    Transaction tx(db);
    create_corpus_schema(db);
    set_metadata(db, "schema_version", kSchemaVersion);
    set_metadata(db, "protocol", kProtocolVersion);
    set_metadata(db, "corpus_key", corpus_key);
    if (!title.empty()) set_metadata(db, "corpus_title", title);
    set_metadata(db, "created_at_utc", utc_iso_timestamp());
    tx.commit();
    db.exec("PRAGMA foreign_keys = ON");
    return db;
}

}  // namespace si::core
