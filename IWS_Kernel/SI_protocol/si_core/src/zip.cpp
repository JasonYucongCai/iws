// si_core/src/zip.cpp
// Implementation of the stored-ZIP codec for Section 5.2 facsimile BLOBs (protocol Section 2.4.3):
// local headers + central directory + EOCD, UTF-8 names, no compression, no ZIP64.
// Linked to: include/si/core/zip.hpp; uses crypto.hpp (crc32) and text.hpp (file I/O, UTF-8 paths).
#include "si/core/zip.hpp"

#include <algorithm>
#include <stdexcept>

#include "si/core/crypto.hpp"
#include "si/core/text.hpp"

namespace si::core {
namespace {

// Little-endian 16/32-bit writers for ZIP headers. Called by zip_store.
void put16(std::vector<std::uint8_t>& out, std::uint32_t value) {
    out.push_back(static_cast<std::uint8_t>(value & 0xFF));
    out.push_back(static_cast<std::uint8_t>((value >> 8) & 0xFF));
}

// Writes value as two little-endian 16-bit halves.
void put32(std::vector<std::uint8_t>& out, std::uint32_t value) {
    put16(out, value & 0xFFFF);
    put16(out, value >> 16);
}

// Bounds-checked little-endian 16-bit reader; throws on truncation. Called by zip_read.
std::uint32_t get16(const std::vector<std::uint8_t>& in, std::size_t at) {
    if (at + 2 > in.size()) throw std::runtime_error("ZIP archive is truncated");
    return static_cast<std::uint32_t>(in[at]) | (static_cast<std::uint32_t>(in[at + 1]) << 8);
}

// Bounds-checked little-endian 32-bit reader built on get16. Called by zip_read.
std::uint32_t get32(const std::vector<std::uint8_t>& in, std::size_t at) {
    return get16(in, at) | (get16(in, at + 2) << 16);
}

}  // namespace

// Path-traversal guard: no leading slash, no ':' (drive/stream), no '..' or empty components.
// Called by zip_store and zip_extract.
bool is_safe_relative_path(const std::string& name) {
    if (name.empty() || name.front() == '/' || name.front() == '\\') return false;
    if (name.find(':') != std::string::npos) return false;
    std::size_t start = 0;
    while (start <= name.size()) {
        std::size_t end = name.find_first_of("/\\", start);
        if (end == std::string::npos) end = name.size();
        const std::string part = name.substr(start, end - start);
        if (part == ".." || (part.empty() && end != name.size())) return false;
        start = end + 1;
    }
    return true;
}

// Emits a local header + data per entry (CRC via crypto crc32, fixed 1980-01-01 time for reproducible
// bytes), then the central directory and EOCD. Called by write_operations, crypto.cpp, tests.
std::vector<std::uint8_t> zip_store(const std::vector<ZipEntry>& entries) {
    std::vector<std::uint8_t> out;
    std::vector<std::uint8_t> directory;
    for (const auto& entry : entries) {
        if (!is_safe_relative_path(entry.name)) throw std::runtime_error("Unsafe ZIP entry name: " + entry.name);
        if (entry.data.size() > 0xFFFFFFFEULL || out.size() > 0xFFFFFFFEULL) {
            throw std::runtime_error("ZIP64 archives are not supported");
        }
        const std::uint32_t crc = crc32(entry.data.data(), entry.data.size());
        const auto size = static_cast<std::uint32_t>(entry.data.size());
        const auto offset = static_cast<std::uint32_t>(out.size());
        const auto name_size = static_cast<std::uint32_t>(entry.name.size());
        put32(out, 0x04034b50);
        put16(out, 20);
        put16(out, 0x0800);  // UTF-8 names
        put16(out, 0);
        put16(out, 0);
        put16(out, 0x21);  // 1980-01-01
        put32(out, crc);
        put32(out, size);
        put32(out, size);
        put16(out, name_size);
        put16(out, 0);
        out.insert(out.end(), entry.name.begin(), entry.name.end());
        out.insert(out.end(), entry.data.begin(), entry.data.end());

        put32(directory, 0x02014b50);
        put16(directory, 20);
        put16(directory, 20);
        put16(directory, 0x0800);
        put16(directory, 0);
        put16(directory, 0);
        put16(directory, 0x21);
        put32(directory, crc);
        put32(directory, size);
        put32(directory, size);
        put16(directory, name_size);
        put16(directory, 0);
        put16(directory, 0);
        put16(directory, 0);
        put16(directory, 0);
        put32(directory, 0);
        put32(directory, offset);
        directory.insert(directory.end(), entry.name.begin(), entry.name.end());
    }
    const auto directory_offset = static_cast<std::uint32_t>(out.size());
    out.insert(out.end(), directory.begin(), directory.end());
    put32(out, 0x06054b50);
    put16(out, 0);
    put16(out, 0);
    put16(out, static_cast<std::uint32_t>(entries.size()));
    put16(out, static_cast<std::uint32_t>(entries.size()));
    put32(out, static_cast<std::uint32_t>(directory.size()));
    put32(out, directory_offset);
    put16(out, 0);
    return out;
}

// Locates the EOCD record, walks the central directory, skips directory entries, rejects compressed
// or inconsistent entries, and verifies each CRC. Called by read_operations, markdown, verify_operation, crypto.cpp.
std::vector<ZipEntry> zip_read(const std::vector<std::uint8_t>& archive) {
    if (archive.size() < 22) throw std::runtime_error("ZIP archive is too small");
    std::size_t eocd = std::string::npos;
    const std::size_t lowest = archive.size() > 22 + 0xFFFF ? archive.size() - 22 - 0xFFFF : 0;
    for (std::size_t i = archive.size() - 22 + 1; i-- > lowest;) {
        if (get32(archive, i) == 0x06054b50) {
            eocd = i;
            break;
        }
    }
    if (eocd == std::string::npos) throw std::runtime_error("ZIP end-of-central-directory record not found");
    const std::uint32_t count = get16(archive, eocd + 10);
    std::size_t at = get32(archive, eocd + 16);
    std::vector<ZipEntry> entries;
    for (std::uint32_t i = 0; i < count; ++i) {
        if (get32(archive, at) != 0x02014b50) throw std::runtime_error("Invalid ZIP central directory");
        const std::uint32_t method = get16(archive, at + 10);
        const std::uint32_t crc = get32(archive, at + 16);
        const std::uint32_t compressed = get32(archive, at + 20);
        const std::uint32_t size = get32(archive, at + 24);
        const std::uint32_t name_size = get16(archive, at + 28);
        const std::uint32_t extra_size = get16(archive, at + 30);
        const std::uint32_t comment_size = get16(archive, at + 32);
        const std::uint32_t local = get32(archive, at + 42);
        if (at + 46 + name_size > archive.size()) throw std::runtime_error("ZIP archive is truncated");
        std::string name(archive.begin() + static_cast<std::ptrdiff_t>(at + 46),
                         archive.begin() + static_cast<std::ptrdiff_t>(at + 46 + name_size));
        at += 46 + name_size + extra_size + comment_size;
        if (!name.empty() && name.back() == '/') continue;
        if (method != 0) throw std::runtime_error("ZIP entry is compressed (method " + std::to_string(method) + "): " + name);
        if (compressed != size) throw std::runtime_error("ZIP stored entry size mismatch: " + name);
        if (get32(archive, local) != 0x04034b50) throw std::runtime_error("Invalid ZIP local header: " + name);
        const std::size_t data_start = local + 30 + get16(archive, local + 26) + get16(archive, local + 28);
        if (data_start + size > archive.size()) throw std::runtime_error("ZIP entry is truncated: " + name);
        ZipEntry entry;
        entry.name = name;
        entry.data.assign(archive.begin() + static_cast<std::ptrdiff_t>(data_start),
                          archive.begin() + static_cast<std::ptrdiff_t>(data_start + size));
        if (crc32(entry.data.data(), entry.data.size()) != crc) throw std::runtime_error("ZIP CRC mismatch: " + name);
        entries.push_back(std::move(entry));
    }
    return entries;
}

// Recursively reads regular files (names relative, '/'-separated), sorts them by name with
// source_facsimiles.md first, and requires that file. Called by write_operations.
std::vector<ZipEntry> zip_entries_from_directory(const std::filesystem::path& directory) {
    if (!std::filesystem::is_directory(directory)) {
        throw std::runtime_error("Not a directory: " + path_to_utf8(directory));
    }
    std::vector<ZipEntry> entries;
    for (const auto& item : std::filesystem::recursive_directory_iterator(directory)) {
        if (!item.is_regular_file()) continue;
        ZipEntry entry;
        entry.name = generic_utf8(std::filesystem::relative(item.path(), directory));
        entry.data = read_binary_file(item.path());
        entries.push_back(std::move(entry));
    }
    std::sort(entries.begin(), entries.end(), [](const ZipEntry& a, const ZipEntry& b) {
        const bool a_md = a.name == "source_facsimiles.md";
        const bool b_md = b.name == "source_facsimiles.md";
        if (a_md != b_md) return a_md;
        return a.name < b.name;
    });
    if (entries.empty() || entries.front().name != "source_facsimiles.md") {
        throw std::runtime_error("Facsimile directory must contain source_facsimiles.md");
    }
    return entries;
}

// Refuses a non-empty destination, re-checks each name, and writes via write_new_file (never overwrites).
// Called by read_operations.
std::vector<std::string> zip_extract(const std::vector<ZipEntry>& entries, const std::filesystem::path& directory) {
    if (std::filesystem::exists(directory) && !std::filesystem::is_empty(directory)) {
        throw std::runtime_error("Destination directory is not empty: " + path_to_utf8(directory));
    }
    std::vector<std::string> written;
    for (const auto& entry : entries) {
        if (!is_safe_relative_path(entry.name)) throw std::runtime_error("Unsafe ZIP entry name: " + entry.name);
        write_new_file(directory / utf8_to_path(entry.name), entry.data);
        written.push_back(entry.name);
    }
    return written;
}

}  // namespace si::core
