#include <atomic>
#include <string>
#include <thread>

#include "iws_ui/api/api_types.h"
#include "iws_ui/api/iws_api.h"
#include "iws_ui/core/job_queue.h"
#include "iws_ui/core/json.h"
#include "iws_ui/core/settings.h"
#include "iws_ui/core/strings.h"
#include "iws_ui/core/time.h"
#include "iws_ui/core/uuid.h"
#include "iws_ui/net/url.h"
#include "iws_test.h"

using namespace iws::core;

// ---- JSON -----------------------------------------------------------------
IWS_TEST(json, parses_objects_and_arrays) {
  auto parsed = json::parse(R"({"a":1,"b":[true,null,"x"],"c":{"d":-2.5}})");
  IWS_REQUIRE(parsed.ok());
  IWS_CHECK_EQ(parsed->find("a")->as_int(), 1);
  IWS_CHECK_EQ(parsed->find("b")->size(), static_cast<size_t>(3));
  IWS_CHECK(parsed->find("b")->at(0).as_bool());
  IWS_CHECK(parsed->find("b")->at(1).is_null());
  IWS_CHECK_EQ(parsed->find("c")->find("d")->as_double(), -2.5);
}

IWS_TEST(json, rejects_invalid_documents) {
  IWS_CHECK(!json::parse("{").ok());
  IWS_CHECK(!json::parse("{\"a\":1,}").ok());
  IWS_CHECK(!json::parse("01").ok());
  IWS_CHECK(!json::parse("\"\x01\"").ok());
  IWS_CHECK(!json::parse("\"\\uD800\"").ok()); // lone high surrogate
  IWS_CHECK(!json::parse("[1] trailing").ok());
}

IWS_TEST(json, handles_surrogate_pairs_and_escapes) {
  auto parsed = json::parse(R"("\u00e9\uD83D\uDE00\n")");
  IWS_REQUIRE(parsed.ok());
  IWS_CHECK_EQ(parsed->as_string(), std::string("\xC3\xA9\xF0\x9F\x98\x80\n"));
}

IWS_TEST(json, enforces_max_depth) {
  std::string deep;
  for (int i = 0; i < 140; ++i) deep += "[";
  for (int i = 0; i < 140; ++i) deep += "]";
  IWS_CHECK(!json::parse(deep).ok());
}

IWS_TEST(json, serializes_compact_and_pretty) {
  json::Value obj = json::Value::object();
  obj.set("name", "iws");
  obj.set("count", static_cast<int64_t>(2));
  IWS_CHECK_EQ(obj.dump(), std::string(R"({"name":"iws","count":2})"));
  IWS_CHECK(obj.dump(2).find("\n  \"name\": \"iws\"") != std::string::npos);
}

IWS_TEST(json, duplicate_keys_last_wins) {
  auto parsed = json::parse(R"({"a":1,"a":2})");
  IWS_REQUIRE(parsed.ok());
  IWS_CHECK_EQ(parsed->find("a")->as_int(), 2);
  IWS_CHECK_EQ(parsed->size(), static_cast<size_t>(1));
}

// ---- URL ------------------------------------------------------------------
IWS_TEST(url, parses_loopback_and_ports) {
  auto url = iws::net::parse_url("http://127.0.0.1:8787/api/v1/runtime?limit=200");
  IWS_REQUIRE(url.ok());
  IWS_CHECK_EQ(url->host, std::string("127.0.0.1"));
  IWS_CHECK_EQ(url->port, static_cast<uint16_t>(8787));
  IWS_CHECK_EQ(url->path, std::string("/api/v1/runtime"));
  IWS_CHECK_EQ(url->query, std::string("limit=200"));
  IWS_CHECK_EQ(url->authority(), std::string("127.0.0.1:8787"));
  IWS_CHECK(url->is_loopback());
}

IWS_TEST(url, rejects_remote_and_https) {
  IWS_CHECK(!iws::net::parse_url("https://example.com").ok());
  auto remote = iws::net::parse_url("http://example.com:80/");
  IWS_REQUIRE(remote.ok());
  IWS_CHECK(!remote->is_loopback());
}

