#pragma once
#include <cstdint>
#include <string>
#include <string_view>

#include "iws_ui/core/result.h"

namespace iws::net {

using iws::core::Result;

struct Url {
  std::string scheme;   // "http"
  std::string host;     // "127.0.0.1", "localhost", "::1"
  uint16_t port = 80;
  std::string path = "/";
  std::string query;    // without '?'
  std::string fragment; // without '#'

  // Authority for the HTTP Host header: host:port (port omitted for :80).
  std::string authority() const;
  bool is_loopback() const;
  std::string origin() const;
  std::string to_string() const;
};

Result<Url> parse_url(std::string_view text);
std::string percent_encode(std::string_view value);
std::string encode_query(std::string_view key, std::string_view value);

} // namespace iws::net
