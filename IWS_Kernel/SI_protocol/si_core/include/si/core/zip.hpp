// si_core/include/si/core/zip.hpp
// Minimal stored (uncompressed) ZIP writer/reader for the Section 5.2 "Source Pages" facsimile BLOB
// (protocol Section 2.4.3), plus directory packing/extraction with path-traversal checks.
// Linked to: src/zip.cpp (uses crypto.hpp crc32, text.hpp file I/O); used by si_operation
// write_operations (pack), read_operations/markdown/verify_operation (read/extract), crypto.cpp, tests.
#pragma once

#include <cstdint>
#include <filesystem>
#include <string>
#include <vector>

namespace si::core {

// One archive member: relative name and raw bytes.
struct ZipEntry {
    std::string name;  // relative, '/'-separated
    std::vector<std::uint8_t> data;
};

// Section 2.4.3 facsimile BLOBs are uncompressed (stored) ZIP archives.
// zip_store builds one (used by: write_operations, crypto.cpp, tests); zip_read parses and CRC-checks
// one (used by: read_operations, markdown, verify_operation, crypto.cpp, tests).
std::vector<std::uint8_t> zip_store(const std::vector<ZipEntry>& entries);
std::vector<ZipEntry> zip_read(const std::vector<std::uint8_t>& archive);
// Rejects absolute paths, drive letters, and '..' components.
// Used by: zip_store, zip_extract, tests.
bool is_safe_relative_path(const std::string& name);
// Collects files under a directory as archive entries, with source_facsimiles.md first.
// Used by: write_operations (packing a facsimile directory into Section 5.2).
std::vector<ZipEntry> zip_entries_from_directory(const std::filesystem::path& directory);
// Writes entries below a new or empty directory; returns the written relative names.
// Used by: read_operations (extracting Section 5.2 facsimiles).
std::vector<std::string> zip_extract(const std::vector<ZipEntry>& entries, const std::filesystem::path& directory);

}  // namespace si::core
