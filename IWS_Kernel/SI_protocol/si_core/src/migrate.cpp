// si_core/src/migrate.cpp
// SI v3.0.9 -> SI v4.0.0 corpus migration: Section 1 column remapping by legacy headings, local-map /
// Table of Contents / version-log rewriting, Section 2 restoration from original_markdown, bulk copy
// of other tables, and post-migration checks (row counts, unchanged columns, BLOBs, integrity, FTS5).
// Linked to: include/si/core/migrate.hpp; uses schema, sqlite, protocol, classification
// (pending_classification_text), file_map, text; registered as CLI ops `migrate` / `migrate-tree`.
#include "si/core/migrate.hpp"

#include <algorithm>
#include <chrono>
#include <map>
#include <regex>
#include <stdexcept>

#include "si/core/classification.hpp"
#include "si/core/file_map.hpp"
#include "si/core/protocol.hpp"
#include "si/core/registry.hpp"
#include "si/core/schema.hpp"
#include "si/core/sqlite.hpp"
#include "si/core/text.hpp"

namespace si::core {
namespace migration {
namespace {

constexpr std::string_view kMigrationTool = "iws_si migrate (si_core, SL_V4.0.0)";

// The ten Section 1 columns of the v3.0.9 documents table (1.9.x = Version Log entries).
// Used by: legacy_column_map validation, check_legacy_source, migrate_corpus SELECT list.
const std::vector<std::string>& legacy_section1_columns() {
    static const std::vector<std::string> columns = {
        "SI_Section_1_1", "SI_Section_1_2", "SI_Section_1_3", "SI_Section_1_4", "SI_Section_1_5",
        "SI_Section_1_6", "SI_Section_1_7", "SI_Section_1_8", "SI_Section_1_9_1", "SI_Section_1_9_2",
    };
    return columns;
}

// True for a Markdown code-fence line (``` or ~~~) so headings inside code are ignored.
bool is_fence(std::string_view line) {
    line = trim(line);
    return starts_with(line, "```") || starts_with(line, "~~~");
}

// std::stoi for regex digit captures.
int to_int(std::string_view digits) { return std::stoi(std::string(digits)); }

}  // namespace

// Static v3.0.9 layout: 1.1-1.2 unchanged, 1.3-1.8 shift by one, 1.9.1/1.9.2 -> 1.10.1/1.10.2.
const std::vector<ColumnMove>& default_legacy_column_map() {
    static const std::vector<ColumnMove> moves = {
        {"SI_Section_1_1", "SI_Section_1_1"},     {"SI_Section_1_2", "SI_Section_1_2"},
        {"SI_Section_1_3", "SI_Section_1_4"},     {"SI_Section_1_4", "SI_Section_1_5"},
        {"SI_Section_1_5", "SI_Section_1_6"},     {"SI_Section_1_6", "SI_Section_1_7"},
        {"SI_Section_1_7", "SI_Section_1_8"},     {"SI_Section_1_8", "SI_Section_1_9"},
        {"SI_Section_1_9_1", "SI_Section_1_10_1"}, {"SI_Section_1_9_2", "SI_Section_1_10_2"},
    };
    return moves;
}

// Scans "## 1.k." / "### 1.9.n." headings inside "# 1." of the snapshot, maps each heading name via
// v4_column_for_heading, patches SL_V3.0.5 Version Logs without sub-headings, and enforces a one-to-one map.
// used_default reports whether the result equals default_legacy_column_map(). Called by migrate_corpus.
std::vector<ColumnMove> legacy_column_map(std::string_view original_markdown, bool* used_default) {
    static const std::regex level2(R"(^##\s+1\.(\d+)\.?\s+(.+?)\s*$)");
    static const std::regex level3(R"(^###\s+1\.(\d+)\.(\d+)\.?\s+(.+?)\s*$)");
    std::vector<ColumnMove> moves;
    bool in_fence = false;
    bool in_section1 = false;
    bool saw_version_log = false;
    for (const std::string& line : split_lines(original_markdown)) {
        if (is_fence(line)) {
            in_fence = !in_fence;
            continue;
        }
        if (in_fence) continue;
        if (starts_with(line, "# ")) {
            if (in_section1) break;
            in_section1 = starts_with(line, "# 1.");
            continue;
        }
        if (!in_section1) continue;
        std::smatch match;
        std::string legacy;
        std::string heading;
        if (std::regex_match(line, match, level2)) {
            const int k = to_int(match[1].str());
            if (k == 9 && iequals_ascii(trim(match[2].str()), "Version Log")) saw_version_log = true;
            if (k < 1 || k > 8) continue;
            legacy = "SI_Section_1_" + std::to_string(k);
            heading = match[2].str();
        } else if (std::regex_match(line, match, level3)) {
            if (match[1].str() != "9") continue;
            legacy = "SI_Section_1_9_" + match[2].str();
            heading = match[3].str();
        } else {
            continue;
        }
        const auto column = v4_column_for_heading(heading);
        if (!column) throw std::runtime_error("Unrecognized legacy Section 1 heading: " + line);
        moves.push_back({legacy, *column});
    }
    if (moves.empty()) {
        if (used_default) *used_default = true;
        return default_legacy_column_map();
    }
    // SL_V3.0.5 snapshots (CFA) render the Version Log without its 1.9.1 / 1.9.2 sub-headings.
    const bool has_version_entries = std::any_of(moves.begin(), moves.end(), [](const ColumnMove& m) {
        return starts_with(m.legacy_column, "SI_Section_1_9_");
    });
    if (saw_version_log && !has_version_entries) {
        moves.push_back({"SI_Section_1_9_1", "SI_Section_1_10_1"});
        moves.push_back({"SI_Section_1_9_2", "SI_Section_1_10_2"});
    }
    for (const auto& legacy : legacy_section1_columns()) {
        const auto count = std::count_if(moves.begin(), moves.end(), [&](const ColumnMove& m) { return m.legacy_column == legacy; });
        if (count != 1) throw std::runtime_error("Legacy Section 1 heading for " + legacy + " is missing or repeated");
    }
    for (const auto& move : moves) {
        const auto count = std::count_if(moves.begin(), moves.end(), [&](const ColumnMove& m) { return m.v4_column == move.v4_column; });
        if (count != 1) throw std::runtime_error("Two legacy headings map to " + move.v4_column);
    }
    const auto& defaults = default_legacy_column_map();
    bool same = moves.size() == defaults.size();
    for (std::size_t i = 0; same && i < moves.size(); ++i) {
        same = moves[i].legacy_column == defaults[i].legacy_column && moves[i].v4_column == defaults[i].v4_column;
    }
    if (used_default) *used_default = same;
    return moves;
}

// Rewrites "### 1.x.n." headings (outside fences) to number.n and adds missing "Source Map" /
// "Content Map" headings around the body. Called by migrate_corpus for Subsections 1.5 and 1.6.
std::string migrate_local_map(std::string_view text, std::string_view number) {
    static const std::regex heading(R"(^(#{3,6})\s+1\.\d+\.(\d+)\.?\s+(.*?)\s*$)");
    std::vector<std::string> lines = split_lines(text);
    bool in_fence = false;
    bool has_source = false;
    bool has_content = false;
    for (std::string& line : lines) {
        if (is_fence(line)) {
            in_fence = !in_fence;
            continue;
        }
        std::smatch match;
        if (in_fence || !std::regex_match(line, match, heading)) continue;
        const std::string title = match[3].str();
        if (iequals_ascii(title, "Source Map")) has_source = true;
        if (iequals_ascii(title, "Content Map")) has_content = true;
        line = match[1].str() + " " + std::string(number) + "." + match[2].str() + ". " + title;
    }
    const std::string body = trim_copy(join(lines, "\n"));
    const std::string source = "### " + std::string(number) + ".1. Source Map";
    const std::string content = "### " + std::string(number) + ".2. Content Map";
    if (has_source && has_content) return body;
    if (has_source) return body + "\n\n" + content;
    if (has_content) return source + "\n\n" + body;
    if (body.empty()) return source + "\n\n" + content;
    return source + "\n\n" + body + "\n\n" + content;
}

namespace {

// One line of a Table of Contents: either a parsed "- [n. Title](#anchor)rest" entry or a raw line.
struct TocEntry {
    bool is_entry = false;
    std::string raw;
    std::string indent;
    std::string bullet;
    std::string number;
    std::string title;
    std::string rest;
};

// Renders an entry with a freshly computed heading_slug anchor. Called by migrate_table_of_contents.
std::string toc_line(const TocEntry& e) {
    return e.indent + e.bullet + " [" + e.number + ". " + e.title + "](#" + heading_slug(e.number + ". " + e.title) +
           ")" + e.rest;
}

// New TOC entry copying the bullet style of `like`. Called by migrate_table_of_contents for inserted entries.
TocEntry make_entry(const TocEntry& like, std::string indent, std::string number, std::string title) {
    TocEntry entry;
    entry.is_entry = true;
    entry.indent = std::move(indent);
    entry.bullet = like.bullet;
    entry.number = std::move(number);
    entry.title = std::move(title);
    return entry;
}

// v4 number for a legacy "1.k" entry: by title when known (v4_number_for_heading), else shift k >= 3 by one.
std::string renumber_level2(const std::string& title, int k) {
    if (const auto n = v4_number_for_heading(title); n && std::count(n->begin(), n->end(), '.') == 1) return *n;
    return "1." + std::to_string(k >= 3 ? k + 1 : k);
}

}  // namespace

// Parses TOC entries, renumbers "1.x" entries (children follow their parent's new number), inserts
// 1.3 after 1.2, adds 1.5.x / 1.6.x / 1.10.x children when absent, and re-renders anchors.
// changed = false (text returned as is) when no Section 1 entry exists. Called by migrate_corpus.
std::string migrate_table_of_contents(std::string_view text, bool* changed) {
    static const std::regex entry_pattern(R"(^(\s*)([-*+])\s+\[(\d+(?:\.\d+)*)\.?\s+([^\]]*)\]\(([^)]*)\)(.*)$)");
    std::vector<TocEntry> entries;
    std::map<std::string, std::string> parents;
    bool any = false;
    for (const std::string& line : split_lines(text)) {
        TocEntry entry;
        entry.raw = line;
        std::smatch match;
        if (std::regex_match(line, match, entry_pattern)) {
            std::vector<std::string> parts;
            const std::string number = match[3].str();
            std::size_t start = 0;
            while (true) {
                const auto dot = number.find('.', start);
                parts.push_back(number.substr(start, dot == std::string::npos ? std::string::npos : dot - start));
                if (dot == std::string::npos) break;
                start = dot + 1;
            }
            if (parts.size() >= 2 && parts[0] == "1") {
                entry.is_entry = true;
                entry.indent = match[1].str();
                entry.bullet = match[2].str();
                entry.title = trim_copy(match[4].str());
                entry.rest = match[6].str();
                const std::string old_parent = "1." + parts[1];
                if (parts.size() == 2) {
                    entry.number = renumber_level2(entry.title, to_int(parts[1]));
                    parents[old_parent] = entry.number;
                } else {
                    const auto n = v4_number_for_heading(entry.title);
                    if (n && parts.size() == 3 && std::count(n->begin(), n->end(), '.') == 2) {
                        entry.number = *n;
                    } else {
                        auto it = parents.find(old_parent);
                        entry.number = it != parents.end() ? it->second : renumber_level2("", to_int(parts[1]));
                        for (std::size_t i = 2; i < parts.size(); ++i) entry.number += "." + parts[i];
                    }
                }
                any = true;
            }
        }
        entries.push_back(std::move(entry));
    }
    if (changed) *changed = any;
    if (!any) return std::string(text);

    // Iterator to the entry numbered `number`, or entries.end().
    const auto find_number = [&](std::string_view number) {
        return std::find_if(entries.begin(), entries.end(),
                            [&](const TocEntry& e) { return e.is_entry && e.number == number; });
    };
    // Whether any entry is numbered below `number` (e.g. 1.5.1 under 1.5).
    const auto has_children = [&](std::string_view number) {
        const std::string prefix = std::string(number) + ".";
        return std::any_of(entries.begin(), entries.end(),
                           [&](const TocEntry& e) { return e.is_entry && starts_with(e.number, prefix); });
    };

    if (find_number("1.3") == entries.end()) {
        auto anchor = find_number("1.2");
        if (anchor == entries.end()) anchor = find_number("1.1");
        if (anchor != entries.end()) {
            const TocEntry like = *anchor;
            auto position = anchor + 1;
            while (position != entries.end() && position->is_entry && starts_with(position->number, like.number + ".")) ++position;
            entries.insert(position, make_entry(like, like.indent, "1.3", "Scientific Classification"));
        } else {
            auto first = std::find_if(entries.begin(), entries.end(), [](const TocEntry& e) { return e.is_entry; });
            const TocEntry like = *first;
            entries.insert(first, make_entry(like, like.indent, "1.3", "Scientific Classification"));
        }
    }

    const std::pair<std::string_view, std::pair<std::string_view, std::string_view>> children[] = {
        {"1.5", {"Source Map", "Content Map"}},
        {"1.6", {"Source Map", "Content Map"}},
        {"1.10", {"Scientific Infrastructure Version", "Document Versions and Changes"}},
    };
    for (const auto& [parent, names] : children) {
        auto it = find_number(parent);
        if (it == entries.end() || has_children(parent)) continue;
        const TocEntry like = *it;
        const std::string indent = like.indent + "  ";
        const std::string p(parent);
        auto position = entries.insert(it + 1, make_entry(like, indent, p + ".1", std::string(names.first)));
        entries.insert(position + 1, make_entry(like, indent, p + ".2", std::string(names.second)));
    }

    std::vector<std::string> lines;
    for (const auto& entry : entries) lines.push_back(entry.is_entry ? toc_line(entry) : entry.raw);
    return join(lines, "\n");
}

// Keeps an optional v/V prefix and increments the trailing digit run; returns "1" when there is none
// (or it is too long to parse). Called by migrate_version_log.
std::string next_document_version(std::string_view last_version) {
    std::string version = trim_copy(last_version);
    std::string prefix;
    if (!version.empty() && (version.front() == 'v' || version.front() == 'V')) {
        prefix = version.substr(0, 1);
        version.erase(0, 1);
    }
    std::size_t end = version.size();
    std::size_t start = end;
    while (start > 0 && version[start - 1] >= '0' && version[start - 1] <= '9') --start;
    if (start == end) return "1";
    if (end - start > 18) return "1";
    const long long next = std::stoll(version.substr(start, end - start)) + 1;
    return prefix + version.substr(0, start) + std::to_string(next);
}

// Finds the last Markdown table row (and its version cell), then inserts the migration row after it;
// creates a new table when none exists. Called by migrate_corpus for Subsection 1.10.2.
std::string migrate_version_log(std::string_view table, std::string_view legacy_si_version, std::string_view date,
                                std::string_view extra_change) {
    std::vector<std::string> lines = split_lines(trim(table));
    std::optional<std::size_t> last_row;
    std::string last_version;
    std::size_t table_lines = 0;
    for (std::size_t i = 0; i < lines.size(); ++i) {
        const std::string_view line = trim(lines[i]);
        if (!starts_with(line, "|")) continue;
        ++table_lines;
        last_row = i;
        const bool separator = line.find_first_not_of("|-: ") == std::string_view::npos;
        if (separator || table_lines == 1) continue;
        std::string_view cell = line.substr(1);
        cell = trim(cell.substr(0, cell.find('|')));
        last_version = std::string(cell);
    }
    const std::string old = trim_copy(legacy_si_version).empty() ? std::string("SL_V3.0.9") : trim_copy(legacy_si_version);
    const std::string change = "SI v4.0.0 migration from " + old +
                               ": added pending Subsection 1.3 (Scientific Classification); renumbered Subsections "
                               "1.3-1.9 as 1.4-1.10" +
                               (extra_change.empty() ? std::string(".") : "; " + std::string(extra_change) + ".");
    if (!last_row) {
        std::string result = trim_copy(table);
        if (!result.empty()) result += "\n\n";
        result += "| Version | Date | Changes |\n| --- | --- | --- |\n| 1 | " + std::string(date) + " | " + change + " |";
        return result;
    }
    const std::string row = "| " + (last_version.empty() ? std::string("1") : next_document_version(last_version)) +
                            " | " + std::string(date) + " | " + change + " |";
    lines.insert(lines.begin() + static_cast<std::ptrdiff_t>(*last_row + 1), row);
    return join(lines, "\n");
}

// Walks "# n." headings in ascending order (1, 2, 3, ...) outside fences, so stray "# 2." lines inside a
// section are not taken as boundaries. Called by migrate_corpus with number 2.
std::optional<std::string> snapshot_section_body(std::string_view markdown, int number) {
    static const std::regex top(R"(^# (\d+)\. .*$)");
    const std::vector<std::string> lines = split_lines(markdown);
    bool in_fence = false;
    int next = 1;
    std::optional<std::size_t> start;
    std::size_t end = lines.size();
    for (std::size_t i = 0; i < lines.size(); ++i) {
        if (is_fence(lines[i])) {
            in_fence = !in_fence;
            continue;
        }
        std::smatch match;
        if (in_fence || !std::regex_match(lines[i], match, top) || to_int(match[1].str()) != next) continue;
        if (start) {
            end = i;
            break;
        }
        if (next == number) start = i + 1;
        ++next;
    }
    if (!start) return std::nullopt;
    std::vector<std::string> body(lines.begin() + static_cast<std::ptrdiff_t>(*start),
                                  lines.begin() + static_cast<std::ptrdiff_t>(end));
    return trim_copy(join(body, "\n"));
}

// Compares after trimming and stripping trailing spaces/tabs per line. Called by migrate_corpus.
bool is_line_fragment(std::string_view fragment, std::string_view full) {
    // Trim the text and strip trailing whitespace on every line before comparing.
    const auto normalize = [](std::string_view text) {
        std::vector<std::string> lines = split_lines(trim(text));
        for (auto& line : lines) {
            while (!line.empty() && (line.back() == ' ' || line.back() == '\t')) line.pop_back();
        }
        return join(lines, "\n");
    };
    const std::string part = normalize(fragment);
    const std::string whole = normalize(full);
    if (whole.empty() || part.size() >= whole.size()) return false;
    return part.empty() || whole.find(part) != std::string::npos;
}

namespace {

// Row count of schema.table, or -1 when the table does not exist. Called by migrate_corpus row-count check.
std::int64_t table_count(Database& db, std::string_view schema, std::string_view table) {
    if (!db.table_exists(table, schema)) return -1;
    return db.scalar_int("SELECT count(*) FROM " + quote_identifier(schema) + "." + quote_identifier(table));
}

// JSON array of at most `limit` strings (caps warnings / restored IDs in the migration report).
Json string_list(const std::vector<std::string>& items, std::size_t limit) {
    Json json = Json::array();
    for (std::size_t i = 0; i < items.size() && i < limit; ++i) json.push_back(items[i]);
    return json;
}

// Verifies the attached "legacy" database is a schema_version 1 SI corpus with all legacy Section 1
// columns; rejects v4 sources. Called by migrate_corpus after attach_read_only.
void check_legacy_source(Database& db) {
    if (!db.table_exists("metadata", "legacy") || !db.table_exists("documents", "legacy")) {
        throw std::runtime_error("Source is not an SI corpus (missing metadata or documents)");
    }
    const std::string version =
        db.scalar_text("SELECT value FROM legacy.metadata WHERE key = 'schema_version'");
    if (version == kSchemaVersion) throw std::runtime_error("Source corpus is already SI v4.0.0 (schema_version 4)");
    if (version != "1") throw std::runtime_error("Unsupported source schema_version: '" + version + "'");
    const auto columns = db.columns("documents", "legacy");
    for (const auto& required : legacy_section1_columns()) {
        if (std::find(columns.begin(), columns.end(), required) == columns.end()) {
            throw std::runtime_error("Source documents table lacks " + required);
        }
    }
}

}  // namespace

// Creates target.partial with the v4 schema (create_corpus_schema), attaches the source read-only, rewrites
// metadata and every document's Section 1 (pending 1.3 via pending_classification_text), copies the other
// tables, runs all checks, then renames to target; removes the partial file on any error.
// Called by the `migrate` operation, migrate_tree, tests.
Json migrate_corpus(const CorpusOptions& options) {
    const auto started = std::chrono::steady_clock::now();
    if (!std::filesystem::is_regular_file(options.source)) {
        throw std::runtime_error("Source corpus not found: " + path_to_utf8(options.source));
    }
    if (std::filesystem::exists(options.target)) {
        throw std::runtime_error("Target already exists: " + path_to_utf8(options.target));
    }
    std::filesystem::create_directories(std::filesystem::absolute(options.target).parent_path());
    std::filesystem::path partial = options.target;
    partial += ".partial";
    std::filesystem::remove(partial);

    Json report = Json::object();
    report["source"] = path_to_utf8(std::filesystem::absolute(options.source));
    report["target"] = path_to_utf8(std::filesystem::absolute(options.target));
    report["corpus_key"] = options.corpus_key;

    std::vector<std::string> warnings;
    try {
        Database db(partial, Database::Mode::Create);
        db.exec("PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF;");
        create_corpus_schema(db);
        db.attach_read_only(options.source, "legacy");
        check_legacy_source(db);

        const std::string legacy_protocol = db.scalar_text("SELECT value FROM legacy.metadata WHERE key = 'protocol'");
        const std::string legacy_key = db.scalar_text("SELECT value FROM legacy.metadata WHERE key = 'corpus_key'");
        const std::string now = utc_iso_timestamp();
        const std::string today = si_date_stamp();  // same YYYY-MM-DD-HH-mm-ss-xxxxx style as legacy version rows
        const std::string pending = pending_classification_text();
        report["legacy_corpus_key"] = legacy_key;
        report["legacy_protocol"] = legacy_protocol;

        db.exec("BEGIN");
        {
            auto copy_meta = db.prepare(
                "SELECT key, value FROM legacy.metadata WHERE key NOT IN ('schema_version', 'protocol', 'corpus_key') "
                "ORDER BY rowid");
            while (copy_meta.step()) set_metadata(db, copy_meta.column_text(0), copy_meta.column_text(1));
            set_metadata(db, "schema_version", kSchemaVersion);
            set_metadata(db, "protocol", kProtocolVersion);
            set_metadata(db, "corpus_key", options.corpus_key);
            set_metadata(db, "legacy_corpus_key", legacy_key);
            set_metadata(db, "migrated_from_protocol", legacy_protocol);
            set_metadata(db, "migrated_at_utc", now);
            set_metadata(db, "migration_tool", kMigrationTool);
            set_metadata(db, "scientific_classification_status", "pending");
        }

        std::string select = "SELECT id_i, SI_ID, original_markdown";
        for (const auto& column : legacy_section1_columns()) select += ", " + column;
        const int legacy_section2_index = static_cast<int>(legacy_section1_columns().size()) + 3;
        select += ", SI_Section_2 FROM legacy.documents ORDER BY id_i";

        std::string insert = "INSERT INTO main.documents (id_i, SI_ID";
        std::vector<std::string> v4_section1;
        for (const auto& spec : section_specs()) {
            if (starts_with(spec.column, "SI_Section_1_")) v4_section1.emplace_back(spec.column);
        }
        for (const auto& column : v4_section1) insert += ", " + column;
        insert +=
            ", SI_Section_2, SI_Section_3, SI_Section_4, SI_Section_5_1, SI_Section_5_2, source_path, source_sha256, "
            "original_markdown, is_book_index, facsimile_sha256, updated_at) SELECT id_i, SI_ID";
        for (std::size_t i = 0; i < v4_section1.size(); ++i) insert += ", ?" + std::to_string(i + 1);
        const int updated_index = static_cast<int>(v4_section1.size()) + 1;
        const int id_index = updated_index + 1;
        const int section2_index = id_index + 1;
        insert += ", COALESCE(?" + std::to_string(section2_index) +
                  ", SI_Section_2), SI_Section_3, SI_Section_4, SI_Section_5_1, SI_Section_5_2, source_path, "
                  "source_sha256, original_markdown, is_book_index, facsimile_sha256, ?" +
                  std::to_string(updated_index) + " FROM legacy.documents WHERE id_i = ?" + std::to_string(id_index);

        std::int64_t documents = 0;
        std::int64_t non_default_map = 0;
        std::int64_t toc_unchanged = 0;
        std::int64_t section2_differs = 0;
        std::map<std::string, std::int64_t> legacy_versions;
        // Legacy Section 2 values replaced from the original_markdown snapshot: SI_ID, previous value.
        std::vector<std::pair<std::string, std::string>> restored;
        {
        auto reader = db.prepare(select);
        auto writer = db.prepare(insert);
        while (reader.step()) {
            const std::int64_t id = reader.column_int(0);
            const std::string si_id = reader.column_text(1);
            const std::string original = reader.column_text(2);
            bool used_default = false;
            const auto moves = legacy_column_map(original, &used_default);
            if (!used_default) ++non_default_map;
            std::map<std::string, std::string> values;
            for (std::size_t i = 0; i < legacy_section1_columns().size(); ++i) {
                const std::string& legacy = legacy_section1_columns()[i];
                const auto move = std::find_if(moves.begin(), moves.end(),
                                               [&](const ColumnMove& m) { return m.legacy_column == legacy; });
                values[move->v4_column] = reader.column_text(static_cast<int>(i) + 3);
            }
            const std::string legacy_version = trim_copy(values["SI_Section_1_10_1"]);
            ++legacy_versions[legacy_version];
            values["SI_Section_1_3"] = pending;
            values["SI_Section_1_5"] = migrate_local_map(values["SI_Section_1_5"], "1.5");
            values["SI_Section_1_6"] = migrate_local_map(values["SI_Section_1_6"], "1.6");
            bool toc_changed = false;
            values["SI_Section_1_9"] = migrate_table_of_contents(values["SI_Section_1_9"], &toc_changed);
            if (!toc_changed) {
                ++toc_unchanged;
                if (warnings.size() < 1000) warnings.push_back(si_id + ": no Section 1 entries in Table of Contents");
            }
            values["SI_Section_1_10_1"] = std::string(kProtocolVersion);
            // Legacy importers ended Section 2 at setext-style lines ("text" followed by "=" or "-"), keeping only
            // part of the body; the original_markdown snapshot holds the complete section.
            const std::string legacy_section2 = reader.column_text(legacy_section2_index);
            std::optional<std::string> section2;
            if (const auto snapshot = snapshot_section_body(original, 2); snapshot && *snapshot != trim(legacy_section2)) {
                if (is_line_fragment(legacy_section2, *snapshot)) {
                    section2 = *snapshot;
                    restored.emplace_back(si_id, legacy_section2);
                } else {
                    ++section2_differs;
                    if (warnings.size() < 1000) warnings.push_back(si_id + ": Section 2 differs from original_markdown; kept");
                }
            }
            values["SI_Section_1_10_2"] = migrate_version_log(
                values["SI_Section_1_10_2"], legacy_version.empty() ? legacy_protocol : legacy_version, today,
                section2 ? "restored the truncated Section 2 from the original Markdown snapshot" : "");
            if (!parse_si_id(si_id).valid && warnings.size() < 1000) {
                warnings.push_back(si_id + ": " + parse_si_id(si_id).error);
            }

            writer.reset();
            for (std::size_t i = 0; i < v4_section1.size(); ++i) writer.bind(static_cast<int>(i) + 1, values[v4_section1[i]]);
            writer.bind(updated_index, now);
            writer.bind(id_index, id);
            if (section2) writer.bind(section2_index, *section2);
            else writer.bind_null(section2_index);
            writer.step();
            ++documents;
        }
        }  // statements finalized before DETACH and close

        if (db.table_exists("assets", "legacy")) {
            db.exec("INSERT INTO main.assets (path, sha256, size, archive_owner, data) "
                    "SELECT path, sha256, size, archive_owner, data FROM legacy.assets");
        }
        if (db.table_exists("preserved_files", "legacy")) {
            db.exec("INSERT INTO main.preserved_files (path, sha256, data) SELECT path, sha256, data FROM legacy.preserved_files");
        }
        if (db.table_exists("source_inventory", "legacy")) {
            db.exec("INSERT INTO main.source_inventory (path, sha256, size, kind) "
                    "SELECT path, sha256, size, kind FROM legacy.source_inventory");
        }
        if (db.table_exists("processing_runs", "legacy")) {
            db.exec("INSERT INTO main.processing_runs (id, SI_ID, run_id, summary, created_at) "
                    "SELECT id, SI_ID, run_id, summary, created_at FROM legacy.processing_runs");
        }
        if (db.table_exists("section_history", "legacy")) {
            std::string remap = "CASE section";
            for (const auto& move : default_legacy_column_map()) {
                remap += " WHEN '" + move.legacy_column + "' THEN '" + move.v4_column + "'";
            }
            remap += " ELSE section END";
            db.exec("INSERT INTO main.section_history (id, SI_ID, section, previous_value, created_at) "
                    "SELECT id, SI_ID, " + remap + ", previous_value, created_at FROM legacy.section_history");
        }
        {
            auto history = db.prepare("INSERT INTO main.section_history (SI_ID, section, previous_value, created_at) "
                                      "VALUES (?1, 'SI_Section_2', ?2, ?3)");
            for (const auto& [si_id, previous] : restored) {
                history.reset();
                history.bind(1, si_id).bind(2, previous).bind(3, now);
                history.step();
            }
        }
        db.exec("INSERT INTO main.documents_fts(documents_fts) VALUES('optimize')");
        db.exec("COMMIT");

        Json counts = Json::object();
        bool counts_ok = true;
        for (const char* table : {"documents", "assets", "preserved_files", "source_inventory", "processing_runs",
                                  "section_history"}) {
            const std::int64_t before = table_count(db, "legacy", table);
            const std::int64_t after = table_count(db, "main", table);
            const std::int64_t added =
                std::string_view(table) == "section_history" ? static_cast<std::int64_t>(restored.size()) : 0;
            if (before >= 0 ? before + added != after : added != after) counts_ok = false;
            counts[table] = Json::object({{"legacy", before}, {"migrated", after}});
        }
        if (!counts_ok) throw std::runtime_error("Row counts differ after migration: " + counts.dump());

        // A changed Section 2 is accepted only when its legacy value is kept in section_history.
        std::string unchanged =
            "SELECT count(*) FROM main.documents m JOIN legacy.documents l ON l.id_i = m.id_i WHERE "
            "m.SI_ID IS NOT l.SI_ID OR (m.SI_Section_2 IS NOT l.SI_Section_2 AND NOT EXISTS (SELECT 1 FROM "
            "main.section_history h WHERE h.SI_ID = m.SI_ID AND h.section = 'SI_Section_2' AND h.previous_value = "
            "l.SI_Section_2)) OR m.SI_Section_3 IS NOT l.SI_Section_3 OR "
            "m.SI_Section_4 IS NOT l.SI_Section_4 OR m.SI_Section_5_1 IS NOT l.SI_Section_5_1 OR "
            "m.source_path IS NOT l.source_path OR m.source_sha256 IS NOT l.source_sha256 OR "
            "m.original_markdown IS NOT l.original_markdown OR m.is_book_index IS NOT l.is_book_index OR "
            "m.facsimile_sha256 IS NOT l.facsimile_sha256";
        if (options.verify_blobs) unchanged += " OR m.SI_Section_5_2 IS NOT l.SI_Section_5_2";
        if (const auto mismatches = db.scalar_int(unchanged)) {
            throw std::runtime_error(std::to_string(mismatches) + " documents changed in unchanged columns");
        }
        if (non_default_map == 0) {
            const auto moved = db.scalar_int(
                "SELECT count(*) FROM main.documents m JOIN legacy.documents l ON l.id_i = m.id_i WHERE "
                "m.SI_Section_1_1 IS NOT l.SI_Section_1_1 OR m.SI_Section_1_2 IS NOT l.SI_Section_1_2 OR "
                "m.SI_Section_1_4 IS NOT l.SI_Section_1_3 OR m.SI_Section_1_7 IS NOT l.SI_Section_1_6 OR "
                "m.SI_Section_1_8 IS NOT l.SI_Section_1_7");
            if (moved) throw std::runtime_error(std::to_string(moved) + " documents changed in moved Section 1 entries");
        }
        if (options.verify_blobs) {
            const auto assets = db.table_exists("assets", "legacy")
                                    ? db.scalar_int("SELECT count(*) FROM main.assets m JOIN legacy.assets l ON l.path = m.path "
                                                    "WHERE m.data IS NOT l.data OR m.sha256 IS NOT l.sha256 OR "
                                                    "m.archive_owner IS NOT l.archive_owner")
                                    : 0;
            const auto preserved = db.table_exists("preserved_files", "legacy")
                                       ? db.scalar_int("SELECT count(*) FROM main.preserved_files m JOIN legacy.preserved_files l "
                                                       "ON l.path = m.path WHERE m.data IS NOT l.data")
                                       : 0;
            if (assets || preserved) throw std::runtime_error("Copied assets or preserved files differ from the source");
        }
        {
            auto stmt = db.prepare("SELECT count(*) FROM main.documents WHERE SI_Section_1_10_1 <> ?1 OR SI_Section_1_3 <> ?2");
            stmt.bind(1, kProtocolVersion).bind(2, pending);
            stmt.step();
            if (stmt.column_int(0)) throw std::runtime_error("Documents lack the v4 version or pending classification");
        }
        db.detach("legacy");
        const std::string integrity = db.scalar_text("PRAGMA main.integrity_check");
        if (integrity != "ok") throw std::runtime_error("integrity_check: " + integrity);
        db.exec("INSERT INTO documents_fts(documents_fts) VALUES('integrity-check')");
        db.exec("PRAGMA journal_mode = DELETE");
        db.close();

        std::filesystem::rename(partial, options.target);

        Json versions = Json::object();
        for (const auto& [version, count] : legacy_versions) versions[version.empty() ? "(empty)" : version] = count;
        report["documents"] = documents;
        report["tables"] = std::move(counts);
        report["legacy_si_versions"] = std::move(versions);
        report["heading_remapped_documents"] = non_default_map;
        report["toc_without_section1_entries"] = toc_unchanged;
        {
            std::vector<std::string> restored_ids;
            for (const auto& item : restored) restored_ids.push_back(item.first);
            report["section2_restored_from_original"] = static_cast<std::int64_t>(restored.size());
            report["section2_restored_documents"] = string_list(restored_ids, 50);
            report["section2_differs_kept"] = section2_differs;
        }
        report["warning_count"] = static_cast<std::int64_t>(warnings.size());
        report["warnings"] = string_list(warnings, 50);
        report["checks"] = Json::object({{"row_counts", true},
                                         {"unchanged_columns", true},
                                         {"blobs_compared", options.verify_blobs},
                                         {"integrity_check", integrity},
                                         {"fts_integrity", true}});
    } catch (...) {
        std::error_code ec;
        std::filesystem::remove(partial, ec);
        throw;
    }
    report["duration_ms"] = static_cast<std::int64_t>(
        std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::steady_clock::now() - started).count());
    return report;
}

// Finds legacy corpus.sqlite files (sorted), derives key_prefix/<relative dir> keys, migrates or verifies
// existing targets by document count, registers them in the FileMap when map_path is set, and writes the
// summary to report_path (never overwriting). Per-corpus failures are reported, not thrown. Called by `migrate-tree`.
Json migrate_tree(const TreeOptions& options) {
    if (!std::filesystem::is_directory(options.source_root)) {
        throw std::runtime_error("Source root not found: " + path_to_utf8(options.source_root));
    }
    std::vector<std::filesystem::path> sources;
    for (const auto& item : std::filesystem::recursive_directory_iterator(options.source_root)) {
        if (item.is_regular_file() && item.path().filename() == "corpus.sqlite") sources.push_back(item.path());
    }
    std::sort(sources.begin(), sources.end());

    std::optional<FileMap> map;
    if (options.map_path) map.emplace(*options.map_path, true);

    Json results = Json::array();
    std::int64_t migrated = 0, skipped = 0, failed = 0, documents = 0;
    for (const auto& source : sources) {
        const auto relative = std::filesystem::relative(source.parent_path(), options.source_root);
        const std::string rel = generic_utf8(relative);
        const std::string key = rel == "." || rel.empty() ? options.key_prefix : options.key_prefix + "/" + rel;
        const auto target = options.target_root / relative / "corpus.sqlite";
        Json entry = Json::object({{"corpus_key", key}, {"source", path_to_utf8(source)}, {"target", path_to_utf8(target)}});
        try {
            std::int64_t count = 0;
            std::string title;
            if (std::filesystem::exists(target)) {
                Database existing = open_corpus(target, false);
                Database legacy(source, Database::Mode::ReadOnly);
                count = existing.scalar_int("SELECT count(*) FROM documents");
                if (count != legacy.scalar_int("SELECT count(*) FROM documents")) {
                    throw std::runtime_error("Target exists with a different document count; remove it to re-migrate");
                }
                title = get_metadata(existing, "corpus_title");
                entry["status"] = "skipped";
                ++skipped;
            } else {
                CorpusOptions corpus{source, target, key, options.verify_blobs};
                Json report = migrate_corpus(corpus);
                count = report["documents"].as_int();
                Database created = open_corpus(target, false);
                title = get_metadata(created, "corpus_title");
                entry["status"] = "migrated";
                entry["report"] = std::move(report);
                ++migrated;
            }
            documents += count;
            entry["documents"] = count;
            if (map) map->register_corpus(key, target, title.empty() ? rel : title, count);
        } catch (const std::exception& error) {
            entry["status"] = "failed";
            entry["error"] = error.what();
            ++failed;
        }
        results.push_back(std::move(entry));
    }

    Json summary = Json::object({{"source_root", path_to_utf8(std::filesystem::absolute(options.source_root))},
                                 {"target_root", path_to_utf8(std::filesystem::absolute(options.target_root))},
                                 {"protocol", std::string(kProtocolVersion)},
                                 {"completed_at_utc", utc_iso_timestamp()},
                                 {"corpora", static_cast<std::int64_t>(sources.size())},
                                 {"migrated", migrated},
                                 {"skipped", skipped},
                                 {"failed", failed},
                                 {"documents", documents},
                                 {"file_map", map ? Json(path_to_utf8(map->path())) : Json()},
                                 {"results", std::move(results)}});
    if (options.report_path) {
        write_new_file(*options.report_path, summary.dump(2) + "\n");
        summary["report"] = path_to_utf8(*options.report_path);
    }
    return summary;
}

}  // namespace migration

