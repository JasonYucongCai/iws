// si_core/src/sqlite.cpp
// Implementation of the RAII SQLite wrapper over the Windows SDK winsqlite3 (Statement, Database,
// Transaction, URI/identifier helpers); every failure becomes an SqlError.
// Linked to: include/si/core/sqlite.hpp; uses text.hpp (path_to_utf8); used by all corpus/file-map code.
#include "si/core/sqlite.hpp"

#include <winsqlite/winsqlite3.h>

#include <utility>

#include "si/core/text.hpp"

namespace si::core {
namespace {

// Throws SqlError "<what>: <sqlite message>" (connection message if available, else the rc string).
// Called by the Statement binders/step and Database::prepare.
[[noreturn]] void fail(sqlite3* db, int rc, std::string_view what) {
    std::string message(what);
    message += ": ";
    message += db ? sqlite3_errmsg(db) : sqlite3_errstr(rc);
    throw SqlError(message);
}

}  // namespace

// Steals the handles from other, leaving it empty.
Statement::Statement(Statement&& other) noexcept
    : db_(std::exchange(other.db_, nullptr)), stmt_(std::exchange(other.stmt_, nullptr)) {}

// Finalizes the current handle, then takes ownership of other's.
Statement& Statement::operator=(Statement&& other) noexcept {
    if (this != &other) {
        if (stmt_) sqlite3_finalize(stmt_);
        db_ = std::exchange(other.db_, nullptr);
        stmt_ = std::exchange(other.stmt_, nullptr);
    }
    return *this;
}

// sqlite3_finalize on the owned handle.
Statement::~Statement() {
    if (stmt_) sqlite3_finalize(stmt_);
}

// Binds SQL NULL (e.g. optional columns in document_store, migrate).
Statement& Statement::bind_null(int index) {
    if (int rc = sqlite3_bind_null(stmt_, index); rc != SQLITE_OK) fail(db_, rc, "bind null");
    return *this;
}

// Binds a 64-bit integer; the int overload in the header forwards here.
Statement& Statement::bind(int index, std::int64_t value) {
    if (int rc = sqlite3_bind_int64(stmt_, index, value); rc != SQLITE_OK) fail(db_, rc, "bind integer");
    return *this;
}

// Binds UTF-8 text (copied). An empty view binds '' rather than NULL; the const char*/std::string
// overloads forward here.
Statement& Statement::bind(int index, std::string_view value) {
    static const char empty = 0;
    const char* data = value.empty() ? &empty : value.data();
    int rc = sqlite3_bind_text64(stmt_, index, data, static_cast<sqlite3_uint64>(value.size()), SQLITE_TRANSIENT,
                                 SQLITE_UTF8);
    if (rc != SQLITE_OK) fail(db_, rc, "bind text");
    return *this;
}

// Binds a BLOB (copied); an empty vector binds a zero-length BLOB, not NULL. Used for Section 5.2 and assets.
Statement& Statement::bind_blob(int index, const std::vector<std::uint8_t>& value) {
    static const std::uint8_t empty = 0;
    const void* data = value.empty() ? static_cast<const void*>(&empty) : value.data();
    int rc = sqlite3_bind_blob64(stmt_, index, data, static_cast<sqlite3_uint64>(value.size()), SQLITE_TRANSIENT);
    if (rc != SQLITE_OK) fail(db_, rc, "bind blob");
    return *this;
}

// SQLITE_ROW -> true, SQLITE_DONE -> false, anything else throws SqlError.
bool Statement::step() {
    int rc = sqlite3_step(stmt_);
    if (rc == SQLITE_ROW) return true;
    if (rc == SQLITE_DONE) return false;
    fail(db_, rc, "step");
}

// sqlite3_reset + sqlite3_clear_bindings so the statement can be re-bound and re-stepped.
void Statement::reset() {
    sqlite3_reset(stmt_);
    sqlite3_clear_bindings(stmt_);
}

// Number of result columns.
int Statement::column_count() const { return sqlite3_column_count(stmt_); }

// Result column name, or "" if unavailable.
std::string Statement::column_name(int index) const {
    const char* name = sqlite3_column_name(stmt_, index);
    return name ? name : "";
}

// True when the current row's value is SQL NULL.
bool Statement::column_is_null(int index) const { return sqlite3_column_type(stmt_, index) == SQLITE_NULL; }

// 64-bit integer value of the current row's column.
std::int64_t Statement::column_int(int index) const { return sqlite3_column_int64(stmt_, index); }

// UTF-8 text copied with its byte length (embedded NULs preserved); NULL reads as "".
std::string Statement::column_text(int index) const {
    const auto* text = reinterpret_cast<const char*>(sqlite3_column_text(stmt_, index));
    if (!text) return {};
    return std::string(text, static_cast<std::size_t>(sqlite3_column_bytes(stmt_, index)));
}

// BLOB bytes copied into a vector; NULL or empty reads as {}. Used by document_store, verify_operation.
std::vector<std::uint8_t> Statement::column_blob(int index) const {
    const auto* data = static_cast<const std::uint8_t*>(sqlite3_column_blob(stmt_, index));
    const auto size = static_cast<std::size_t>(sqlite3_column_bytes(stmt_, index));
    if (!data) return {};
    return std::vector<std::uint8_t>(data, data + size);
}

// Size in bytes of the current row's value (without copying it).
std::int64_t Statement::column_bytes(int index) const { return sqlite3_column_bytes(stmt_, index); }

// sqlite3_open_v2 with URI support and mode-specific flags; on failure closes the handle and throws.
// Sets a 30 s busy timeout and extended result codes.
Database::Database(const std::filesystem::path& path, Mode mode) {
    int flags = SQLITE_OPEN_URI;
    switch (mode) {
        case Mode::ReadOnly: flags |= SQLITE_OPEN_READONLY; break;
        case Mode::ReadWrite: flags |= SQLITE_OPEN_READWRITE; break;
        case Mode::Create: flags |= SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE; break;
    }
    const std::string name = path_to_utf8(path);
    int rc = sqlite3_open_v2(name.c_str(), &db_, flags, nullptr);
    if (rc != SQLITE_OK) {
        std::string message = "open " + name;
        if (db_) {
            message += ": ";
            message += sqlite3_errmsg(db_);
            sqlite3_close(db_);
            db_ = nullptr;
        }
        throw SqlError(message);
    }
    sqlite3_busy_timeout(db_, 30000);
    sqlite3_extended_result_codes(db_, 1);
}

// Private in-memory database (no current callers outside this file).
Database Database::memory() { return Database(":memory:", Mode::Create); }

// Steals the connection from other.
Database::Database(Database&& other) noexcept : db_(std::exchange(other.db_, nullptr)) {}

// Closes the current connection, then takes other's.
Database& Database::operator=(Database&& other) noexcept {
    if (this != &other) {
        close();
        db_ = std::exchange(other.db_, nullptr);
    }
    return *this;
}

// Destructor delegates to close().
Database::~Database() { close(); }

// sqlite3_close_v2 (defers the close until outstanding statements are finalized).
void Database::close() {
    if (db_) {
        sqlite3_close_v2(db_);
        db_ = nullptr;
    }
}

// sqlite3_exec on a NUL-terminated copy; supports multi-statement scripts (schema DDL, BEGIN/COMMIT).
void Database::exec(std::string_view sql) {
    std::string owned(sql);
    char* error = nullptr;
    int rc = sqlite3_exec(db_, owned.c_str(), nullptr, nullptr, &error);
    if (rc != SQLITE_OK) {
        std::string message = error ? error : sqlite3_errstr(rc);
        sqlite3_free(error);
        throw SqlError("exec: " + message);
    }
}

// sqlite3_prepare_v2 of the first statement in sql; wraps the handle in a Statement.
Statement Database::prepare(std::string_view sql) {
    sqlite3_stmt* stmt = nullptr;
    int rc = sqlite3_prepare_v2(db_, sql.data(), static_cast<int>(sql.size()), &stmt, nullptr);
    if (rc != SQLITE_OK) fail(db_, rc, "prepare");
    return Statement(db_, stmt);
}

// Single-value query helpers (counts, metadata, PRAGMA integrity_check results).
std::string Database::scalar_text(std::string_view sql) {
    auto stmt = prepare(sql);
    return stmt.step() ? stmt.column_text(0) : std::string();
}

// Integer variant of scalar_text; 0 when the query returns no row.
std::int64_t Database::scalar_int(std::string_view sql) {
    auto stmt = prepare(sql);
    return stmt.step() ? stmt.column_int(0) : 0;
}

// Queries <schema>.sqlite_master for a table or view (schema "legacy" during migration).
bool Database::table_exists(std::string_view name, std::string_view schema) {
    auto stmt = prepare("SELECT 1 FROM " + quote_identifier(schema) +
                        ".sqlite_master WHERE type IN ('table','view') AND name = ?1");
    stmt.bind(1, name);
    return stmt.step();
}

// Column names via pragma_table_info(table, schema) ordered by cid.
std::vector<std::string> Database::columns(std::string_view table, std::string_view schema) {
    auto stmt = prepare("SELECT name FROM pragma_table_info(?1, ?2) ORDER BY cid");
    stmt.bind(1, table).bind(2, schema);
    std::vector<std::string> names;
    while (stmt.step()) names.push_back(stmt.column_text(0));
    return names;
}

// ATTACH with a ?mode=ro URI so the legacy source cannot be modified. Called by migrate.
void Database::attach_read_only(const std::filesystem::path& path, std::string_view alias) {
    auto stmt = prepare("ATTACH DATABASE ?1 AS " + quote_identifier(alias));
    stmt.bind(1, sqlite_uri(path, true));
    stmt.step();
}

// DETACH a previously attached alias. Called by migrate.
void Database::detach(std::string_view alias) { exec("DETACH DATABASE " + quote_identifier(alias)); }

// sqlite3_last_insert_rowid wrapper. Called by document_store.
std::int64_t Database::last_insert_rowid() const { return sqlite3_last_insert_rowid(db_); }

// sqlite3_changes wrapper. Called by file_map.
int Database::changes() const { return sqlite3_changes(db_); }

// Starts BEGIN IMMEDIATE (takes the write lock up front).
Transaction::Transaction(Database& db) : db_(db) { db_.exec("BEGIN IMMEDIATE"); }

// ROLLBACK unless committed; never throws from the destructor.
Transaction::~Transaction() {
    if (!done_) {
        try {
            db_.exec("ROLLBACK");
        } catch (...) {
        }
    }
}

// COMMIT and mark done.
void Transaction::commit() {
    db_.exec("COMMIT");
    done_ = true;
}

// Builds file:///C:/... from an absolute path, turning '\' into '/' and percent-escaping URI
// metacharacters. Called by attach_read_only.
std::string sqlite_uri(const std::filesystem::path& path, bool read_only) {
    std::string absolute = path_to_utf8(std::filesystem::absolute(path));
    std::string uri = "file:";
    if (!absolute.empty() && absolute.front() != '/' && absolute.front() != '\\') uri += "///";
    static constexpr char hex[] = "0123456789ABCDEF";
    for (unsigned char c : absolute) {
        if (c == '\\') {
            uri += '/';
        } else if (c == '?' || c == '#' || c == '%' || c == ' ' || c < 0x20) {
            uri += '%';
            uri += hex[c >> 4];
            uri += hex[c & 15];
        } else {
            uri += static_cast<char>(c);
        }
    }
    if (read_only) uri += "?mode=ro";
    return uri;
}

// SQL identifier quoting ("a""b"). Called by table_exists, attach/detach, and migrate's dynamic SQL.
std::string quote_identifier(std::string_view name) {
    std::string quoted = "\"";
    for (char c : name) {
        if (c == '"') quoted += '"';
        quoted += c;
    }
    quoted += '"';
    return quoted;
}

}  // namespace si::core
