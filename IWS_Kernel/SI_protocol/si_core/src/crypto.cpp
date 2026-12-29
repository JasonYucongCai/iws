// si_core/src/crypto.cpp
// Windows CNG (BCrypt) implementation of SHA-256 and secure random generation, plus a table-driven CRC-32.
// Linked to: crypto.hpp; callers protocol.cpp (new_si_id), zip.cpp, si_operation document_store/write/verify ops.
#include "si/core/crypto.hpp"

#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <bcrypt.h>

#include <array>
#include <stdexcept>

namespace si::core {
namespace {

// Throws std::runtime_error when a BCrypt call returns a failing NTSTATUS. Used by: sha256_hex, random_bytes.
void check(NTSTATUS status, const char* what) {
    if (status < 0) throw std::runtime_error(std::string("BCrypt ") + what + " failed");
}

}  // namespace

// Hashes via BCrypt SHA-256 in <=1 GiB chunks (ULONG limit) and hex-encodes the 32-byte digest.
// Called by: sha256_hex overloads, si_operation document_store/write_operations/verify_operation.
std::string sha256_hex(const void* data, std::size_t size) {
    BCRYPT_ALG_HANDLE algorithm = nullptr;
    check(BCryptOpenAlgorithmProvider(&algorithm, BCRYPT_SHA256_ALGORITHM, nullptr, 0), "open SHA-256");
    BCRYPT_HASH_HANDLE hash = nullptr;
    std::array<unsigned char, 32> digest{};
    NTSTATUS status = BCryptCreateHash(algorithm, &hash, nullptr, 0, nullptr, 0, 0);
    const auto* bytes = static_cast<const unsigned char*>(data);
    std::size_t remaining = size;
    while (status >= 0 && remaining > 0) {
        const ULONG chunk = remaining > 0x40000000 ? 0x40000000UL : static_cast<ULONG>(remaining);
        status = BCryptHashData(hash, const_cast<PUCHAR>(bytes), chunk, 0);
        bytes += chunk;
        remaining -= chunk;
    }
    if (status >= 0) status = BCryptFinishHash(hash, digest.data(), static_cast<ULONG>(digest.size()), 0);
    if (hash) BCryptDestroyHash(hash);
    BCryptCloseAlgorithmProvider(algorithm, 0);
    check(status, "SHA-256");
    static constexpr char hex[] = "0123456789abcdef";
    std::string out;
    for (unsigned char b : digest) {
        out += hex[b >> 4];
        out += hex[b & 15];
    }
    return out;
}

// Fills a buffer with BCryptGenRandom (system-preferred RNG). Called by: random_hex, random_digits.
std::vector<std::uint8_t> random_bytes(std::size_t count) {
    std::vector<std::uint8_t> bytes(count);
    if (count) {
        check(BCryptGenRandom(nullptr, bytes.data(), static_cast<ULONG>(count), BCRYPT_USE_SYSTEM_PREFERRED_RNG),
              "random");
    }
    return bytes;
}

// Hex-encodes random_bytes(byte_count). Called by: protocol.cpp new_si_id, tests.
std::string random_hex(std::size_t byte_count) {
    static constexpr char hex[] = "0123456789abcdef";
    std::string out;
    for (std::uint8_t b : random_bytes(byte_count)) {
        out += hex[b >> 4];
        out += hex[b & 15];
    }
    return out;
}

// Draws random bytes until count digits are produced. Called by: protocol.cpp new_si_id.
std::string random_digits(std::size_t count) {
    std::string out;
    while (out.size() < count) {
        for (std::uint8_t b : random_bytes(count)) {
            // Rejection sampling keeps the digits uniform.
            if (b < 250 && out.size() < count) out += static_cast<char>('0' + b % 10);
        }
    }
    return out;
}

// CRC-32 with a lazily built 256-entry table (lambda below). Called by: zip.cpp zip_store / zip_read.
std::uint32_t crc32(const void* data, std::size_t size) {
    // Builds the reflected-polynomial lookup table once.
    static const auto table = [] {
        std::array<std::uint32_t, 256> t{};
        for (std::uint32_t i = 0; i < 256; ++i) {
            std::uint32_t c = i;
            for (int k = 0; k < 8; ++k) c = (c & 1) ? 0xEDB88320U ^ (c >> 1) : c >> 1;
            t[i] = c;
        }
        return t;
    }();
    std::uint32_t crc = 0xFFFFFFFFU;
    const auto* bytes = static_cast<const std::uint8_t*>(data);
    for (std::size_t i = 0; i < size; ++i) crc = table[(crc ^ bytes[i]) & 0xFF] ^ (crc >> 8);
    return crc ^ 0xFFFFFFFFU;
}

}  // namespace si::core
