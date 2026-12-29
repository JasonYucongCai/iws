// si_core/include/si/core/protocol.hpp
// SI v4.0.0 protocol constants and identifiers: the section table (1.1 ... 5.2, protocol Section 3.2),
// Section 1 heading lookups, and SI_ID parsing/generation (protocol Section 2).
// Linked to: src/protocol.cpp; used by schema, migrate, and si_operation (document_store, markdown, read/write/verify).
#pragma once

#include <optional>
#include <string>
#include <string_view>
#include <vector>

namespace si::core {

inline constexpr std::string_view kProtocolVersion = "SL_V4.0.0";
inline constexpr std::string_view kSchemaVersion = "4";
inline constexpr std::string_view kTreeDescriptor = "CD_level_1_tree_reference-index_0";

// One addressable SI v4.0.0 entry (Section 3.2).
struct SectionSpec {
    std::string_view column;   // SI_Section_1_4
    std::string_view number;   // 1.4
    std::string_view heading;  // Abstract
    int depth;                 // Markdown heading depth: 1 '#', 2 '##', 3 '###'
    bool blob;
};

// Text and BLOB entries in storage order (1.1 ... 1.10.2, 2, 3, 4, 5.1, 5.2).
// Used by: schema (column DDL), migrate, markdown, operations.
const std::vector<SectionSpec>& section_specs();
// Spec for an exact column name (SI_Section_x_y), or nullptr. Used by: document_store, read_operations.
const SectionSpec* find_section(std::string_view column);
// Columns of all non-BLOB sections. Used by: document_store (text reads / FTS content).
std::vector<std::string> text_section_columns();
// Accepts "1.3", "1_3", "SI_Section_1_3", or "Scientific Classification".
// Used by: operations, read_operations, write_operations (--sections / --section arguments).
std::optional<std::string> normalize_section_column(std::string_view name);
// Section 1 heading name to v4 column ("Abstract" -> SI_Section_1_4).
// Used by: markdown (import), migrate (legacy heading mapping).
std::optional<std::string> v4_column_for_heading(std::string_view heading);
// v4 number for a Section 1 heading name, including non-column headings such as "Version Log".
// Used by: v4_column_for_heading, markdown, migrate (TOC renumbering).
std::optional<std::string> v4_number_for_heading(std::string_view heading);

// Decomposed SI_ID: <hash32>-<unique-sku>-<date stamp>-<descriptor>-<random10> plus validation result.
struct SiIdParts {
    bool valid = false;
    std::string error;
    std::string hash32;
    std::string unique_sku;
    std::string date_stamp;
    std::string descriptor;  // category-description and sub-index; their boundary is not encoded.
    std::string random_number;
    bool tree_index = false;
    std::vector<std::string> warnings;
};

// Splits and validates an SI_ID (".md" and directories are stripped); errors go to SiIdParts::error.
// Used by: migrate, read_operations, write_operations, verify_operation, tests.
SiIdParts parse_si_id(std::string_view si_id);
// File name without directory or ".md" extension. Used by: parse_si_id, document_store, local_map, read/write operations.
std::string strip_md_extension(std::string_view name);
// Filename without the hash prefix, as required on the first Markdown line (Section 2.2).
// Used by: markdown (export), tests.
std::string display_filename(std::string_view si_id);
// Generates a fresh SI_ID (random hash, sanitized fields, current date stamp, 10 random digits).
// Used by: write_operations, read_operations, tests.
std::string new_si_id(std::string_view unique_sku, std::string_view category_description, std::string_view sub_index);

}  // namespace si::core
