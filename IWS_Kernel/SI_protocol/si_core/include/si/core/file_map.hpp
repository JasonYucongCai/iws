// si_core/include/si/core/file_map.hpp
// SI file map: the corpus_key -> corpus.sqlite registry (IWS_SI/runtime/si_file_map.sqlite) that lets callers
// address a corpus by --corpus KEY instead of a path in the SI v4.0.0 kernel.
// Linked to: file_map.cpp (impl), service.cpp (execute target resolution, "map-list"/"map-register"/
// "map-unregister", document-count refresh), migrate.cpp ("migrate", "migrate-tree"),
// si_operation write_operations ("create-corpus").
#pragma once

#include <filesystem>
#include <optional>
#include <string>
#include <string_view>

#include "si/core/json.hpp"
#include "si/core/sqlite.hpp"

namespace si::core {

// Corpus-key to corpus.sqlite registry stored in IWS_SI/runtime/si_file_map.sqlite.
// Paths are stored relative to the map directory with '/' separators.
class FileMap {
public:
    // --map, then IWS_SI_FILE_MAP, then <ancestor>/IWS_SI/runtime/si_file_map.sqlite above the executable or cwd.
    // Used by: service.cpp (execute, map-* ops), migrate.cpp, si_operation write_operations ("create-corpus").
    static std::filesystem::path discover(const std::optional<std::filesystem::path>& explicit_path);

    // Opens the map database (create=true creates it and its directory) and ensures the corpora table exists.
    // Used by: same callers as discover; create=false for read/resolve paths, true for register paths.
    FileMap(std::filesystem::path path, bool create);

    // Location of the si_file_map.sqlite file. Used by: service.cpp "map-list".
    const std::filesystem::path& path() const { return path_; }
    // Absolute corpus path registered under corpus_key, or nullopt. Used by: service.cpp execute/refresh_registered_count.
    std::optional<std::filesystem::path> resolve(std::string_view corpus_key);
    // Inserts or replaces a corpus entry (path stored relative to the map when possible).
    // Used by: service.cpp "map-register", migrate.cpp, si_operation write_operations ("create-corpus").
    void register_corpus(std::string_view corpus_key, const std::filesystem::path& corpus_path, std::string_view title,
                         std::int64_t document_count);
    // Records the current document count of a registered corpus; returns false if the key is unknown.
    // Used by: service.cpp refresh_registered_count after mutating operations.
    bool set_document_count(std::string_view corpus_key, std::int64_t document_count);
    // Removes a corpus key (the corpus file is kept); returns false if absent. Used by: service.cpp "map-unregister".
    bool unregister(std::string_view corpus_key);
    // All registered corpora as a JSON array ordered by key. Used by: service.cpp "map-list".
    Json list();

private:
    std::filesystem::path path_;
    Database db_;
};

}  // namespace si::core
