// si_core/include/si/core/sqlite.hpp
// RAII wrapper over the Windows SDK SQLite (winsqlite3, with FTS5) used for every SI v4.0.0 store:
// corpus.sqlite (schema.cpp) and the SI file map (file_map.cpp).
// Linked to: src/sqlite.cpp; used by schema, file_map, migrate, service, and si_operation
// (document_store, write_operations, verify_operation), plus tests.
#pragma once

#include <cstdint>
#include <filesystem>
#include <stdexcept>
#include <string>
#include <string_view>
#include <vector>

struct sqlite3;
struct sqlite3_stmt;

namespace si::core {

// Exception thrown for every SQLite failure (message includes sqlite3_errmsg).
class SqlError : public std::runtime_error {
public:
    using std::runtime_error::runtime_error;
};

// Move-only prepared statement (finalized on destruction). Obtained from Database::prepare.
class Statement {
public:
    Statement() = default;
    // Adopts a prepared handle; db is kept for error messages. Used by: Database::prepare.
    Statement(sqlite3* db, sqlite3_stmt* stmt) : db_(db), stmt_(stmt) {}
    Statement(const Statement&) = delete;
    Statement& operator=(const Statement&) = delete;
    // Move transfers ownership of the handle; the moved-from statement becomes empty.
    Statement(Statement&& other) noexcept;
    Statement& operator=(Statement&& other) noexcept;
    // Finalizes the statement handle.
    ~Statement();

    // Chainable 1-based parameter binders (text/BLOB copied with SQLITE_TRANSIENT).
    // Used by: schema, file_map, migrate, document_store, write/verify operations.
    Statement& bind_null(int index);
    Statement& bind(int index, std::int64_t value);
    Statement& bind(int index, int value) { return bind(index, static_cast<std::int64_t>(value)); }
    Statement& bind(int index, std::string_view value);
    Statement& bind(int index, const char* value) { return bind(index, std::string_view(value)); }
    Statement& bind(int index, const std::string& value) { return bind(index, std::string_view(value)); }
    Statement& bind_blob(int index, const std::vector<std::uint8_t>& value);

    // Returns true while a row is available.
    bool step();
    // Rewinds the statement and clears bindings for reuse in a loop.
    void reset();

    // Result-column accessors for the current row (0-based); text is UTF-8, NULL reads as empty/0.
    int column_count() const;
    std::string column_name(int index) const;
    bool column_is_null(int index) const;
    std::int64_t column_int(int index) const;
    std::string column_text(int index) const;
    std::vector<std::uint8_t> column_blob(int index) const;
    std::int64_t column_bytes(int index) const;

private:
    sqlite3* db_ = nullptr;
    sqlite3_stmt* stmt_ = nullptr;
};

// Move-only SQLite connection (URI filenames, 30 s busy timeout, extended result codes).
// Opened by schema (open_corpus/create), file_map, migrate, and tests.
class Database {
public:
    enum class Mode { ReadOnly, ReadWrite, Create };

    Database() = default;
    // Opens path in the given mode; throws SqlError on failure.
    Database(const std::filesystem::path& path, Mode mode);
    // In-memory database (":memory:").
    static Database memory();
    Database(const Database&) = delete;
    Database& operator=(const Database&) = delete;
    // Move transfers the connection; assignment closes the current one first.
    Database(Database&& other) noexcept;
    Database& operator=(Database&& other) noexcept;
    // Closes the connection (close()).
    ~Database();

    // Runs one or more SQL statements without results (DDL, PRAGMA, BEGIN/COMMIT).
    void exec(std::string_view sql);
    // Compiles one statement. Used by every query in si_core and si_operation.
    Statement prepare(std::string_view sql);
    // First column of the first row, or "" / 0 when no row. Used by: service, migrate, read/verify operations.
    std::string scalar_text(std::string_view sql);
    std::int64_t scalar_int(std::string_view sql);
    // Whether a table or view exists in the given schema. Used by: schema, migrate.
    bool table_exists(std::string_view name, std::string_view schema = "main");
    // Column names in declaration order (pragma_table_info). Used by: migrate, verify_operation, tests.
    std::vector<std::string> columns(std::string_view table, std::string_view schema = "main");
    // ATTACH / DETACH another file under alias (read-only via sqlite_uri). Used by: migrate (legacy source).
    void attach_read_only(const std::filesystem::path& path, std::string_view alias);
    void detach(std::string_view alias);
    // Rowid of the last INSERT. Used by: document_store.
    std::int64_t last_insert_rowid() const;
    // Rows changed by the last statement. Used by: file_map (set_document_count, unregister).
    int changes() const;
    // Closes the connection (sqlite3_close_v2); safe to call twice.
    void close();
    // True while a connection is held (false after close() or move).
    bool is_open() const { return db_ != nullptr; }

private:
    sqlite3* db_ = nullptr;
};

// Runs BEGIN IMMEDIATE on construction and rolls back unless commit() is called.
// Used by: schema (create_corpus) and write_operations (atomic document writes).
class Transaction {
public:
    // Executes BEGIN IMMEDIATE on db.
    explicit Transaction(Database& db);
    Transaction(const Transaction&) = delete;
    Transaction& operator=(const Transaction&) = delete;
    // Rolls back (errors swallowed) if commit() was not reached.
    ~Transaction();
    // COMMIT; marks the transaction done so the destructor does nothing.
    void commit();

private:
    Database& db_;
    bool done_ = false;
};

// file: URI for an absolute path (percent-escapes ?, #, %, space, controls; adds ?mode=ro).
// Used by: Database::attach_read_only.
std::string sqlite_uri(const std::filesystem::path& path, bool read_only);
// Double-quotes an SQL identifier, doubling embedded quotes. Used by: table_exists, attach/detach, migrate.
std::string quote_identifier(std::string_view name);

}  // namespace si::core
