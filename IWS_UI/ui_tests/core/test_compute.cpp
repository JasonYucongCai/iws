// Compute protocol, worker host and process pool (TECH §6.x "UI process architecture").
#include <cstdio>
#include <filesystem>
#include <memory>
#include <string>

#include "iws_test.h"
#include "iws_ui/compute/worker_host.h"
#include "iws_ui/core/strings.h"
#include "iws_ui/management/compute_pool.h"
#include "iws_ui/management/compute_protocol.h"

using namespace iws::ui;
namespace core = iws::core;

namespace {

// Minimal worker exercised through WorkerHost::handle_request (no process needed).
class EchoWorker final : public compute::ComputeWorker {
 public:
  std::string_view id() const override { return "echo"; }
  std::vector<std::string> methods() const override { return {"say", "fail"}; }
  core::Result<core::json::Value> handle(std::string_view method,
                                         const core::json::Value& params) override {
    if (method == "say") {
      if (const core::json::Value* text = params.find("text")) return *text;
      return core::json::Value();
    }
    if (method == "fail") return core::Error{"ECHO_FAILED", "asked to fail", 418};
    return core::Error{"ECHO_UNKNOWN_METHOD", "unknown method", 0};
  }
};

} // namespace

IWS_TEST(compute_protocol, encodes_and_decodes_requests) {
  core::json::Value params = core::json::Value::object();
  params.set("text", std::string("hello"));
  const std::string line = management::encode_request(42, "echo.say", params);
  const management::ComputeMessage message = management::decode(line);
  IWS_CHECK(message.kind == management::ComputeMessage::Kind::Request);
  IWS_CHECK_EQ(message.id, static_cast<std::int64_t>(42));
  IWS_CHECK_EQ(message.method, std::string("echo.say"));
  IWS_CHECK(message.params.find("text") != nullptr);
  IWS_CHECK(message.params.find("text")->as_string() == "hello");
}

IWS_TEST(compute_protocol, encodes_results_errors_and_events) {
  core::json::Value value = core::json::Value::object();
  value.set("n", static_cast<std::int64_t>(7));
  const auto ok = management::decode(management::encode_result(5, value));
  IWS_CHECK(ok.kind == management::ComputeMessage::Kind::Reply);
  IWS_CHECK_EQ(ok.id, static_cast<std::int64_t>(5));
  IWS_CHECK(ok.ok);
  IWS_CHECK_EQ(ok.result.find("n")->as_int(), static_cast<std::int64_t>(7));

  const auto error =
      management::decode(management::encode_error(6, core::Error{"SOME_CODE", "boom", 503}));
  IWS_CHECK(error.kind == management::ComputeMessage::Kind::Reply);
  IWS_CHECK(!error.ok);
  IWS_CHECK_EQ(error.error.code, std::string("SOME_CODE"));
  IWS_CHECK_EQ(error.error.message, std::string("boom"));
  IWS_CHECK_EQ(error.error.http_status, 503);

  core::json::Value data = core::json::Value::object();
  data.set("percent", static_cast<std::int64_t>(50));
  const auto event = management::decode(management::encode_event("progress", data));
  IWS_CHECK(event.kind == management::ComputeMessage::Kind::Event);
  IWS_CHECK_EQ(event.event, std::string("progress"));
  IWS_CHECK_EQ(event.data.find("percent")->as_int(), static_cast<std::int64_t>(50));
}

IWS_TEST(compute_protocol, reports_invalid_lines) {
  const auto not_json = management::decode("{not json");
  IWS_CHECK(not_json.kind == management::ComputeMessage::Kind::Invalid);
  IWS_CHECK(!not_json.parse_error.empty());

  const auto not_object = management::decode("[1,2,3]");
  IWS_CHECK(not_object.kind == management::ComputeMessage::Kind::Invalid);
}

