// si_core/include/si/core/classification.hpp
// Subsection 1.3 classification model for the SI v4.0.0 kernel (protocol Section 2.2.3): parse, format,
// pending defaults, JSON conversion, and validation against the Standards reference data.
// Linked to: classification.cpp (impl), standards.hpp (code lookups), si_operation read_operations
// ("classification", "info"), write_operations ("set-classification", "set-section", "create-document"),
// verify_operation ("verify"), migrate.cpp (pending text for migrated documents).
#pragma once

#include <optional>
#include <string>
#include <string_view>
#include <vector>

#include "si/core/json.hpp"
#include "si/core/standards.hpp"

namespace si::core {

// Placeholder values allowed in Subsection 1.3; "9999" is the unknown ISCED-F code used while pending.
inline constexpr std::string_view kNotApplicable = "Not applicable";
inline constexpr std::string_view kNotAssessed = "Not assessed";
inline constexpr std::string_view kUnknownIsced = "9999";

// Subsection 1.3 fields in protocol order (Section 2.2.3).
struct Classification {
    std::string isced_f;
    std::string nces_cip;
    std::string knowledge_level;
    std::string cognitive_difficulty;
    std::string competency;
    std::string job_responsibility;
};

// Display names of the six Subsection 1.3 fields in protocol order ("ISCED-F 2013", ...).
// Used by: classification.cpp parse/format/JSON helpers.
const std::vector<std::string_view>& classification_field_names();

// Result of parse_classification: the field values plus any structural errors found.
struct ParsedClassification {
    Classification value;
    std::vector<std::string> errors;  // missing, duplicate, or unrecognized lines
};

// Parses Subsection 1.3 "- Field: value" lines (backticks stripped) and records missing/duplicate/unknown lines.
// Used by: validate_classification, si_operation read_operations ("classification", corpus summary), tests.
ParsedClassification parse_classification(std::string_view text);
// Renders a Classification as canonical Subsection 1.3 Markdown lines (codes backtick-quoted unless placeholders).
// Used by: pending_classification_text, si_operation write_operations ("set-classification"), tests.
std::string format_classification(const Classification& value);
// Builds the pending classification (ISCED-F 9999, other fields "Not assessed") for unclassified documents.
// Used by: pending_classification_text.
Classification pending_classification();
// Canonical text of pending_classification(); default Subsection 1.3 for new/migrated documents.
// Used by: migrate.cpp migrate_corpus, si_operation write_operations ("create-document"), read_operations
// ("info", corpus summary), verify_operation ("verify").
std::string pending_classification_text();
// True when every field equals the pending defaults. Used by: validate_classification.
bool is_pending(const Classification& value);
// Builds a classification from service arguments keyed by field name or snake_case keys; throws JsonError if missing.
// Used by: si_operation write_operations ("set-classification").
Classification classification_from_json(const Json& args);
// Converts a Classification to a JSON object with snake_case keys (isced_f_2013, nces_cip_2020, ...).
// Used by: si_operation read_operations ("classification").
Json classification_to_json(const Classification& value);

// Outcome of validate_classification: ok/pending flags plus error and warning messages.
struct ClassificationCheck {
    bool ok = false;
    bool pending = false;
    std::vector<std::string> errors;
    std::vector<std::string> warnings;
    // Serializes the check for service responses. Used by: si_operation read/write operations.
    Json to_json() const;
};

// Validates Subsection 1.3 text against Standards (ISCED-F, NCES CIP, EQF, Bloom, ESCO URIs; Section 2.2.3).
// Used by: si_operation write_operations (require_valid_classification, "set-classification"),
// read_operations ("classification", corpus summary), verify_operation ("verify"), tests.
ClassificationCheck validate_classification(std::string_view text, const Standards& standards);

}  // namespace si::core
