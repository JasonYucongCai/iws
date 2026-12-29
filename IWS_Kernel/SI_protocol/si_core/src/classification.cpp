// si_core/src/classification.cpp
// Implementation of the Subsection 1.3 classification model (protocol Section 2.2.3): line parsing,
// canonical formatting, pending defaults, JSON mapping, and Standards-backed validation.
// Linked to: classification.hpp, standards.hpp/.cpp (ISCED/CIP/EQF/Bloom/ESCO lookups), text.hpp helpers;
// called from si_operation read/write/verify operations and migrate.cpp.
#include "si/core/classification.hpp"

#include <regex>

#include "si/core/text.hpp"

namespace si::core {
namespace {

// Maps a field index (protocol order) to the matching Classification member; nullptr if out of range.
// Used by: parse_classification, pending_classification, classification_from_json, field_value.
std::string* field_slot(Classification& value, std::size_t index) {
    switch (index) {
        case 0: return &value.isced_f;
        case 1: return &value.nces_cip;
        case 2: return &value.knowledge_level;
        case 3: return &value.cognitive_difficulty;
        case 4: return &value.competency;
        case 5: return &value.job_responsibility;
        default: return nullptr;
    }
}

// Read-only accessor over field_slot. Used by: format_classification, is_pending, classification_to_json.
const std::string& field_value(const Classification& value, std::size_t index) {
    return *field_slot(const_cast<Classification&>(value), index);
}

// snake_case JSON keys in protocol field order; used by classification_from_json / classification_to_json.
const char* const kJsonKeys[] = {"isced_f_2013", "nces_cip_2020", "knowledge_level",
                                 "cognitive_difficulty", "competency", "job_responsibility"};

// Trims a value and strips one surrounding pair of backticks. Used by: parse_classification, classification_from_json.
std::string unquote(std::string_view raw) {
    std::string_view text = trim(raw);
    if (text.size() >= 2 && text.front() == '`' && text.back() == '`') text = trim(text.substr(1, text.size() - 2));
    return std::string(text);
}

// True for "Not applicable"/"Not assessed", which skip code validation. Used by: format/validate_classification.
bool is_placeholder(std::string_view value) { return value == kNotApplicable || value == kNotAssessed; }

// The first four fields (codes/levels) are backtick-quoted when formatted. Used by: format_classification.
bool quoted_field(std::size_t index) { return index <= 3; }

}  // namespace

// Static list of the six field display names. Called by: parse/format_classification, classification_from_json.
const std::vector<std::string_view>& classification_field_names() {
    static const std::vector<std::string_view> names = {
        "ISCED-F 2013", "NCES CIP 2020", "Knowledge level", "Cognitive difficulty", "Competency", "Job responsibility",
    };
    return names;
}

// Case-insensitive match of "- Name: value" lines; every field must appear exactly once.
// Called by: validate_classification, si_operation read_operations. Uses: text.hpp split_lines/trim/iequals_ascii.
ParsedClassification parse_classification(std::string_view text) {
    ParsedClassification parsed;
    const auto& names = classification_field_names();
    std::vector<bool> seen(names.size(), false);
    for (const std::string& raw_line : split_lines(text)) {
        std::string_view line = trim(raw_line);
        if (line.empty()) continue;
        if (!starts_with(line, "- ")) {
            parsed.errors.push_back("Unrecognized Subsection 1.3 line: " + std::string(line));
            continue;
        }
        line.remove_prefix(2);
        const auto colon = line.find(':');
        bool matched = false;
        if (colon != std::string_view::npos) {
            const std::string_view name = trim(line.substr(0, colon));
            for (std::size_t i = 0; i < names.size(); ++i) {
                if (!iequals_ascii(name, names[i])) continue;
                matched = true;
                if (seen[i]) parsed.errors.push_back("Duplicate field: " + std::string(names[i]));
                seen[i] = true;
                *field_slot(parsed.value, i) = unquote(line.substr(colon + 1));
            }
        }
        if (!matched) parsed.errors.push_back("Unrecognized Subsection 1.3 field: " + std::string(line));
    }
    for (std::size_t i = 0; i < names.size(); ++i) {
        if (!seen[i]) parsed.errors.push_back("Missing field: " + std::string(names[i]));
    }
    return parsed;
}

// Emits one "- Name: value" line per field, newline-separated, no trailing newline.
// Called by: pending_classification_text, si_operation write_operations ("set-classification").
std::string format_classification(const Classification& value) {
    const auto& names = classification_field_names();
    std::string text;
    for (std::size_t i = 0; i < names.size(); ++i) {
        const std::string& field = field_value(value, i);
        if (i) text += '\n';
        text += "- ";
        text += names[i];
        text += ": ";
        if (quoted_field(i) && !is_placeholder(field)) {
            text += '`' + field + '`';
        } else {
            text += field;
        }
    }
    return text;
}

// ISCED-F "9999" plus "Not assessed" for the remaining five fields. Called by: pending_classification_text.
Classification pending_classification() {
    Classification value;
    value.isced_f = std::string(kUnknownIsced);
    for (std::size_t i = 1; i < 6; ++i) *field_slot(value, i) = std::string(kNotAssessed);
    return value;
}

// Formatted pending classification. Called by: migrate.cpp, si_operation write/read/verify operations.
std::string pending_classification_text() { return format_classification(pending_classification()); }

// Compares against the pending defaults field by field. Called by: validate_classification.
bool is_pending(const Classification& value) {
    if (value.isced_f != kUnknownIsced) return false;
    for (std::size_t i = 1; i < 6; ++i) {
        if (field_value(value, i) != kNotAssessed) return false;
    }
    return true;
}

// Looks up each field by snake_case key, then display name; non-string values are stored as dumped JSON.
// Called by: si_operation write_operations ("set-classification").
Classification classification_from_json(const Json& args) {
    Classification value;
    const auto& names = classification_field_names();
    for (std::size_t i = 0; i < names.size(); ++i) {
        const Json* item = args.find(kJsonKeys[i]);
        if (!item) item = args.find(names[i]);
        if (!item) throw JsonError("Missing classification field: " + std::string(kJsonKeys[i]));
        *field_slot(value, i) = item->is_string() ? unquote(item->as_string()) : item->dump();
    }
    return value;
}

// Builds {isced_f_2013, nces_cip_2020, ...}. Called by: si_operation read_operations ("classification").
Json classification_to_json(const Classification& value) {
    Json json = Json::object();
    for (std::size_t i = 0; i < 6; ++i) json[kJsonKeys[i]] = field_value(value, i);
    return json;
}

// {ok, pending, errors[], warnings[]}. Called by: si_operation read_operations and write_operations responses.
Json ClassificationCheck::to_json() const {
    Json json = Json::object();
    json["ok"] = ok;
    json["pending"] = pending;
    Json errs = Json::array();
    for (const auto& e : errors) errs.push_back(e);
    Json warns = Json::array();
    for (const auto& w : warnings) warns.push_back(w);
    json["errors"] = std::move(errs);
    json["warnings"] = std::move(warns);
    return json;
}

// Parse errors plus per-field checks: ISCED-F detailed code, current NCES CIP NN.NNNN, EQF 1-8, Bloom level,
// non-empty competency/job; unknown ESCO URIs are only warnings. Uses: Standards lookups (standards.hpp).
// Called by: si_operation write/read/verify operations (tested via si_tests/test_core.py).
ClassificationCheck validate_classification(std::string_view text, const Standards& standards) {
    ClassificationCheck check;
    ParsedClassification parsed = parse_classification(text);
    check.errors = parsed.errors;
    const Classification& v = parsed.value;

    if (!(v.isced_f.size() == 4 && is_digits(v.isced_f) && standards.isced_label(v.isced_f))) {
        check.errors.push_back("ISCED-F 2013 must be a detailed field code from isced_f_2013.json: " + v.isced_f);
    }

    if (!is_placeholder(v.nces_cip)) {
        static const std::regex cip_pattern(R"(\d{2}\.\d{4})");
        const auto* entry = standards.cip(v.nces_cip);
        if (!std::regex_match(v.nces_cip, cip_pattern) || !entry) {
            check.errors.push_back("NCES CIP 2020 must be a six-digit code (NN.NNNN) from nces_cip_2020.json: " +
                                   v.nces_cip);
        } else if (!entry->current) {
            check.errors.push_back("NCES CIP 2020 code is not current (" + entry->action + "): " + v.nces_cip);
        }
    }

    if (!is_placeholder(v.knowledge_level)) {
        const bool valid = v.knowledge_level.size() == 1 && is_digits(v.knowledge_level) &&
                           standards.eqf_knowledge(v.knowledge_level[0] - '0');
        if (!valid) check.errors.push_back("Knowledge level must be an EQF level from 1 to 8: " + v.knowledge_level);
    }

    if (!is_placeholder(v.cognitive_difficulty)) {
        bool found = false;
        for (const auto& level : standards.bloom_levels()) {
            if (level == v.cognitive_difficulty) found = true;
        }
        if (!found) {
            check.errors.push_back("Cognitive difficulty must be a revised Bloom's Taxonomy level: " +
                                   v.cognitive_difficulty);
        }
    }

    if (v.competency.empty()) check.errors.push_back("Competency must not be empty");
    if (v.job_responsibility.empty()) check.errors.push_back("Job responsibility must not be empty");

    if (!is_placeholder(v.competency)) {
        static const std::regex esco_pattern(R"(https?://data\.europa\.eu/esco/[^\s)>\]`'",;]+)");
        for (auto it = std::sregex_iterator(v.competency.begin(), v.competency.end(), esco_pattern);
             it != std::sregex_iterator(); ++it) {
            if (!standards.esco_uri_known(it->str())) {
                check.warnings.push_back("ESCO URI is not in the local knowledge-concept subset: " + it->str());
            }
        }
    }

    check.pending = check.errors.empty() && is_pending(v);
    check.ok = check.errors.empty();
    return check;
}

}  // namespace si::core
