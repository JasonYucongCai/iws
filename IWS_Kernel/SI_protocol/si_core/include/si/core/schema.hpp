// si_core/include/si/core/schema.hpp
// SI v4.0.0 corpus.sqlite schema (protocol Section 3.2): table/index/FTS creation, metadata key-value access,
// and opening/creating corpora with the schema_version 4 guard.
// Linked to: schema.cpp (impl), sqlite.hpp, protocol.hpp (section_specs, kSchemaVersion); callers service.cpp
// execute and map ops, migrate.cpp, si_operation write_operations ("create-corpus"), read_operations ("info"),
// verify_operation ("verify").
#pragma once

#include <filesystem>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

#include "si/core/sqlite.hpp"

namespace si::core {

// Creates the SI v4.0.0 corpus tables, indexes, and full-text triggers (Section 3.2).
// Used by: create_corpus, migrate.cpp migrate_corpus.
void create_corpus_schema(Database& db);
// Upserts one metadata row. Used by: create_corpus, migrate.cpp migrate_corpus.
void set_metadata(Database& db, std::string_view key, std::string_view value);
// Reads one metadata value ("" if absent). Used by: require_v4, service.cpp, migrate.cpp, verify_operation, tests.
std::string get_metadata(Database& db, std::string_view key);
// All metadata rows in insertion order. Used by: si_operation read_operations ("info").
std::vector<std::pair<std::string, std::string>> all_metadata(Database& db);

// Opens an existing corpus and refuses databases that are not schema version 4.
// Used by: service.cpp execute and "map-register", migrate.cpp, tests.
Database open_corpus(const std::filesystem::path& path, bool writable);
// Creates a new, empty corpus file; refuses to overwrite.
// Used by: si_operation write_operations ("create-corpus"), tests.
Database create_corpus(const std::filesystem::path& path, std::string_view corpus_key, std::string_view title);
// Throws unless the database has metadata/documents tables and schema_version 4. Used by: open_corpus.
void require_v4(Database& db);

// Columns of the documents table, in creation order.
// Used by: si_operation verify_operation ("verify" column check), tests.
const std::vector<std::string>& document_columns();

}  // namespace si::core
