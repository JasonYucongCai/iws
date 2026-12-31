#include <string>
#include <vector>

#include "iws_ui/api/iws_api.h"
#include "iws_ui/core/job_queue.h"
#include "iws_ui/net/http_client.h"
#include "iws_ui/net/url.h"
#include "mock_http_server.h"
#include "iws_test.h"

using iws::api::IwsApi;
using iws::api::SendMessageRequest;
using iws::core::JobQueue;
using iws::net::CookieJar;
using iws::net::HttpClient;
using iws_test::MockHttpServer;
using iws_test::MockResponse;

namespace {

struct ApiFixture {
  MockHttpServer server;
  JobQueue jobs{1};
  HttpClient http;
  CookieJar cookies;
  IwsApi api{jobs, http, cookies};

  bool up() {
    if (!server.start()) return false;
    auto url = iws::net::parse_url(server.base_url());
    if (!url.ok()) return false;
    api.set_base(url.value());
    return true;
  }
};

const char* kRuntimeJson = R"({
  "channels": ["local", "copilot"],
  "default_channel": "local",
  "provider": "deepseek",
  "model": "deepseek-chat",
  "model_profiles": [
    {"id": "p1", "provider": "deepseek", "model": "deepseek-chat", "model_name": "DeepSeek Chat",
     "supports_reasoning_effort": ["low", "high"], "default_reasoning_effort": "low"},
    {"id": "p2", "provider": "openai", "model": "gpt", "model_name": "GPT"}
  ],
  "default_model_profile_id": "p1"
})";

} // namespace

IWS_TEST(api_http, health_round_trip) {
  ApiFixture fx;
  IWS_REQUIRE(fx.up());
  fx.server.route("GET", "/api/v1/health", MockResponse{200, R"({"status":"ready"})", {}});
  const auto result = fx.api.health();
  IWS_REQUIRE(result.ok());
  IWS_CHECK_EQ(result.value(), std::string("ready"));
  const auto requests = fx.server.requests();
  IWS_REQUIRE(requests.size() == 1);
  IWS_CHECK_EQ(requests[0].method, std::string("GET"));
  IWS_CHECK_EQ(requests[0].path, std::string("/api/v1/health"));
  IWS_CHECK(requests[0].header("Host") == "127.0.0.1:" + std::to_string(fx.server.port()));
  IWS_CHECK(requests[0].header("Origin").empty()); // TECH 8.1 / D-08: no Origin header
  IWS_CHECK(requests[0].header("Cookie").empty());
}

IWS_TEST(api_http, bootstrap_captures_session_cookie) {
  ApiFixture fx;
  IWS_REQUIRE(fx.up());
  fx.server.route("POST", "/api/v1/auth/bootstrap", MockResponse{
      200, R"({"authenticated":true})",
      {{"Set-Cookie", "iws_session=sess123; Path=/; HttpOnly; SameSite=Strict"}}});
  fx.server.route("GET", "/api/v1/health", MockResponse{200, R"({"status":"ready"})", {}});

  const auto boot = fx.api.bootstrap("launch-token");
  IWS_REQUIRE(boot.ok());
  IWS_CHECK(fx.cookies.has_cookie());
  IWS_CHECK_EQ(fx.cookies.cookie_header(), std::string("iws_session=sess123"));

  const auto health = fx.api.health();
  IWS_REQUIRE(health.ok());
  const auto requests = fx.server.requests();
  IWS_REQUIRE(requests.size() == 2);
  IWS_CHECK_EQ(requests[0].method, std::string("POST"));
  IWS_CHECK_EQ(requests[0].body, std::string(R"({"token":"launch-token"})"));
  IWS_CHECK_EQ(requests[1].header("Cookie"), std::string("iws_session=sess123"));
}

IWS_TEST(api_http, non_2xx_maps_error_code_and_message) {
  ApiFixture fx;
  IWS_REQUIRE(fx.up());
  fx.server.route("GET", "/api/v1/health",
                  MockResponse{500, R"({"error":{"code":"INTERNAL","message":"boom"}})", {}});
  const auto result = fx.api.health();
  IWS_REQUIRE(!result.ok());
  IWS_CHECK_EQ(result.error().code, std::string("INTERNAL"));
  IWS_CHECK_EQ(result.error().message, std::string("boom"));
  IWS_CHECK_EQ(result.error().http_status, 500);
}

IWS_TEST(api_http, non_2xx_without_body_uses_default_error) {
  ApiFixture fx;
  IWS_REQUIRE(fx.up());
  fx.server.route("GET", "/api/v1/health", MockResponse{404, "", {}});
  const auto result = fx.api.health();
  IWS_REQUIRE(!result.ok());
  IWS_CHECK_EQ(result.error().code, std::string("HTTP_ERROR"));
  IWS_CHECK_EQ(result.error().message,
               std::string("The local service could not complete the request."));
  IWS_CHECK_EQ(result.error().http_status, 404);
}

IWS_TEST(api_http, invalid_2xx_body_is_api_response_invalid) {
  ApiFixture fx;
  IWS_REQUIRE(fx.up());
  fx.server.route("GET", "/api/v1/runtime", MockResponse{200, "not json", {}});
  const auto result = fx.api.runtime();
  IWS_REQUIRE(!result.ok());
  IWS_CHECK_EQ(result.error().code, std::string("API_RESPONSE_INVALID"));
  IWS_CHECK_EQ(result.error().message, std::string("The local service returned an invalid response."));
}

