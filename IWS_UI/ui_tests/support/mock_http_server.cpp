#include "mock_http_server.h"

#include <cstdlib>
#include <cstring>

#include "iws_ui/core/strings.h"

#if defined(_WIN32)
#include <winsock2.h>
#include <ws2tcpip.h>
using MockSocket = SOCKET;
constexpr MockSocket kInvalidMockSocket = INVALID_SOCKET;
static void close_mock_socket(MockSocket s) { closesocket(s); }
#else
#include <arpa/inet.h>
#include <netinet/in.h>
#include <sys/select.h>
#include <sys/socket.h>
#include <unistd.h>
using MockSocket = int;
constexpr MockSocket kInvalidMockSocket = -1;
static void close_mock_socket(MockSocket s) { ::close(s); }
#endif

namespace iws_test {
namespace {

std::string lower(std::string_view s) { return iws::core::to_lower(s); }

const char* reason_phrase(int status) {
  switch (status) {
    case 200: return "OK";
    case 201: return "Created";
    case 204: return "No Content";
    case 400: return "Bad Request";
    case 401: return "Unauthorized";
    case 404: return "Not Found";
    case 409: return "Conflict";
    case 500: return "Internal Server Error";
    default: return "Status";
  }
}

bool send_all(MockSocket s, const std::string& data) {
  size_t sent = 0;
  while (sent < data.size()) {
    const int n = static_cast<int>(::send(s, data.data() + sent, static_cast<int>(data.size() - sent), 0));
    if (n <= 0) return false;
    sent += static_cast<size_t>(n);
  }
  return true;
}

} // namespace

std::string MockRequest::header(const std::string& name) const {
  const std::string wanted = lower(name);
  for (const auto& h : headers) {
    if (lower(h.first) == wanted) return h.second;
  }
  return {};
}

MockHttpServer::MockHttpServer() {
#if defined(_WIN32)
  WSADATA data;
  WSAStartup(MAKEWORD(2, 2), &data);
#endif
}

MockHttpServer::~MockHttpServer() { stop(); }

bool MockHttpServer::start() {
  if (listen_socket_ != -1) return false; // already running
  MockSocket s = ::socket(AF_INET, SOCK_STREAM, IPPROTO_TCP);
  if (s == kInvalidMockSocket) return false;

  sockaddr_in address{};
  address.sin_family = AF_INET;
  address.sin_port = 0; // OS-assigned
  address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
  if (::bind(s, reinterpret_cast<sockaddr*>(&address), sizeof(address)) != 0) {
    close_mock_socket(s);
    return false;
  }
  if (::listen(s, 16) != 0) {
    close_mock_socket(s);
    return false;
  }

  sockaddr_in bound{};
  socklen_t length = sizeof(bound);
  if (::getsockname(s, reinterpret_cast<sockaddr*>(&bound), &length) != 0) {
    close_mock_socket(s);
    return false;
  }
  port_ = ntohs(bound.sin_port);
  listen_socket_ = static_cast<std::intptr_t>(s);
  stopping_.store(false);
  thread_ = std::thread([this]() { serve(); });
  return true;
}

void MockHttpServer::stop() {
  if (stopping_.exchange(true)) return;
  if (thread_.joinable()) thread_.join();
  if (listen_socket_ != -1) {
    close_mock_socket(static_cast<MockSocket>(listen_socket_));
    listen_socket_ = -1;
  }
}

void MockHttpServer::route(std::string method, std::string path, MockResponse response) {
  std::lock_guard<std::mutex> lock(mu_);
  routes_.push_back(Route{std::move(method), std::move(path), std::move(response)});
}

void MockHttpServer::fallback(MockResponse response) {
  std::lock_guard<std::mutex> lock(mu_);
  fallback_ = std::move(response);
}

std::vector<MockRequest> MockHttpServer::requests() const {
  std::lock_guard<std::mutex> lock(mu_);
  return requests_;
}

void MockHttpServer::clear_requests() {
  std::lock_guard<std::mutex> lock(mu_);
  requests_.clear();
}

void MockHttpServer::serve() {
  while (!stopping_.load()) {
    fd_set readfds;
    FD_ZERO(&readfds);
    FD_SET(static_cast<MockSocket>(listen_socket_), &readfds);
    timeval timeout{};
    timeout.tv_sec = 0;
    timeout.tv_usec = 100000; // 100 ms
    const int ready = ::select(static_cast<int>(listen_socket_) + 1, &readfds, nullptr, nullptr, &timeout);
    if (ready <= 0) continue;
    MockSocket client = ::accept(static_cast<MockSocket>(listen_socket_), nullptr, nullptr);
    if (client == kInvalidMockSocket) continue;
    handle_connection(static_cast<std::intptr_t>(client));
    close_mock_socket(client);
  }
}

void MockHttpServer::handle_connection(std::intptr_t raw_client) {
  MockSocket client = static_cast<MockSocket>(raw_client);
  std::string raw;
  char buffer[8192];
  size_t header_end = std::string::npos;
  size_t content_length = 0;

  while (true) {
    const int n = static_cast<int>(::recv(client, buffer, sizeof(buffer), 0));
    if (n <= 0) break;
    raw.append(buffer, static_cast<size_t>(n));
    if (header_end == std::string::npos) {
      header_end = raw.find("\r\n\r\n");
      if (header_end != std::string::npos) {
        // Parse the Content-Length so the body can be read completely.
        const std::string head = raw.substr(0, header_end);
        const size_t pos = lower(head).find("content-length:");
        if (pos != std::string::npos) {
          content_length = static_cast<size_t>(std::strtoul(head.c_str() + pos + 15, nullptr, 10));
        }
      }
    }
    if (header_end != std::string::npos && raw.size() >= header_end + 4 + content_length) break;
  }
  if (header_end == std::string::npos) return;

  MockRequest request;
  const std::string head = raw.substr(0, header_end);
  request.body = raw.substr(header_end + 4, content_length);
  {
    size_t line_start = 0;
    bool first = true;
    while (line_start <= head.size()) {
      size_t line_end = head.find("\r\n", line_start);
      if (line_end == std::string::npos) line_end = head.size();
      const std::string line = head.substr(line_start, line_end - line_start);
      if (first) {
        first = false;
        const size_t sp1 = line.find(' ');
        const size_t sp2 = line.find(' ', sp1 == std::string::npos ? 0 : sp1 + 1);
        if (sp1 != std::string::npos) {
          request.method = line.substr(0, sp1);
          request.path = line.substr(sp1 + 1, sp2 == std::string::npos ? std::string::npos : sp2 - sp1 - 1);
        }
      } else if (!line.empty()) {
        const size_t colon = line.find(':');
        if (colon != std::string::npos) {
          request.headers.emplace_back(line.substr(0, colon), iws::core::trim(line.substr(colon + 1)));
        }
      }
      if (line_end >= head.size()) break;
      line_start = line_end + 2;
    }
  }

  MockResponse response;
  {
    std::lock_guard<std::mutex> lock(mu_);
    requests_.push_back(request);
    response = fallback_;
    for (auto it = routes_.rbegin(); it != routes_.rend(); ++it) {
      if (it->method != request.method) continue;
      const bool prefix = !it->path.empty() && it->path.back() == '*';
      if (prefix) {
        if (request.path.rfind(it->path.substr(0, it->path.size() - 1), 0) == 0) {
          response = it->response;
          break;
        }
      } else if (it->path == request.path) {
        response = it->response;
        break;
      }
    }
  }

  std::string out = "HTTP/1.1 " + std::to_string(response.status) + " " + reason_phrase(response.status) + "\r\n";
  bool has_content_type = false;
  for (const auto& h : response.headers) {
    if (lower(h.first) == "content-type") has_content_type = true;
    if (lower(h.first) == "content-length") continue;
    out += h.first + ": " + h.second + "\r\n";
  }
  if (!response.body.empty() && !has_content_type) out += "Content-Type: application/json\r\n";
  out += "Content-Length: " + std::to_string(response.body.size()) + "\r\n";
  out += "Connection: close\r\n\r\n";
  out += response.body;
  send_all(client, out);
}

} // namespace iws_test
