#pragma once
#include <atomic>
#include <cstdint>
#include <mutex>
#include <string>
#include <thread>
#include <utility>
#include <vector>

// Loopback HTTP/1.1 mock used instead of the Rust backend (TECH 12.3).
// Binds 127.0.0.1 on an OS-assigned port, serves scripted routes and records every request.
namespace iws_test {

struct MockRequest {
  std::string method;
  std::string path; // request target, including the query string
  std::string body;
  std::vector<std::pair<std::string, std::string>> headers;

  std::string header(const std::string& name) const; // case-insensitive
};

struct MockResponse {
  int status = 200;
  std::string body; // JSON text
  std::vector<std::pair<std::string, std::string>> headers;
};

class MockHttpServer {
 public:
  MockHttpServer();
  ~MockHttpServer();
  MockHttpServer(const MockHttpServer&) = delete;
  MockHttpServer& operator=(const MockHttpServer&) = delete;

  bool start();
  void stop();

  // Exact path match; a path ending in '*' matches by prefix (e.g. "/api/v1/sessions/*").
  void route(std::string method, std::string path, MockResponse response);
  void fallback(MockResponse response);

  uint16_t port() const { return port_; }
  std::string base_url() const { return "http://127.0.0.1:" + std::to_string(port_); }
  std::vector<MockRequest> requests() const;
  void clear_requests();

 private:
  struct Route {
    std::string method;
    std::string path;
    MockResponse response;
  };

  void serve();
  void handle_connection(std::intptr_t client);

  std::vector<Route> routes_;
  MockResponse fallback_{404, R"({"error":{"code":"NOT_FOUND","message":"no mock route"}})", {}};
  std::vector<MockRequest> requests_;

  mutable std::mutex mu_;
  std::thread thread_;
  std::atomic<bool> stopping_{false};
  std::intptr_t listen_socket_ = -1;
  uint16_t port_ = 0;
};

} // namespace iws_test
