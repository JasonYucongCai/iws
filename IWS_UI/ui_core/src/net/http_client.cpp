#include "iws_ui/net/http_client.h"

#include <cstdlib>
#include <cstring>
#include <string_view>

#include "iws_ui/core/log.h"
#include "iws_ui/core/strings.h"

#if defined(_WIN32)
#include <winsock2.h>
#include <ws2tcpip.h>
#else
#include <arpa/inet.h>
#include <netdb.h>
#include <netinet/in.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <unistd.h>
#endif

namespace iws::net {
namespace {

constexpr size_t kMaxBody = 64ull * 1024 * 1024;

#if defined(_WIN32)
using SocketHandle = SOCKET;
constexpr SocketHandle kInvalidSocket = INVALID_SOCKET;
void close_socket(SocketHandle s) { closesocket(s); }
void set_timeouts(SocketHandle s, int seconds) {
  DWORD ms = seconds <= 0 ? 0 : static_cast<DWORD>(seconds) * 1000u;
  setsockopt(s, SOL_SOCKET, SO_RCVTIMEO, reinterpret_cast<const char*>(&ms), sizeof(ms));
  setsockopt(s, SOL_SOCKET, SO_SNDTIMEO, reinterpret_cast<const char*>(&ms), sizeof(ms));
}
#else
using SocketHandle = int;
constexpr SocketHandle kInvalidSocket = -1;
void close_socket(SocketHandle s) { ::close(s); }
void set_timeouts(SocketHandle s, int seconds) {
  timeval tv{};
  tv.tv_sec = seconds;
  tv.tv_usec = 0;
  setsockopt(s, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv));
  setsockopt(s, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof(tv));
}
#endif

bool send_all(SocketHandle s, std::string_view data) {
  size_t sent = 0;
  while (sent < data.size()) {
    const int n = static_cast<int>(::send(s, data.data() + sent, static_cast<int>(data.size() - sent), 0));
    if (n <= 0) return false;
    sent += static_cast<size_t>(n);
  }
  return true;
}

std::string lower_header_name(std::string_view name) { return core::to_lower(name); }

std::string decode_chunked(std::string_view raw, bool& ok) {
  ok = true;
  std::string out;
  size_t pos = 0;
  while (pos < raw.size()) {
    const size_t line_end = raw.find("\r\n", pos);
    if (line_end == std::string_view::npos) {
      ok = false;
      return out;
    }
    std::string size_line(raw.substr(pos, line_end - pos));
    const size_t semi = size_line.find(';');
    if (semi != std::string::npos) size_line.resize(semi);
    size_line = core::trim(size_line);
    if (size_line.empty()) {
      ok = false;
      return out;
    }
    size_t chunk_size = 0;
    for (const char c : size_line) {
      chunk_size <<= 4;
      if (c >= '0' && c <= '9') chunk_size |= static_cast<size_t>(c - '0');
      else if (c >= 'a' && c <= 'f') chunk_size |= static_cast<size_t>(c - 'a' + 10);
      else if (c >= 'A' && c <= 'F') chunk_size |= static_cast<size_t>(c - 'A' + 10);
      else {
        ok = false;
        return out;
      }
    }
    pos = line_end + 2;
    if (chunk_size == 0) break;
    if (pos + chunk_size > raw.size()) {
      ok = false;
      return out;
    }
    out.append(raw.substr(pos, chunk_size));
    pos += chunk_size;
    if (raw.substr(pos, 2) == "\r\n") pos += 2;
  }
  return out;
}

} // namespace

std::string HttpResponse::header(std::string_view name) const {
  const std::string wanted = lower_header_name(name);
  for (const auto& h : headers) {
    if (lower_header_name(h.first) == wanted) return h.second;
  }
  return {};
}

HttpClient::HttpClient() {
#if defined(_WIN32)
  WSADATA data;
  if (WSAStartup(MAKEWORD(2, 2), &data) == 0) winsock_started_ = true;
#endif
}

HttpClient::~HttpClient() {
#if defined(_WIN32)
  if (winsock_started_) WSACleanup();
#endif
}

