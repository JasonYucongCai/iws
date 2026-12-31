#include "iws_ui/net/url.h"

#include <cstdlib>

#include "iws_ui/core/strings.h"

namespace iws::net {
namespace {

const char* kHex = "0123456789ABCDEF";

bool is_unreserved(unsigned char c) {
  return (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '-' ||
         c == '.' || c == '_' || c == '~';
}

} // namespace

Result<Url> parse_url(std::string_view text) {
  Url url;
  const size_t scheme_pos = text.find("://");
  if (scheme_pos == std::string_view::npos) {
    return core::Error{"URL_INVALID", "missing scheme in URL", 0};
  }
  url.scheme = core::to_lower(text.substr(0, scheme_pos));
  if (url.scheme != "http") {
    return core::Error{"UI_TLS_UNSUPPORTED", "only plain http loopback URLs are supported", 0};
  }
  std::string_view rest = text.substr(scheme_pos + 3);
  const size_t hash = rest.find('#');
  if (hash != std::string_view::npos) {
    url.fragment = std::string(rest.substr(hash + 1));
    rest = rest.substr(0, hash);
  }
  const size_t qmark = rest.find('?');
  if (qmark != std::string_view::npos) {
    url.query = std::string(rest.substr(qmark + 1));
    rest = rest.substr(0, qmark);
  }
  const size_t slash = rest.find('/');
  std::string_view authority = slash == std::string_view::npos ? rest : rest.substr(0, slash);
  if (slash != std::string_view::npos) {
    url.path = std::string(rest.substr(slash));
  } else {
    url.path = "/";
  }
  if (url.path.empty()) url.path = "/";

  if (authority.empty()) return core::Error{"URL_INVALID", "missing host in URL", 0};
  std::string_view host_part = authority;
  std::string_view port_part;
  if (!authority.empty() && authority.front() == '[') {
    const size_t close = authority.find(']');
    if (close == std::string_view::npos) return core::Error{"URL_INVALID", "invalid IPv6 host", 0};
    host_part = authority.substr(1, close - 1);
    if (close + 1 < authority.size() && authority[close + 1] == ':') {
      port_part = authority.substr(close + 2);
    }
  } else {
    const size_t colon = authority.rfind(':');
    if (colon != std::string_view::npos) {
      host_part = authority.substr(0, colon);
      port_part = authority.substr(colon + 1);
    }
  }
  if (host_part.empty()) return core::Error{"URL_INVALID", "missing host in URL", 0};
  url.host = std::string(host_part);
  if (!port_part.empty()) {
    int port = 0;
    for (const char c : port_part) {
      if (c < '0' || c > '9') return core::Error{"URL_INVALID", "invalid port", 0};
      port = port * 10 + (c - '0');
      if (port > 65535) return core::Error{"URL_INVALID", "port out of range", 0};
    }
    if (port <= 0) return core::Error{"URL_INVALID", "invalid port", 0};
    url.port = static_cast<uint16_t>(port);
  } else {
    url.port = 80;
  }
  return url;
}

std::string percent_encode(std::string_view value) {
  std::string out;
  out.reserve(value.size());
  for (const char ch : value) {
    const unsigned char c = static_cast<unsigned char>(ch);
    if (is_unreserved(c)) {
      out.push_back(ch);
    } else {
      out.push_back('%');
      out.push_back(kHex[c >> 4]);
      out.push_back(kHex[c & 0x0F]);
    }
  }
  return out;
}

std::string encode_query(std::string_view key, std::string_view value) {
  return percent_encode(key) + "=" + percent_encode(value);
}

std::string Url::authority() const {
  std::string out;
  if (host.find(':') != std::string::npos) {
    out = "[" + host + "]";
  } else {
    out = host;
  }
  if (port != 80) out += ":" + std::to_string(port);
  return out;
}

bool Url::is_loopback() const {
  const std::string h = core::to_lower(host);
  return h == "127.0.0.1" || h == "localhost" || h == "::1" || h == "[::1]";
}

std::string Url::origin() const { return scheme + "://" + authority(); }

std::string Url::to_string() const {
  std::string out = origin() + path;
  if (!query.empty()) out += "?" + query;
  if (!fragment.empty()) out += "#" + fragment;
  return out;
}

} // namespace iws::net
