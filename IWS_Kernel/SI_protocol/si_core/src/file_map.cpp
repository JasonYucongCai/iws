// si_core/src/file_map.cpp
// Implementation of the SI file map (corpus_key -> corpus.sqlite registry) on top of the SQLite wrapper.
// Linked to: file_map.hpp, sqlite.hpp (Database), standards.hpp (executable_path), text.hpp (path/UTF-8 helpers);
// callers service.cpp, migrate.cpp, si_operation write_operations.
#include "si/core/file_map.hpp"

#include <cstdlib>
#include <stdexcept>

#include "si/core/standards.hpp"
#include "si/core/text.hpp"

namespace si::core {
namespace {

// Walks up from start looking for an IWS_SI directory and returns its runtime/si_file_map.sqlite path.
// Used by: FileMap::discover.
std::optional<std::filesystem::path> find_iws_si(std::filesystem::path start) {
    std::error_code ec;
    start = std::filesystem::absolute(start, ec);
    for (auto dir = start; !dir.empty(); dir = dir.parent_path()) {
        if (std::filesystem::is_directory(dir / "IWS_SI", ec)) return dir / "IWS_SI" / "runtime" / "si_file_map.sqlite";
        if (dir == dir.parent_path()) break;
    }
    return std::nullopt;
}

}  // namespace

// Resolution order: explicit --map, IWS_SI_FILE_MAP env var, IWS_SI above cwd, IWS_SI above the executable.
// Called by: service.cpp, migrate.cpp, si_operation write_operations.
std::filesystem::path FileMap::discover(const std::optional<std::filesystem::path>& explicit_path) {
    if (explicit_path) return *explicit_path;
    wchar_t* env = nullptr;
    std::size_t length = 0;
    if (_wdupenv_s(&env, &length, L"IWS_SI_FILE_MAP") == 0 && env) {
        std::filesystem::path path(env);
        std::free(env);
        return path;
    }
    if (auto found = find_iws_si(std::filesystem::current_path())) return *found;
    if (auto found = find_iws_si(executable_path().parent_path())) return *found;
    throw std::runtime_error("IWS_SI directory not found; pass --map or set IWS_SI_FILE_MAP");
}

// Throws if the map is missing and create is false; creates the corpora table on first open.
FileMap::FileMap(std::filesystem::path path, bool create) : path_(std::move(path)) {
    if (!create && !std::filesystem::exists(path_)) {
        throw std::runtime_error("SI file map not found: " + path_to_utf8(path_));
    }
    if (create && path_.has_parent_path()) std::filesystem::create_directories(path_.parent_path());
    db_ = Database(path_, create ? Database::Mode::Create : Database::Mode::ReadWrite);
    db_.exec(
        "CREATE TABLE IF NOT EXISTS corpora (\n"
        "    corpus_key TEXT PRIMARY KEY,\n"
        "    path TEXT NOT NULL,\n"
        "    title TEXT NOT NULL DEFAULT '',\n"
        "    document_count INTEGER NOT NULL DEFAULT 0,\n"
        "    registered_at TEXT NOT NULL\n"
        ")");
}

// Relative stored paths are resolved against the map's directory. Called by: service.cpp execute/refresh_registered_count.
std::optional<std::filesystem::path> FileMap::resolve(std::string_view corpus_key) {
    auto stmt = db_.prepare("SELECT path FROM corpora WHERE corpus_key = ?1");
    stmt.bind(1, corpus_key);
    if (!stmt.step()) return std::nullopt;
    const std::filesystem::path stored = utf8_to_path(stmt.column_text(0));
    if (stored.is_absolute()) return stored;
    return (path_.parent_path() / stored).lexically_normal();
}

// Upserts the entry; stores a '/'-separated path relative to the map dir, falling back to absolute.
// Called by: service.cpp "map-register", migrate.cpp, si_operation write_operations ("create-corpus").
void FileMap::register_corpus(std::string_view corpus_key, const std::filesystem::path& corpus_path,
                              std::string_view title, std::int64_t document_count) {
    const auto absolute = std::filesystem::absolute(corpus_path);
    std::error_code ec;
    auto relative = std::filesystem::relative(absolute, std::filesystem::absolute(path_).parent_path(), ec);
    const std::string stored = ec || relative.empty() ? generic_utf8(absolute) : generic_utf8(relative);
    auto stmt = db_.prepare(
        "INSERT INTO corpora(corpus_key, path, title, document_count, registered_at) VALUES (?1, ?2, ?3, ?4, ?5) "
        "ON CONFLICT(corpus_key) DO UPDATE SET path = excluded.path, title = excluded.title, "
        "document_count = excluded.document_count, registered_at = excluded.registered_at");
    stmt.bind(1, corpus_key).bind(2, stored).bind(3, title).bind(4, document_count).bind(5, utc_iso_timestamp());
    stmt.step();
}

// Updates document_count for an existing key. Called by: service.cpp refresh_registered_count.
bool FileMap::set_document_count(std::string_view corpus_key, std::int64_t document_count) {
    auto stmt = db_.prepare("UPDATE corpora SET document_count = ?1 WHERE corpus_key = ?2");
    stmt.bind(1, document_count).bind(2, corpus_key);
    stmt.step();
    return db_.changes() > 0;
}

// Deletes the map row only. Called by: service.cpp "map-unregister".
bool FileMap::unregister(std::string_view corpus_key) {
    auto stmt = db_.prepare("DELETE FROM corpora WHERE corpus_key = ?1");
    stmt.bind(1, corpus_key);
    stmt.step();
    return db_.changes() > 0;
}

// Returns [{corpus_key, path, title, document_count, registered_at}]. Called by: service.cpp "map-list".
Json FileMap::list() {
    Json items = Json::array();
    auto stmt = db_.prepare("SELECT corpus_key, path, title, document_count, registered_at FROM corpora ORDER BY corpus_key");
    while (stmt.step()) {
        items.push_back(Json::object({{"corpus_key", stmt.column_text(0)},
                                      {"path", stmt.column_text(1)},
                                      {"title", stmt.column_text(2)},
                                      {"document_count", stmt.column_int(3)},
                                      {"registered_at", stmt.column_text(4)}}));
    }
    return items;
}

}  // namespace si::core