Result<HttpResponse> HttpClient::send(const Url& base, const HttpRequest& request,
                                      const std::string& cookie, const core::StopToken& token) {
  if (!base.is_loopback()) {
    return core::Error{"UI_NON_LOOPBACK_URL", "the IWS API must be a loopback address", 0};
  }

  addrinfo hints{};
  hints.ai_family = AF_UNSPEC;
  hints.ai_socktype = SOCK_STREAM;
  hints.ai_protocol = IPPROTO_TCP;
  addrinfo* result = nullptr;
  const std::string port_str = std::to_string(base.port);
  const int gai = getaddrinfo(base.host.c_str(), port_str.c_str(), &hints, &result);
  if (gai != 0 || !result) {
    return core::Error{"UI_CONNECT_FAILED", "cannot resolve " + base.host, 0};
  }

  SocketHandle sock = kInvalidSocket;
  for (addrinfo* ai = result; ai; ai = ai->ai_next) {
    sock = ::socket(ai->ai_family, ai->ai_socktype, ai->ai_protocol);
    if (sock == kInvalidSocket) continue;
    set_timeouts(sock, 3);
    if (::connect(sock, ai->ai_addr, static_cast<int>(ai->ai_addrlen)) == 0) break;
    close_socket(sock);
    sock = kInvalidSocket;
  }
  freeaddrinfo(result);
  if (sock == kInvalidSocket) {
    return core::Error{"UI_CONNECT_FAILED", "cannot connect to " + base.authority(), 0};
  }
  set_timeouts(sock, request.timeout_seconds);

  std::string path = base.path;
  if (!path.empty() && path.back() == '/' && request.path_and_query.size() > 0 &&
      request.path_and_query.front() == '/') {
    path.pop_back();
  }
  path += request.path_and_query;

  std::string wire;
  wire += request.method + " " + path + " HTTP/1.1\r\n";
  wire += "Host: " + base.authority() + "\r\n";
  wire += "Accept: application/json\r\n";
  wire += "User-Agent: iws_ui/" + std::string(IWS_UI_VERSION) + "\r\n";
  wire += "Connection: close\r\n";
  if (!cookie.empty()) wire += "Cookie: " + cookie + "\r\n";
  if (request.has_body) {
    wire += "Content-Type: application/json\r\n";
    wire += "Content-Length: " + std::to_string(request.body.size()) + "\r\n";
  }
  wire += "\r\n";
  if (request.has_body) wire += request.body;

  if (!send_all(sock, wire)) {
    close_socket(sock);
    return core::Error{"UI_CONNECT_FAILED", "failed to send request", 0};
  }

  std::string raw;
  char buffer[16384];
  for (;;) {
    if (token && token->stop.load()) {
      close_socket(sock);
      return core::Error{"UI_REQUEST_CANCELLED", "request cancelled", 0};
    }
    const int n = static_cast<int>(::recv(sock, buffer, sizeof(buffer), 0));
    if (n > 0) {
      raw.append(buffer, static_cast<size_t>(n));
      if (raw.size() > kMaxBody + 65536) {
        close_socket(sock);
        return core::Error{"UI_RESPONSE_TOO_LARGE", "response exceeds 64 MiB", 0};
      }
      continue;
    }
    if (n == 0) break;
    // timed out or interrupted
    const bool timed_out = raw.empty();
    close_socket(sock);
    if (timed_out) return core::Error{"UI_TIMEOUT", "the local service did not respond in time", 0};
    break;
  }
  close_socket(sock);

  const size_t header_end = raw.find("\r\n\r\n");
  if (header_end == std::string::npos) {
    return core::Error{"API_RESPONSE_INVALID", "The local service returned an invalid response.", 0};
  }

  HttpResponse response;
  std::string_view head(raw.data(), header_end);
  size_t line_start = 0;
  bool first = true;
  while (line_start <= head.size()) {
    size_t line_end = head.find("\r\n", line_start);
    if (line_end == std::string_view::npos) line_end = head.size();
    const std::string_view line = head.substr(line_start, line_end - line_start);
    if (first) {
      first = false;
      // HTTP/1.1 200 OK
      const size_t sp1 = line.find(' ');
      if (sp1 == std::string_view::npos) {
        return core::Error{"API_RESPONSE_INVALID", "The local service returned an invalid response.", 0};
      }
      const std::string_view code = line.substr(sp1 + 1, 3);
      response.status = std::atoi(std::string(code).c_str());
    } else if (!line.empty()) {
      const size_t colon = line.find(':');
      if (colon != std::string_view::npos) {
        std::string name(line.substr(0, colon));
        std::string value = core::trim(line.substr(colon + 1));
        if (lower_header_name(name) == "set-cookie") {
          response.set_cookie = value;
        }
        response.headers.emplace_back(std::move(name), std::move(value));
      }
    }
    if (line_end >= head.size()) break;
    line_start = line_end + 2;
  }

  std::string_view body(raw.data() + header_end + 4, raw.size() - header_end - 4);
  const std::string te = core::to_lower(response.header("Transfer-Encoding"));
  if (te.find("chunked") != std::string::npos) {
    bool ok = false;
    response.body = decode_chunked(body, ok);
    if (!ok) {
      return core::Error{"API_RESPONSE_INVALID", "The local service returned an invalid response.", 0};
    }
  } else {
    response.body = std::string(body);
  }
  if (response.body.size() > kMaxBody) {
    return core::Error{"UI_RESPONSE_TOO_LARGE", "response exceeds 64 MiB", 0};
  }
  return response;
}

void CookieJar::set_from_set_cookie(std::string_view header) {
  // "iws_session=<value>; Path=/; HttpOnly; SameSite=Strict"
  const size_t semi = header.find(';');
  const std::string_view pair = semi == std::string_view::npos ? header : header.substr(0, semi);
  const size_t eq = pair.find('=');
  if (eq == std::string_view::npos) return;
  const std::string name = std::string(core::trim(pair.substr(0, eq)));
  const std::string value = std::string(core::trim(pair.substr(eq + 1)));
  std::lock_guard<std::mutex> lock(mutex_);
  name_ = name;
  value_ = value;
}

void CookieJar::clear() {
  std::lock_guard<std::mutex> lock(mutex_);
  name_.clear();
  value_.clear();
}

bool CookieJar::has_cookie() const {
  std::lock_guard<std::mutex> lock(mutex_);
  return !value_.empty();
}

std::string CookieJar::value() const {
  std::lock_guard<std::mutex> lock(mutex_);
  return value_;
}

std::string CookieJar::name() const {
  std::lock_guard<std::mutex> lock(mutex_);
  return name_;
}

std::string CookieJar::cookie_header() const {
  std::lock_guard<std::mutex> lock(mutex_);
  if (value_.empty()) return {};
  return name_ + "=" + value_;
}

} // namespace iws::net
