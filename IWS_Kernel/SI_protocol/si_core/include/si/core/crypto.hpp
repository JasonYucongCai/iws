// si_core/include/si/core/crypto.hpp
// Hashing and randomness primitives for the SI v4.0.0 kernel: SHA-256 (facsimile/source integrity),
// secure random hex/digits (SI_ID generation, protocol Section 2.1), and CRC-32 (ZIP containers).
// Linked to: crypto.cpp (Windows BCrypt impl), protocol.cpp new_si_id, zip.cpp, si_operation document_store,
// write_operations ("set-facsimiles", "import-markdown"), verify_operation ("verify").
#pragma once

#include <cstdint>
#include <string>
#include <string_view>
#include <vector>

namespace si::core {

// Lowercase hex SHA-256 of a byte range. Used by: si_operation document_store (write_facsimiles, insert_document),
// write_operations ("set-facsimiles", "import-markdown"), verify_operation (facsimile_sha256 check), tests.
std::string sha256_hex(const void* data, std::size_t size);
// Convenience overload hashing a string's bytes.
inline std::string sha256_hex(std::string_view data) { return sha256_hex(data.data(), data.size()); }
// Convenience overload hashing a byte vector (e.g. a Subsection 5.2 BLOB).
inline std::string sha256_hex(const std::vector<std::uint8_t>& data) { return sha256_hex(data.data(), data.size()); }

// Cryptographically secure random bytes from the system RNG. Used by: random_hex, random_digits.
std::vector<std::uint8_t> random_bytes(std::size_t count);
// byte_count random bytes as lowercase hex. Used by: protocol.cpp new_si_id (SI_ID prefix), tests (temp names).
std::string random_hex(std::size_t byte_count);
// count uniformly random decimal digits. Used by: protocol.cpp new_si_id (SI_ID suffix).
std::string random_digits(std::size_t count);

// Standard CRC-32 (IEEE, reflected 0xEDB88320). Used by: zip.cpp zip_store / zip_read.
std::uint32_t crc32(const void* data, std::size_t size);

}  // namespace si::core