IWS_TEST(api_http, runtime_sessions_and_messages) {
  ApiFixture fx;
  IWS_REQUIRE(fx.up());
  fx.server.route("GET", "/api/v1/runtime", MockResponse{200, kRuntimeJson, {}});
  fx.server.route("GET", "/api/v1/sessions?limit=200",
                  MockResponse{200,
                               R"([{"session_id":"s1","title":"First","created_at_unix_ms":1,"updated_at_unix_ms":2}])",
                               {}});
  fx.server.route("GET", "/api/v2/sessions/s1/messages?limit=100",
                  MockResponse{200,
                               R"([{"message_id":"m1","session_id":"s1","role":"user","content":"hello","created_at_unix_ms":3}])",
                               {}});

  const auto runtime = fx.api.runtime();
  IWS_REQUIRE(runtime.ok());
  IWS_CHECK_EQ(runtime->channels.size(), static_cast<size_t>(2));
  IWS_CHECK_EQ(runtime->default_channel, std::string("local"));
  IWS_CHECK_EQ(runtime->model_profiles.size(), static_cast<size_t>(2));
  IWS_CHECK_EQ(runtime->default_model_profile_id, std::string("p1"));

  const auto sessions = fx.api.list_sessions();
  IWS_REQUIRE(sessions.ok());
  IWS_REQUIRE(sessions->size() == 1);
  IWS_CHECK_EQ(sessions->front().title, std::string("First"));

  const auto messages = fx.api.get_messages("s1");
  IWS_REQUIRE(messages.ok());
  IWS_REQUIRE(messages->size() == 1);
  IWS_CHECK_EQ(messages->front().role, std::string("user"));
  IWS_CHECK_EQ(messages->front().content, std::string("hello"));
}

IWS_TEST(api_http, send_message_omits_unset_fields) {
  ApiFixture fx;
  IWS_REQUIRE(fx.up());
  fx.server.route("POST", "/api/v2/sessions/s1/messages",
                  MockResponse{200,
                               R"({"version":1,"outcome":{"version":1,"status":"completed"},"message":{"message_id":"m2","session_id":"s1","role":"assistant","content":"ok","created_at_unix_ms":4}})",
                               {}});
  SendMessageRequest request;
  request.content = "hello";
  request.has_permission = true;
  request.permission = "assisted";
  request.has_turn_id = true;
  request.turn_id = "turn-1";

  const auto envelope = fx.api.send_message("s1", request);
  IWS_REQUIRE(envelope.ok());
  IWS_CHECK_EQ(envelope->outcome.status, std::string("completed"));
  IWS_CHECK_EQ(envelope->message.content, std::string("ok"));

  const auto requests = fx.server.requests();
  IWS_REQUIRE(requests.size() == 1);
  const std::string& body = requests[0].body;
  IWS_CHECK(body.find("\"content\":\"hello\"") != std::string::npos);
  IWS_CHECK(body.find("\"permission\":\"assisted\"") != std::string::npos);
  IWS_CHECK(body.find("\"turn_id\":\"turn-1\"") != std::string::npos);
  IWS_CHECK(body.find("channel_id") == std::string::npos);    // undefined keys omitted (INV 5)
  IWS_CHECK(body.find("reasoning_effort") == std::string::npos);
  IWS_CHECK(body.find("attachment") == std::string::npos);
}

IWS_TEST(api_http, capabilities_and_settings_endpoints) {
  ApiFixture fx;
  IWS_REQUIRE(fx.up());
  fx.server.route("GET", "/api/v1/capabilities",
                  MockResponse{200,
                               R"([{"id":"arsenal_ocr","enabled":true,"available":true},{"id":"iws_si","enabled":false,"available":false}])",
                               {}});
  fx.server.route("PATCH", "/api/v1/capabilities/arsenal_ocr",
                  MockResponse{200,
                               R"([{"id":"arsenal_ocr","enabled":false,"available":true}])",
                               {}});
  fx.server.route("GET", "/api/v1/settings/guardrails",
                  MockResponse{200, R"({"max_tool_calls":16,"max_rounds":8})", {}});

  const auto caps = fx.api.capabilities();
  IWS_REQUIRE(caps.ok());
  IWS_REQUIRE(caps->size() == 2);
  IWS_CHECK(caps->front().enabled);
  IWS_CHECK(!caps->back().available);

  const auto updated = fx.api.set_capability("arsenal_ocr", false);
  IWS_REQUIRE(updated.ok());
  IWS_REQUIRE(!updated->empty());
  IWS_CHECK(!updated->front().enabled);

  const auto guardrails = fx.api.guardrails();
  IWS_REQUIRE(guardrails.ok());
  IWS_CHECK_EQ(guardrails->max_tool_calls, static_cast<int64_t>(16));
  IWS_CHECK_EQ(guardrails->max_rounds, static_cast<int64_t>(8));
}

IWS_TEST(api_http, non_loopback_base_is_refused) {
  JobQueue jobs{1};
  HttpClient http;
  CookieJar cookies;
  IwsApi api{jobs, http, cookies};
  auto url = iws::net::parse_url("http://example.com:80");
  IWS_REQUIRE(url.ok());
  api.set_base(url.value());
  const auto result = api.health();
  IWS_REQUIRE(!result.ok());
  IWS_CHECK_EQ(result.error().code, std::string("UI_NON_LOOPBACK_URL"));
}

IWS_TEST(api_http, missing_base_returns_ui_error) {
  JobQueue jobs{1};
  HttpClient http;
  CookieJar cookies;
  IwsApi api{jobs, http, cookies};
  const auto result = api.health();
  IWS_REQUIRE(!result.ok());
  IWS_CHECK_EQ(result.error().code, std::string("UI_API_BASE_UNKNOWN"));
}
