// si_core/src/protocol.cpp
// Implementation of the SI v4.0.0 section table (protocol Section 3.2), Section 1 heading-to-number
// mapping (incl. v3.0.9 aliases), and SI_ID parsing/generation (protocol Section 2).
// Linked to: include/si/core/protocol.hpp; uses text.hpp (string helpers) and crypto.hpp (random IDs, date stamp).
#include "si/core/protocol.hpp"

#include <regex>

#include "si/core/crypto.hpp"
#include "si/core/text.hpp"

namespace si::core {

// Static table of every v4 entry: column, number, heading, Markdown depth, BLOB flag.
// Single source of truth for schema, Markdown, and migration column order.
const std::vector<SectionSpec>& section_specs() {
    static const std::vector<SectionSpec> specs = {
        {"SI_Section_1_1", "1.1", "Title", 2, false},
        {"SI_Section_1_2", "1.2", "Keywords", 2, false},
        {"SI_Section_1_3", "1.3", "Scientific Classification", 2, false},
        {"SI_Section_1_4", "1.4", "Abstract", 2, false},
        {"SI_Section_1_5", "1.5", "Outgoing Local Map", 2, false},
        {"SI_Section_1_6", "1.6", "Incoming Local Map", 2, false},
        {"SI_Section_1_7", "1.7", "References", 2, false},
        {"SI_Section_1_8", "1.8", "Key Data and Mathematical Equations", 2, false},
        {"SI_Section_1_9", "1.9", "Table of Contents", 2, false},
        {"SI_Section_1_10_1", "1.10.1", "Scientific Infrastructure Version", 3, false},
        {"SI_Section_1_10_2", "1.10.2", "Document Versions and Changes", 3, false},
        {"SI_Section_2", "2", "Source Extraction", 1, false},
        {"SI_Section_3", "3", "Extraction and Verification", 1, false},
        {"SI_Section_4", "4", "Post Processing", 1, false},
        {"SI_Section_5_1", "5.1", "Source References", 2, false},
        {"SI_Section_5_2", "5.2", "Source Pages", 2, true},
    };
    return specs;
}

// Linear search of section_specs() by column name. Called by normalize_section_column, v4_column_for_heading, si_operation.
const SectionSpec* find_section(std::string_view column) {
    for (const auto& spec : section_specs()) {
        if (spec.column == column) return &spec;
    }
    return nullptr;
}

// Filters out BLOB entries (5.2) from section_specs(). Called by si_operation document_store.
std::vector<std::string> text_section_columns() {
    std::vector<std::string> columns;
    for (const auto& spec : section_specs()) {
        if (!spec.blob) columns.emplace_back(spec.column);
    }
    return columns;
}

// Matches column, number, or heading (ASCII case-insensitive), then falls back to "x.y" -> SI_Section_x_y.
// Called by operations/read/write handlers to interpret user-supplied section names.
std::optional<std::string> normalize_section_column(std::string_view name) {
    std::string text = trim_copy(name);
    for (const auto& spec : section_specs()) {
        if (text == spec.column || text == spec.number || iequals_ascii(text, spec.heading)) {
            return std::string(spec.column);
        }
    }
    std::string candidate = "SI_Section_" + replace_all(text, ".", "_");
    if (find_section(candidate)) return candidate;
    return std::nullopt;
}

namespace {

// Heading name and v4 number pair for one Section 1 heading (row of kHeadingNumbers).
struct HeadingNumber {
    std::string_view heading;
    std::string_view number;
};

// Section 1 headings, including the v3.0.9 alias for 1.10.1.
const HeadingNumber kHeadingNumbers[] = {
    {"Title", "1.1"},
    {"Keywords", "1.2"},
    {"Scientific Classification", "1.3"},
    {"Abstract", "1.4"},
    {"Outgoing Local Map", "1.5"},
    {"Incoming Local Map", "1.6"},
    {"References", "1.7"},
    {"Key Data and Mathematical Equations", "1.8"},
    {"Table of Contents", "1.9"},
    {"Version Log", "1.10"},
    {"Scientific Infrastructure Version", "1.10.1"},
    {"Document Versions and Changes", "1.10.2"},
};

}  // namespace

// Case-insensitive lookup in kHeadingNumbers. Called by v4_column_for_heading, markdown, migrate.
std::optional<std::string> v4_number_for_heading(std::string_view heading) {
    const std::string_view text = trim(heading);
    for (const auto& entry : kHeadingNumbers) {
        if (iequals_ascii(text, entry.heading)) return std::string(entry.number);
    }
    return std::nullopt;
}

// Maps the heading's number to a column; returns nullopt for non-column headings ("Version Log" = 1.10).
// Called by markdown import and migrate.
std::optional<std::string> v4_column_for_heading(std::string_view heading) {
    const auto number = v4_number_for_heading(heading);
    if (!number) return std::nullopt;
    const std::string column = "SI_Section_" + replace_all(*number, ".", "_");
    if (!find_section(column)) return std::nullopt;
    return column;
}

// Trims, drops any directory part and a case-insensitive ".md" suffix. Called by parse_si_id,
// display_filename, and si_operation lookups that accept file names as SI_IDs.
std::string strip_md_extension(std::string_view name) {
    std::string text = trim_copy(name);
    const auto slash = text.find_last_of("/\\");
    if (slash != std::string::npos) text.erase(0, slash + 1);
    if (ends_with(to_lower_ascii(text), ".md")) text.resize(text.size() - 3);
    return text;
}

// Validates hash32, locates the date stamp by regex, splits sku / descriptor / random number, flags the
// tree-index descriptor, and warns on unknown sku prefixes. Called by migrate, si_operation, tests.
SiIdParts parse_si_id(std::string_view si_id) {
    SiIdParts parts;
    const std::string id = strip_md_extension(si_id);
    static const std::regex date_pattern(R"(-(\d{4}-\d{2}-\d{2}-\d{2}-\d{2}-\d{2}-\d{5})-)");
    if (id.size() < 34 || !is_hex(std::string_view(id).substr(0, 32)) || id[32] != '-') {
        parts.error = "SI_ID must start with a 32-character hexadecimal hash followed by '-'";
        return parts;
    }
    parts.hash32 = id.substr(0, 32);
    std::smatch match;
    const std::string rest = id.substr(32);
    if (!std::regex_search(rest, match, date_pattern)) {
        parts.error = "SI_ID has no YYYY-MM-DD-HH-mm-ss-xxxxx date stamp";
        return parts;
    }
    const auto date_begin = static_cast<std::size_t>(match.position(0));
    parts.unique_sku = rest.substr(1, date_begin > 0 ? date_begin - 1 : 0);
    parts.date_stamp = match[1].str();
    const std::string tail = rest.substr(date_begin + static_cast<std::size_t>(match.length(0)));
    const auto last_dash = tail.find_last_of('-');
    if (last_dash == std::string::npos) {
        parts.error = "SI_ID has no category-description, sub-index, and random-number fields";
        return parts;
    }
    parts.descriptor = tail.substr(0, last_dash);
    parts.random_number = tail.substr(last_dash + 1);
    if (parts.unique_sku.empty()) {
        parts.error = "SI_ID has an empty unique-sku";
        return parts;
    }
    if (parts.descriptor.empty()) {
        parts.error = "SI_ID has an empty category-description";
        return parts;
    }
    if (parts.random_number.size() != 10 || !is_digits(parts.random_number)) {
        parts.error = "SI_ID random-number must contain exactly 10 digits";
        return parts;
    }
    parts.tree_index = parts.descriptor == kTreeDescriptor;
    const std::string sku = to_lower_ascii(parts.unique_sku);
    if (!starts_with(sku, "isbn") && !starts_with(sku, "arxiv") && !starts_with(sku, "doi")) {
        parts.warnings.push_back("unique-sku does not start with ISBN, Arxiv, or doi");
    }
    parts.valid = true;
    return parts;
}

// Drops the 32-hex hash and dash from a valid SI_ID and appends ".md". Called by markdown export.
std::string display_filename(std::string_view si_id) {
    const std::string id = strip_md_extension(si_id);
    const SiIdParts parts = parse_si_id(id);
    if (parts.valid) return id.substr(33) + ".md";
    return id + ".md";
}

// Builds a new SI_ID from crypto random_hex/si_date_stamp/random_digits. Called by write_operations,
// read_operations, tests.
std::string new_si_id(std::string_view unique_sku, std::string_view category_description, std::string_view sub_index) {
    // Trims a field, rejects empty values, and replaces spaces and filename-unsafe characters with '-'.
    const auto clean = [](std::string_view value, std::string_view field) {
        std::string text = trim_copy(value);
        if (text.empty()) throw std::invalid_argument(std::string(field) + " is required");
        for (char& c : text) {
            if (c == ' ' || c == '/' || c == '\\' || c == ':' || c == '*' || c == '?' || c == '"' || c == '<' ||
                c == '>' || c == '|') {
                c = '-';
            }
        }
        return text;
    };
    return random_hex(16) + "-" + clean(unique_sku, "unique_sku") + "-" + si_date_stamp() + "-" +
           clean(category_description, "category_description") + "-" + clean(sub_index, "sub_index") + "-" +
           random_digits(10);
}

}  // namespace si::core