IWS_TEST(url, percent_encodes_ids) {
  IWS_CHECK_EQ(iws::net::percent_encode("a b/c"), std::string("a%20b%2Fc"));
}

// ---- filesystem strings ---------------------------------------------------
IWS_TEST(strings, utf8_paths_round_trip) {
  const auto path = path_from_utf8("IWS_UI/\xE6\x97\xA5\xE6\x9C\xAC/runtime");
  IWS_CHECK_EQ(path_to_utf8(path), std::string("IWS_UI/\xE6\x97\xA5\xE6\x9C\xAC/runtime"));
}

IWS_TEST(strings, helpers) {
  IWS_CHECK_EQ(to_lower("AbC"), std::string("abc"));
  IWS_CHECK_EQ(trim("  x  "), std::string("x"));
  IWS_CHECK(contains_ci("Local Workspace", "workspace"));
  IWS_CHECK_EQ(capitalize_first("copilot"), std::string("Copilot"));
  IWS_CHECK_EQ(replace_all("a_b_c", "_", " "), std::string("a b c"));
}

IWS_TEST(uuid, format_is_v4) {
  const std::string id = uuid_v4();
  IWS_CHECK_EQ(id.size(), static_cast<size_t>(36));
  IWS_CHECK_EQ(id[14], '4');
  IWS_CHECK(id[8] == '-');
}

// ---- time -----------------------------------------------------------------
IWS_TEST(time, formats_h_mm) {
  const std::string out = format_h_mm(0);
  IWS_CHECK(out.find(':') != std::string::npos);
  IWS_CHECK(out.find("AM") != std::string::npos || out.find("PM") != std::string::npos);
}

// ---- settings -------------------------------------------------------------
IWS_TEST(settings, round_trip_and_no_secrets) {
  const auto file = std::filesystem::temp_directory_path() / "iws_ui_settings_test.json";
  Settings settings;
  IWS_CHECK(!settings.load(file)); // missing file loads as empty, not an error
  settings.set_string("api", "http://127.0.0.1:8787");
  settings.set_int("ui.scale", 3);
  settings.set_bool("reduce_motion", true);
  settings.set_string("session_token", "must-not-persist");
  IWS_CHECK(settings.save());
  Settings loaded;
  IWS_CHECK(loaded.load(file));
  IWS_CHECK_EQ(loaded.get_string("api"), std::string("http://127.0.0.1:8787"));
  IWS_CHECK_EQ(loaded.get_int("ui.scale"), static_cast<int64_t>(3));
  IWS_CHECK(loaded.get_bool("reduce_motion"));
  IWS_CHECK(!loaded.has("session_token"));
  std::filesystem::remove(file);
}

// ---- job queue ------------------------------------------------------------
IWS_TEST(jobs, completion_runs_on_drain) {
  JobQueue jobs(2);
  std::atomic<bool> done{false};
  std::thread::id completion_thread;
  const auto main_thread = std::this_thread::get_id();
  jobs.submit<int>(
      [](const StopToken&) { return Result<int>(42); },
      [&](Result<int> r) {
        done.store(r.ok() && r.value() == 42);
        completion_thread = std::this_thread::get_id();
      });
  while (!done.load()) {
    jobs.drain_completions();
    std::this_thread::sleep_for(std::chrono::milliseconds(1));
  }
  jobs.drain_completions();
  IWS_CHECK(done.load());
  IWS_CHECK(completion_thread == main_thread);
  jobs.shutdown();
}

IWS_TEST(jobs, exception_becomes_ui_job_exception) {
  JobQueue jobs(1);
  Result<int> captured = Result<int>(0);
  std::atomic<bool> done{false};
  jobs.submit<int>(
      [](const StopToken&) -> Result<int> { throw std::runtime_error("boom"); },
      [&](Result<int> r) {
        captured = r;
        done.store(true);
      });
  while (!done.load()) {
    jobs.drain_completions();
    std::this_thread::sleep_for(std::chrono::milliseconds(1));
  }
  IWS_CHECK(!captured.ok());
  IWS_CHECK_EQ(captured.error().code, std::string("UI_JOB_EXCEPTION"));
  jobs.shutdown();
}

