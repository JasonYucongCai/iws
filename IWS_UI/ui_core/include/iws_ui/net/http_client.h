#pragma once
#include <mutex>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

#include "iws_ui/core/job_queue.h"
#include "iws_ui/core/result.h"
#include "iws_ui/net/url.h"

namespace iws::net {

using iws::core::Result;

struct HttpRequest {
  std::string method = "GET";
  std::string path_and_query; // "/api/v1/runtime?limit=200"
  std::string body;
  bool has_body = false;
  int timeout_seconds = 30;
};

struct HttpResponse {
  int status = 0;
  std::string body;
  std::vector<std::pair<std::string, std::string>> headers;
  std::string set_cookie;

  std::string header(std::string_view name) const;
};

// HTTP/1.1 client, plain TCP, loopback only (TECH 8.1). Blocking sockets on worker threads.
class HttpClient {
 public:
  HttpClient();
  ~HttpClient();
  HttpClient(const HttpClient&) = delete;
  HttpClient& operator=(const HttpClient&) = delete;

  Result<HttpResponse> send(const Url& base, const HttpRequest& request, const std::string& cookie,
                            const core::StopToken& token = nullptr);

 private:
  bool winsock_started_ = false;
};

// In-memory session cookie (never persisted, TECH 6.6 / 16). Thread-safe: the API worker process
// serves concurrent requests that share one session jar.
class CookieJar {
 public:
  void set_from_set_cookie(std::string_view header);
  void clear();
  bool has_cookie() const;
  std::string value() const;
  std::string name() const;
  std::string cookie_header() const;

 private:
  mutable std::mutex mutex_;
  std::string name_;
  std::string value_;
};

} // namespace iws::net
