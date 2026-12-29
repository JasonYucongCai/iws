// si_core/include/si/core/migrate.hpp
// Public API of the legacy migration: SI v3.0.9 (SL_V3.0.x, schema_version 1) corpus.sqlite ->
// SI v4.0.0 (schema_version 4), with Section 1 renumbering (1.3-1.9 -> 1.4-1.10, pending 1.3).
// Linked to: src/migrate.cpp; service.cpp (register_migration_operations -> CLI ops `migrate`,
// `migrate-tree`); covered through the CLI by si_tests/test_core.py (MigrationTests).
#pragma once

#include <filesystem>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

#include "si/core/json.hpp"

namespace si::core {

class Registry;

// SI v3.0.9 (schema_version 1) to SI v4.0.0 (schema_version 4) conversion.
namespace migration {

// One legacy Section 1 column and the v4 column its content moves to.
struct ColumnMove {
    std::string legacy_column;
    std::string v4_column;
};

// Maps legacy Section 1 columns to v4 columns by the headings recorded in original_markdown (Section 3.2).
// Falls back to the v3.0.9 layout when the snapshot has no Section 1 headings.
// Used by: migrate_corpus (per document), tests.
std::vector<ColumnMove> legacy_column_map(std::string_view original_markdown, bool* used_default = nullptr);
// Fixed v3.0.9 -> v4 column mapping. Used by: legacy_column_map (fallback), migrate_corpus (section_history remap).
const std::vector<ColumnMove>& default_legacy_column_map();

// Renumbers local-map sub-headings to `number` (1.5 or 1.6) and ensures Source Map and Content Map headings.
// Used by: migrate_corpus, tests.
std::string migrate_local_map(std::string_view text, std::string_view number);
// Renumbers Section 1 table-of-contents entries and inserts the 1.3 and missing v4 sub-entries.
// Used by: migrate_corpus (Subsection 1.9), tests.
std::string migrate_table_of_contents(std::string_view text, bool* changed = nullptr);
// Increments the trailing number of a document version ("1.0" -> "1.1", "v9" -> "v10"; else "1").
// Used by: migrate_version_log, tests.
std::string next_document_version(std::string_view last_version);
// Appends the v4.0.0 migration row to the Document Versions and Changes table; `extra_change` is appended to the row.
// Used by: migrate_corpus (Subsection 1.10.2), tests.
std::string migrate_version_log(std::string_view table, std::string_view legacy_si_version, std::string_view date,
                                std::string_view extra_change = {});

// Body of the in-order top-level ATX heading "# <number>." in a Markdown snapshot (code fences honoured).
// Used by: migrate_corpus (Section 2 restoration), tests.
std::optional<std::string> snapshot_section_body(std::string_view markdown, int number);
// True when `fragment` (empty, or a substring after trailing-whitespace normalisation) is strictly shorter than `full`.
// Used by: migrate_corpus to detect legacy truncated Section 2 values, tests.
bool is_line_fragment(std::string_view fragment, std::string_view full);

// Arguments of one corpus migration (CLI `migrate`).
struct CorpusOptions {
    std::filesystem::path source;
    std::filesystem::path target;
    std::string corpus_key;
    bool verify_blobs = true;
};

// Migrates one corpus into a new target (written as .partial, verified, then renamed) and returns a JSON report.
// Used by: the `migrate` operation, migrate_tree, tests.
Json migrate_corpus(const CorpusOptions& options);

// Arguments of a whole-tree migration (CLI `migrate-tree`).
struct TreeOptions {
    std::filesystem::path source_root;
    std::filesystem::path target_root;
    std::string key_prefix = "SI_construct";
    std::optional<std::filesystem::path> map_path;  // register migrated corpora when set
    std::optional<std::filesystem::path> report_path;
    bool verify_blobs = true;
};

// Migrates every corpus.sqlite under source_root to the mirrored path under target_root, skipping
// already-migrated targets, optionally registering keys and writing a report. Used by: `migrate-tree`.
Json migrate_tree(const TreeOptions& options);

}  // namespace migration

// Registers the `migrate` and `migrate-tree` operations. Used by: register_core_operations (service.cpp).
void register_migration_operations(Registry& registry);

}  // namespace si::core