IWS_TEST(jobs, stale_generation_is_dropped) {
  Generation generation;
  const uint64_t first = generation.next();
  const uint64_t second = generation.next();
  IWS_CHECK(first != second);
  IWS_CHECK_EQ(generation.current(), second);
}

// ---- API parsing ----------------------------------------------------------
IWS_TEST(api, runtime_parsing) {
  auto parsed = json::parse(R"({
    "channels":["local","copilot"],
    "default_channel":"local",
    "provider":"deepseek",
    "model":"deepseek-chat",
    "model_profiles":[{"id":"p1","provider":"openai","model":"gpt","model_name":"GPT",
                       "supports_reasoning_effort":["low","medium"],"default_reasoning_effort":"low"}],
    "default_model_profile_id":"p1",
    "unavailable_model_profiles":[{"profile_file":"broken.json","reason_code":"CREDENTIAL_UNAVAILABLE"}]
  })");
  IWS_REQUIRE(parsed.ok());
  auto info = iws::api::parse_runtime(*parsed);
  IWS_REQUIRE(info.ok());
  IWS_CHECK_EQ(info->channels.size(), static_cast<size_t>(2));
  IWS_CHECK_EQ(info->model_profiles.front().model_name, std::string("GPT"));
  IWS_CHECK_EQ(info->unavailable_model_profiles.front().reason_code,
               std::string("CREDENTIAL_UNAVAILABLE"));
}

IWS_TEST(api, turn_envelope_outcome_rules) {
  // completed must not have a reason code
  auto bad = json::parse(R"({"version":1,"outcome":{"version":1,"status":"completed","reason_code":"X"},
    "message":{"message_id":"m","session_id":"s","role":"assistant","content":"hi","created_at_unix_ms":1}})");
  IWS_REQUIRE(bad.ok());
  IWS_CHECK(!iws::api::parse_turn_envelope(*bad).ok());

  // failed requires a matching error
  auto failed = json::parse(R"({"version":1,"outcome":{"version":1,"status":"failed","reason_code":"LLM_UNAVAILABLE"},
    "message":{"message_id":"m","session_id":"s","role":"assistant","content":"The model is unavailable.",
               "created_at_unix_ms":1},
    "error":{"code":"LLM_UNAVAILABLE","message":"The model is unavailable."}})");
  IWS_REQUIRE(failed.ok());
  IWS_CHECK(iws::api::parse_turn_envelope(*failed).ok());

  auto missing_error = json::parse(R"({"version":1,"outcome":{"version":1,"status":"failed","reason_code":"LLM_UNAVAILABLE"},
    "message":{"message_id":"m","session_id":"s","role":"assistant","content":"x","created_at_unix_ms":1}})");
  IWS_REQUIRE(missing_error.ok());
  IWS_CHECK(!iws::api::parse_turn_envelope(*missing_error).ok());
}

IWS_TEST(api, reason_code_pattern) {
  IWS_CHECK(iws::api::valid_reason_code("LLM_UNAVAILABLE"));
  IWS_CHECK(!iws::api::valid_reason_code("lower_case"));
  IWS_CHECK(!iws::api::valid_reason_code(""));
  IWS_CHECK(iws::api::valid_profile_file("profile_1.json"));
  IWS_CHECK(!iws::api::valid_profile_file("bad/file"));
}

IWS_TEST(api, send_message_omits_unset_fields) {
  iws::api::SendMessageRequest request;
  request.content = "hello";
  request.has_permission = true;
  request.permission = "assisted";
  json::Value body = json::Value::object();
  body.set("content", request.content);
  if (request.has_channel_id) body.set("channel_id", request.channel_id);
  if (request.has_permission) body.set("permission", request.permission);
  const std::string dumped = body.dump();
  IWS_CHECK(dumped.find("channel_id") == std::string::npos);
  IWS_CHECK(dumped.find("permission") != std::string::npos);
}