// Adds the `migrate` and `migrate-tree` operations (no corpus target, mutating). Called by
// register_core_operations in service.cpp.
void register_migration_operations(Registry& registry) {
    // migrate: one corpus; by default registers the new corpus key in the SI file map.
    registry.add({"migrate", "Convert one SI v3.0.9 corpus.sqlite into a new SI v4.0.0 corpus.sqlite.",
                  "--source PATH --target PATH --corpus-key KEY [--register true] [--verify-blobs true]", false, true,
                  [](OperationContext& ctx, const Json& args) {
                      migration::CorpusOptions options;
                      options.source = utf8_to_path(arg_string(args, "source"));
                      options.target = utf8_to_path(arg_string(args, "target"));
                      options.corpus_key = arg_string(args, "corpus_key");
                      options.verify_blobs = arg_bool(args, "verify_blobs", true);
                      Json report = migration::migrate_corpus(options);
                      if (arg_bool(args, "register", true)) {
                          FileMap map(FileMap::discover(ctx.map_path), true);
                          Database created = open_corpus(options.target, false);
                          map.register_corpus(options.corpus_key, options.target, get_metadata(created, "corpus_title"),
                                              report["documents"].as_int());
                          report["file_map"] = path_to_utf8(map.path());
                      }
                      return report;
                  }});
    // migrate-tree: every corpus under --source-root; registration and report are optional.
    registry.add({"migrate-tree",
                  "Convert every corpus.sqlite below a legacy root, mirroring relative paths and registering corpus keys.",
                  "--source-root DIR --target-root DIR [--key-prefix SI_construct] [--register true] [--report PATH] "
                  "[--verify-blobs true]",
                  false, true, [](OperationContext& ctx, const Json& args) {
                      migration::TreeOptions options;
                      options.source_root = utf8_to_path(arg_string(args, "source_root"));
                      options.target_root = utf8_to_path(arg_string(args, "target_root"));
                      options.key_prefix = arg_optional_string(args, "key_prefix").value_or("SI_construct");
                      options.verify_blobs = arg_bool(args, "verify_blobs", true);
                      if (arg_bool(args, "register", true)) options.map_path = FileMap::discover(ctx.map_path);
                      if (auto report = arg_optional_string(args, "report")) options.report_path = utf8_to_path(*report);
                      return migration::migrate_tree(options);
                  }});
}

}  // namespace si::core