IWS_TEST(worker_host, serves_builtins_and_workers) {
  std::vector<std::unique_ptr<compute::ComputeWorker>> workers;
  workers.push_back(std::make_unique<EchoWorker>());
  compute::WorkerHost host(std::move(workers));
  host.start({});

  auto request = [&host](std::int64_t id, std::string_view method,
                         const core::json::Value& params) {
    return management::decode(host.handle_request(management::encode_request(id, method, params)));
  };
  const core::json::Value empty = core::json::Value::object();

  // hello: protocol version + worker list
  const auto hello = request(1, "hello", empty);
  IWS_REQUIRE(hello.kind == management::ComputeMessage::Kind::Reply && hello.ok);
  IWS_REQUIRE(hello.result.find("protocol") != nullptr);
  IWS_CHECK_EQ(hello.result.find("protocol")->as_int(), static_cast<std::int64_t>(1));
  IWS_REQUIRE(hello.result.find("workers") != nullptr);
  IWS_CHECK_EQ(hello.result.find("workers")->size(), static_cast<std::size_t>(1));
  IWS_CHECK(hello.result.find("workers")->at(0).find("id")->as_string() == "echo");

  // ping
  const auto ping = request(2, "ping", empty);
  IWS_REQUIRE(ping.ok);
  IWS_CHECK(ping.result.find("pong") != nullptr);
  IWS_CHECK(ping.result.find("pong")->as_bool());

  // worker method
  core::json::Value params = core::json::Value::object();
  params.set("text", std::string("hi"));
  const auto say = request(3, "echo.say", params);
  IWS_CHECK(say.kind == management::ComputeMessage::Kind::Reply);
  IWS_CHECK(say.ok);
  IWS_CHECK(say.result.is_string() && say.result.as_string() == "hi");

  // worker error keeps its code and http_status
  const auto fail = request(4, "echo.fail", empty);
  IWS_CHECK(!fail.ok);
  IWS_CHECK_EQ(fail.error.code, std::string("ECHO_FAILED"));
  IWS_CHECK_EQ(fail.error.http_status, 418);

  // unknown worker and malformed method
  const auto missing = request(5, "nope.call", empty);
  IWS_CHECK(!missing.ok);
  IWS_CHECK_EQ(missing.error.code, std::string("UI_COMPUTE_UNKNOWN_WORKER"));

  const auto malformed = request(6, "noseparator", empty);
  IWS_CHECK(!malformed.ok);
  IWS_CHECK_EQ(malformed.error.code, std::string("UI_COMPUTE_UNKNOWN_METHOD"));

  // a reply line is not a request: ignored
  IWS_CHECK(host.handle_request(management::encode_result(7, core::json::Value())).empty());

  // shutdown asks the loop to stop
  const auto shutdown = request(8, "shutdown", empty);
  IWS_REQUIRE(shutdown.ok);
  IWS_CHECK(shutdown.result.find("shutdown") != nullptr);
  IWS_CHECK(shutdown.result.find("shutdown")->as_bool());

  IWS_CHECK_EQ(host.worker_ids().size(), static_cast<std::size_t>(1));
  IWS_CHECK_EQ(host.methods_for("echo").size(), static_cast<std::size_t>(2));
}

#ifdef IWS_COMPUTE_HOST_PATH
IWS_TEST(compute_pool, supervisies_the_compute_host_process) {
  const std::filesystem::path host_exe = core::path_from_utf8(IWS_COMPUTE_HOST_PATH);
  if (!std::filesystem::exists(host_exe)) {
    std::fprintf(stderr, "  SKIP compute host not built: %s\n",
                 core::path_to_utf8(host_exe).c_str());
    return;
  }

  management::ComputePool pool;
  management::ComputeProcessSpec spec;
  spec.name = "markdown";
  spec.executable = host_exe;
  spec.args = {"--worker", "markdown"};
  spec.worker_ids = {"markdown"};
  spec.startup_timeout_ms = 15000;
  pool.add_process(std::move(spec));
  IWS_CHECK(pool.available());
  IWS_CHECK(pool.has_worker("markdown"));
  IWS_CHECK(!pool.has_worker("iws_api"));

  IWS_REQUIRE(pool.start_all());
  const auto processes = pool.status();
  IWS_REQUIRE(processes.size() == 1);
  IWS_CHECK(processes[0].running);
  IWS_CHECK(!processes[0].gave_up);
  IWS_CHECK(processes[0].pid != 0);

  // markdown.parse runs in the compute process and returns the block structure.
  management::ComputeCallOptions options;
  options.worker = "markdown";
  options.method = "markdown.parse";
  core::json::Value params = core::json::Value::object();
  params.set("source", std::string("# Title\n\nHello **world**."));
  options.params = params;
  options.timeout_ms = 15000;
  const auto parsed = pool.call(options);
  IWS_REQUIRE(parsed.ok());
  IWS_CHECK(parsed->find("block_count") != nullptr);
  IWS_CHECK_EQ(parsed->find("block_count")->as_int(), static_cast<std::int64_t>(2));

  // An unknown worker is reported without touching a process.
  management::ComputeCallOptions unknown = options;
  unknown.worker = "iws_api";
  const auto missing = pool.call(unknown);
  IWS_CHECK(!missing.ok());
  IWS_CHECK_EQ(missing.error().code, std::string("UI_COMPUTE_UNAVAILABLE"));

  // A method the worker does not implement comes back as an error reply, not a hang.
  management::ComputeCallOptions bad = options;
  bad.method = "markdown.nope";
  const auto bad_result = pool.call(bad);
  IWS_CHECK(!bad_result.ok());

  IWS_CHECK(pool.stats().requests >= 2);

  pool.shutdown();
  const auto after = pool.status();
  IWS_REQUIRE(after.size() == 1);
  IWS_CHECK(!after[0].running);
  // shutdown is idempotent
  pool.shutdown();
}
#endif
