// si_core/include/si/core/text.hpp
// UTF-8 string, path, timestamp, and file I/O helpers shared by the whole SI v4.0.0 kernel
// (all kernel strings are UTF-8; Windows paths are converted at the boundary).
// Linked to: src/text.cpp; used throughout si_core (protocol, standards, file_map, migrate, service, zip)
// and si_operation (document_store, local_map, markdown, read/write operations), plus app/main.cpp.
#pragma once

#include <cstdint>
#include <filesystem>
#include <string>
#include <string_view>
#include <vector>

namespace si::core {

// UTF-8 <-> std::filesystem::path conversions. Used by: service, file_map, migrate, schema, sqlite,
// standards, read/write operations, app/main.cpp (CLI path arguments, JSON output).
std::string path_to_utf8(const std::filesystem::path& path);
std::filesystem::path utf8_to_path(std::string_view text);
// UTF-8 with '/' separators (stable keys / archive names). Used by: file_map, migrate, standards, zip, write_operations.
std::string generic_utf8(const std::filesystem::path& path);

// ASCII string helpers (whitespace trim, prefix/suffix, case folding, replace, split/join, checks).
// Used by: protocol, classification, migrate, service, markdown, local_map, document_store, app/main.cpp.
std::string_view trim(std::string_view text);
std::string trim_copy(std::string_view text);
bool starts_with(std::string_view text, std::string_view prefix);
bool ends_with(std::string_view text, std::string_view suffix);
std::string to_lower_ascii(std::string_view text);
bool iequals_ascii(std::string_view a, std::string_view b);
std::string replace_all(std::string text, std::string_view from, std::string_view to);
// Splits on '\n' and strips a trailing '\r' per line. Used by: classification, local_map, markdown, migrate.
std::vector<std::string> split_lines(std::string_view text);
std::string join(const std::vector<std::string>& parts, std::string_view separator);
// First non-blank trimmed line. Used by: document_store, local_map, read_operations (titles/summaries).
std::string first_line(std::string_view text);
// Trimmed text cut to max_bytes on a UTF-8 boundary with "..." appended (currently no callers).
std::string excerpt(std::string_view text, std::size_t max_bytes);
// Non-empty digit / hex checks. Used by: protocol (SI_ID parsing), classification, local_map.
bool is_digits(std::string_view text);
bool is_hex(std::string_view text);

// GitHub-style heading anchor for Markdown table-of-contents links.
// Used by: markdown, migrate (Table of Contents renumbering).
std::string heading_slug(std::string_view heading);

// UTC "YYYY-MM-DDTHH:MM:SS.mmmZ" for metadata and history rows.
// Used by: schema, document_store, file_map, migrate, write_operations.
std::string utc_iso_timestamp();
// UTC "YYYY-MM-DD" (currently no callers).
std::string utc_date();
// SI Section 2.1 date stamp: YYYY-MM-DD-HH-mm-ss-xxxxx.
// Used by: protocol (new_si_id), migrate, write_operations.
std::string si_date_stamp();

// Whole-file reads; read_text_file strips a UTF-8 BOM. read_text_file used by: standards, read/write
// operations, tests; read_binary_file used by: zip_entries_from_directory.
std::string read_text_file(const std::filesystem::path& path);
std::vector<std::uint8_t> read_binary_file(const std::filesystem::path& path);
// Writes a new file and fails when the path already exists.
// Used by: zip_extract, migrate (migrate-tree report), read_operations (Markdown export to --output).
void write_new_file(const std::filesystem::path& path, std::string_view data);
void write_new_file(const std::filesystem::path& path, const std::vector<std::uint8_t>& data);

}  // namespace si::core
