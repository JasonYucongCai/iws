// si_core/src/text.cpp
// Implementation of the kernel's UTF-8 string, path, UTC timestamp, and file I/O helpers.
// Linked to: include/si/core/text.hpp; used across si_core, si_operation, and app/main.cpp.
#include "si/core/text.hpp"

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <fstream>
#include <iterator>
#include <stdexcept>

namespace si::core {

// path -> UTF-8 via u8string (native separators). Used for JSON output and error messages.
std::string path_to_utf8(const std::filesystem::path& path) {
    const std::u8string text = path.u8string();
    return std::string(text.begin(), text.end());
}

// UTF-8 -> path via u8string so non-ASCII names survive on Windows. Used for CLI/JSON path arguments.
std::filesystem::path utf8_to_path(std::string_view text) {
    return std::filesystem::path(std::u8string(text.begin(), text.end()));
}

// path -> UTF-8 with '/' separators. Used for ZIP entry names, file-map keys, and messages.
std::string generic_utf8(const std::filesystem::path& path) {
    const std::u8string text = path.generic_u8string();
    return std::string(text.begin(), text.end());
}

// Strips ASCII spaces, tabs, CR, and LF from both ends without copying.
std::string_view trim(std::string_view text) {
    const auto space = [](char c) { return c == ' ' || c == '\t' || c == '\r' || c == '\n'; };
    while (!text.empty() && space(text.front())) text.remove_prefix(1);
    while (!text.empty() && space(text.back())) text.remove_suffix(1);
    return text;
}

// Owning version of trim().
std::string trim_copy(std::string_view text) { return std::string(trim(text)); }

// Thin wrappers over std::string_view::starts_with / ends_with (used by CLI parsing, protocol, migrate).
bool starts_with(std::string_view text, std::string_view prefix) { return text.starts_with(prefix); }

bool ends_with(std::string_view text, std::string_view suffix) { return text.ends_with(suffix); }

// Lowercases A-Z only; non-ASCII UTF-8 bytes are left unchanged.
std::string to_lower_ascii(std::string_view text) {
    std::string lower(text);
    for (char& c : lower) {
        if (c >= 'A' && c <= 'Z') c = static_cast<char>(c - 'A' + 'a');
    }
    return lower;
}

// ASCII case-insensitive equality; used for Section 1 heading matching in protocol.cpp.
bool iequals_ascii(std::string_view a, std::string_view b) { return to_lower_ascii(a) == to_lower_ascii(b); }

// Replaces every non-overlapping occurrence of from; no-op for an empty pattern.
std::string replace_all(std::string text, std::string_view from, std::string_view to) {
    if (from.empty()) return text;
    std::size_t position = 0;
    while ((position = text.find(from, position)) != std::string::npos) {
        text.replace(position, from.size(), to);
        position += to.size();
    }
    return text;
}

// Splits on LF (accepting CRLF); a trailing newline yields a final empty line.
std::vector<std::string> split_lines(std::string_view text) {
    std::vector<std::string> lines;
    std::size_t start = 0;
    while (start <= text.size()) {
        std::size_t end = text.find('\n', start);
        if (end == std::string_view::npos) end = text.size();
        std::string_view line = text.substr(start, end - start);
        if (!line.empty() && line.back() == '\r') line.remove_suffix(1);
        lines.emplace_back(line);
        if (end == text.size()) break;
        start = end + 1;
    }
    return lines;
}

// Concatenates parts with separator between them (inverse of split_lines with "\n").
std::string join(const std::vector<std::string>& parts, std::string_view separator) {
    std::string joined;
    for (std::size_t i = 0; i < parts.size(); ++i) {
        if (i) joined += separator;
        joined += parts[i];
    }
    return joined;
}

// Trims the text, then returns its first line trimmed (e.g. a title from Section 1.1).
std::string first_line(std::string_view text) {
    text = trim(text);
    const std::size_t end = text.find('\n');
    return trim_copy(text.substr(0, end));
}

// Truncates trimmed text to max_bytes, backing off continuation bytes, and appends "...".
std::string excerpt(std::string_view text, std::size_t max_bytes) {
    text = trim(text);
    if (text.size() <= max_bytes) return std::string(text);
    std::size_t cut = max_bytes;
    // Keep UTF-8 sequences intact.
    while (cut > 0 && (static_cast<unsigned char>(text[cut]) & 0xC0) == 0x80) --cut;
    return std::string(text.substr(0, cut)) + "...";
}

// True for a non-empty run of 0-9 (SI_ID random number, classification codes).
bool is_digits(std::string_view text) {
    return !text.empty() && std::all_of(text.begin(), text.end(), [](char c) { return c >= '0' && c <= '9'; });
}

// True for a non-empty run of hex digits (SI_ID hash32, local-map prefixes).
bool is_hex(std::string_view text) {
    return !text.empty() && std::all_of(text.begin(), text.end(), [](char c) {
        return (c >= '0' && c <= '9') || (c >= 'a' && c <= 'f') || (c >= 'A' && c <= 'F');
    });
}

// Lowercases ASCII, keeps alphanumerics, '-', '_', and UTF-8 bytes, turns spaces into '-', drops the rest.
// Called by markdown and migrate when building Table of Contents links.
std::string heading_slug(std::string_view heading) {
    std::string slug;
    for (unsigned char c : trim(heading)) {
        if (c >= 'A' && c <= 'Z') {
            slug += static_cast<char>(c - 'A' + 'a');
        } else if ((c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '-' || c == '_' || c >= 0x80) {
            slug += static_cast<char>(c);
        } else if (c == ' ') {
            slug += '-';
        }
    }
    return slug;
}

namespace {

// Broken-down UTC time with microsecond precision, shared by the timestamp formatters below.
struct UtcParts {
    int year, month, day, hour, minute, second;
    long long microseconds;
};

// Splits system_clock::now() into UtcParts using <chrono> calendar types.
// Called by utc_iso_timestamp, utc_date, si_date_stamp.
UtcParts utc_now() {
    using namespace std::chrono;
    const auto now = system_clock::now();
    const auto days = floor<std::chrono::days>(now);
    const year_month_day ymd{days};
    const hh_mm_ss time{floor<microseconds>(now - days)};
    return {static_cast<int>(ymd.year()),
            static_cast<int>(static_cast<unsigned>(ymd.month())),
            static_cast<int>(static_cast<unsigned>(ymd.day())),
            static_cast<int>(time.hours().count()),
            static_cast<int>(time.minutes().count()),
            static_cast<int>(time.seconds().count()),
            static_cast<long long>(time.subseconds().count())};
}

}  // namespace

// ISO 8601 UTC with milliseconds; used for created/updated timestamps and history rows.
std::string utc_iso_timestamp() {
    const UtcParts t = utc_now();
    char buffer[40];
    std::snprintf(buffer, sizeof buffer, "%04d-%02d-%02dT%02d:%02d:%02d.%03lldZ", t.year, t.month, t.day, t.hour,
                  t.minute, t.second, t.microseconds / 1000);
    return buffer;
}

// UTC calendar date "YYYY-MM-DD".
std::string utc_date() {
    const UtcParts t = utc_now();
    char buffer[16];
    std::snprintf(buffer, sizeof buffer, "%04d-%02d-%02d", t.year, t.month, t.day);
    return buffer;
}

// SI_ID date stamp (protocol Section 2.1); the 5-digit suffix is tens of microseconds.
// Called by new_si_id (protocol.cpp), migrate, write_operations.
std::string si_date_stamp() {
    const UtcParts t = utc_now();
    char buffer[40];
    std::snprintf(buffer, sizeof buffer, "%04d-%02d-%02d-%02d-%02d-%02d-%05lld", t.year, t.month, t.day, t.hour,
                  t.minute, t.second, t.microseconds / 10);
    return buffer;
}

// Reads a whole file in binary mode and drops a leading UTF-8 BOM; throws if unreadable.
// Called by standards (JSON), read/write operations (Markdown input), tests.
std::string read_text_file(const std::filesystem::path& path) {
    std::ifstream input(path, std::ios::binary);
    if (!input) throw std::runtime_error("Cannot read " + path_to_utf8(path));
    std::string data((std::istreambuf_iterator<char>(input)), std::istreambuf_iterator<char>());
    if (data.size() >= 3 && static_cast<unsigned char>(data[0]) == 0xEF &&
        static_cast<unsigned char>(data[1]) == 0xBB && static_cast<unsigned char>(data[2]) == 0xBF) {
        data.erase(0, 3);
    }
    return data;
}

// Reads a whole file as bytes; throws if unreadable. Called by zip_entries_from_directory.
std::vector<std::uint8_t> read_binary_file(const std::filesystem::path& path) {
    std::ifstream input(path, std::ios::binary);
    if (!input) throw std::runtime_error("Cannot read " + path_to_utf8(path));
    return std::vector<std::uint8_t>((std::istreambuf_iterator<char>(input)), std::istreambuf_iterator<char>());
}

namespace {

// Shared body of both write_new_file overloads: refuses existing paths, creates parent directories,
// writes in binary mode, and throws on any failure.
void write_new(const std::filesystem::path& path, const char* data, std::size_t size) {
    if (std::filesystem::exists(path)) throw std::runtime_error("Destination already exists: " + path_to_utf8(path));
    if (path.has_parent_path()) std::filesystem::create_directories(path.parent_path());
    std::ofstream output(path, std::ios::binary);
    if (!output) throw std::runtime_error("Cannot write " + path_to_utf8(path));
    output.write(data, static_cast<std::streamsize>(size));
    if (!output) throw std::runtime_error("Write failed: " + path_to_utf8(path));
}

}  // namespace

// Text overload (Markdown export in read_operations, migrate-tree report). Delegates to write_new.
void write_new_file(const std::filesystem::path& path, std::string_view data) {
    write_new(path, data.data(), data.size());
}

// Byte overload (facsimile files in zip_extract). Delegates to write_new.
void write_new_file(const std::filesystem::path& path, const std::vector<std::uint8_t>& data) {
    write_new(path, reinterpret_cast<const char*>(data.data()), data.size());
}

}  // namespace si::core
