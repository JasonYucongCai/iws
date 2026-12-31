#include <chrono>
#include <cstdio>
#include <string>
#include <thread>
#include <vector>

#include "imgui.h"
#include "iws_ui/core/settings.h"
#include "iws_ui/platform/window.h"
#include "iws_ui/theme/fonts.h"
#include "mock_http_server.h"
#include "shell.h"
#include "ui_driver.h"
#include "iws_test.h"

using iws::core::JobQueue;
using iws::core::Settings;
using iws::ui::shell::Shell;
using iws::ui::shell::ShellOptions;
using iws::ui::shell::token_from_launch_value;
using iws_test::MockHttpServer;
using iws_test::MockResponse;
using iws_test::UiDriver;

namespace {

template <class Pred>
bool wait_until(JobQueue& jobs, Pred predicate, int timeout_ms = 10000) {
  const auto deadline = std::chrono::steady_clock::now() + std::chrono::milliseconds(timeout_ms);
  while (std::chrono::steady_clock::now() < deadline) {
    jobs.drain_completions();
    if (predicate()) return true;
    std::this_thread::sleep_for(std::chrono::milliseconds(2));
  }
  jobs.drain_completions();
  return predicate();
}

// Owns the services a shell needs; a real window is not required for drawing (content scale 1).
struct ShellFixture {
  UiDriver driver;
  JobQueue jobs{2};
  Settings settings;
  iws::theme::Fonts fonts;
  iws::platform::Window window;
  std::unique_ptr<Shell> shell;

  void create(ShellOptions options) {
    shell = std::make_unique<Shell>(jobs, window, settings, fonts, std::move(options));
  }
};

const char* kRuntimeJson = R"({
  "channels": ["local", "copilot"],
  "default_channel": "local",
  "provider": "deepseek",
  "model": "deepseek-chat",
  "model_profiles": [
    {"id": "p1", "provider": "deepseek", "model": "deepseek-chat", "model_name": "DeepSeek Chat",
     "supports_reasoning_effort": ["low", "high"], "default_reasoning_effort": "low"}
  ],
  "default_model_profile_id": "p1"
})";

} // namespace

// ---------------------------------------------------------------------------
// INV 1 "Token bootstrap": token extraction from the launch link
// ---------------------------------------------------------------------------
IWS_TEST(shell, token_from_launch_value_rules) {
  IWS_CHECK_EQ(token_from_launch_value("http://127.0.0.1:8787/#token=abc123"),
               std::string("abc123"));
  IWS_CHECK_EQ(token_from_launch_value("http://127.0.0.1:8787/#token=abc123&other=1"),
               std::string("abc123"));
  IWS_CHECK_EQ(token_from_launch_value("   raw-token   "), std::string("raw-token"));
  IWS_CHECK_EQ(token_from_launch_value("http://127.0.0.1:8787/"), std::string(""));
  IWS_CHECK_EQ(token_from_launch_value(""), std::string(""));
}

// ---------------------------------------------------------------------------
// INV 1 "Auth screen": shown when auth is required, invalid input gives the exact error
// ---------------------------------------------------------------------------
IWS_TEST(shell, auth_screen_requires_token) {
  ShellFixture fx;
  ShellOptions options;
  fx.create(options);
  auto& shell = *fx.shell;
  shell.state().auth_required = true;

  fx.driver.frames(2, [&]() { shell.draw(); });
  IWS_CHECK(fx.driver.exists("Connect locally"));
  IWS_CHECK(fx.driver.exists("Launch link or token") == false); // label is drawn as text, not a probe

  // Blank token -> INV 1 auth screen error
  IWS_CHECK(fx.driver.click("Connect locally", [&]() { shell.draw(); }));
  IWS_CHECK_EQ(shell.state().error,
               std::string("Paste your configured sign-in token or a fresh launch link."));
  IWS_CHECK(shell.state().auth_required);
}

// ---------------------------------------------------------------------------
// INV 1 startup sequence against a mock backend: health, bootstrap, runtime defaults
// ---------------------------------------------------------------------------
IWS_TEST(shell, sign_in_with_mock_backend_applies_defaults) {
  MockHttpServer server;
  IWS_REQUIRE(server.start());
  server.route("GET", "/api/v1/health", MockResponse{200, R"({"status":"ready"})", {}});
  server.route("POST", "/api/v1/auth/bootstrap",
               MockResponse{200, R"({"authenticated":true})",
                            {{"Set-Cookie", "iws_session=sess1; Path=/; HttpOnly"}}});
  server.route("GET", "/api/v1/runtime", MockResponse{200, kRuntimeJson, {}});
  server.route("GET", "/api/v1/sessions?limit=200", MockResponse{200, R"([])", {}});
  server.route("GET", "/api/v1/projects", MockResponse{200, R"([])", {}});

  ShellFixture fx;
  ShellOptions options;
  options.api_base = server.base_url();
  options.launch_url = "http://127.0.0.1:8787/#token=test-token";
  fx.create(options);
  auto& shell = *fx.shell;

  shell.start();
  const bool ready = wait_until(fx.jobs, [&]() {
    return shell.state().service_ready && shell.state().runtime.has_value() &&
           !shell.state().auth_required && !shell.state().loading;
  });
  IWS_REQUIRE(ready);

  // INV 1 startup: runtime defaults
  IWS_CHECK_EQ(shell.state().agent_channel, std::string("local"));
  IWS_CHECK_EQ(shell.state().model_profile_id, std::string("p1"));
  IWS_CHECK_EQ(shell.state().reasoning_effort, std::string("low")); // profile default supported
  IWS_CHECK(shell.state().error.empty());

  // The bootstrap token was sent to the backend once
  bool saw_bootstrap = false;
  for (const auto& request : server.requests()) {
    if (request.method == "POST" && request.path == "/api/v1/auth/bootstrap") {
      saw_bootstrap = request.body.find("\"token\":\"test-token\"") != std::string::npos;
    }
  }
  IWS_CHECK(saw_bootstrap);

  // The shell draws the chat view with the standard controls
  fx.driver.frames(2, [&]() { shell.draw(); });
  IWS_CHECK(fx.driver.exists("Refresh"));
  IWS_CHECK(fx.driver.exists("Send message"));
  IWS_CHECK(fx.driver.exists("New conversation") || fx.driver.exists("+ New conversation"));
  IWS_CHECK(fx.driver.exists("Sessions"));
  IWS_CHECK(fx.driver.exists("Automations"));
  IWS_CHECK(fx.driver.exists("Arsenal"));
  IWS_CHECK(fx.driver.exists("Spear"));
  IWS_CHECK(fx.driver.exists("IWS_SI"));
  IWS_CHECK(fx.driver.exists("Projects"));
}

// ---------------------------------------------------------------------------
// INV 1 errors: an invalid launch link returns to the auth screen with the banner text
// ---------------------------------------------------------------------------
IWS_TEST(shell, invalid_launch_link_returns_to_auth_screen) {
  MockHttpServer server;
  IWS_REQUIRE(server.start());
  server.route("GET", "/api/v1/health", MockResponse{200, R"({"status":"ready"})", {}});
  server.route("POST", "/api/v1/auth/bootstrap",
               MockResponse{401,
                            R"({"error":{"code":"AUTH_REQUIRED","message":"invalid token"}})",
                            {}});

  ShellFixture fx;
  ShellOptions options;
  options.api_base = server.base_url();
  options.launch_url = "http://127.0.0.1:8787/#token=expired";
  fx.create(options);
  auto& shell = *fx.shell;

  shell.start();
  IWS_REQUIRE(wait_until(fx.jobs, [&]() {
    return shell.state().auth_required && !shell.state().auth_connecting;
  }));
  IWS_CHECK_EQ(shell.state().error,
               std::string("The launch link is invalid or expired. Use your configured sign-in "
                           "token or a fresh launch link."));

  fx.driver.frames(2, [&]() { shell.draw(); });
  IWS_CHECK(fx.driver.exists("Connect locally"));
}

// ---------------------------------------------------------------------------
// INV 1–2: every view draws headless with the IWS theme
// ---------------------------------------------------------------------------
IWS_TEST(shell, every_view_renders) {
  ShellFixture fx;
  ShellOptions options;
  fx.create(options);
  auto& shell = *fx.shell;

  const auto draw_view = [&](const std::string& view, const std::string& probe_label) {
    shell.state().view = view;
    fx.driver.frames(2, [&]() { shell.draw(); });
    const bool found = fx.driver.exists(probe_label);
    if (!found) std::fprintf(stderr, "  view '%s' did not register probe '%s'\n", view.c_str(),
                             probe_label.c_str());
    IWS_CHECK(found);
  };
  shell.state().capability.loaded = true;
  shell.state().capability.capabilities = {
      {"arsenal_ocr", true, true}, {"spear_catalog", true, true}, {"iws_si", false, true}};
  draw_view("chat", "Refresh");
  draw_view("sessions", "Search sessions");
  draw_view("projects", "+ New project");
  draw_view("automations", "Refresh automations");
  draw_view("arsenal", "Open OCR");
  draw_view("spear", "Open Data source catalog");
  draw_view("iws_si", "Enable IWS_SI for agents");
}

// ---------------------------------------------------------------------------
// INV 2.0: "Use Offline" appears for LLM_UNAVAILABLE with an offline profile available
// ---------------------------------------------------------------------------
IWS_TEST(shell, use_offline_switches_profile) {
  ShellFixture fx;
  ShellOptions options;
  fx.create(options);
  auto& shell = *fx.shell;
  auto& state = shell.state();

  iws::api::RuntimeInfo runtime;
  runtime.channels = {"local"};
  runtime.default_channel = "local";
  runtime.provider = "deepseek";
  runtime.model = "deepseek-chat";
  runtime.default_model_profile_id = "p1";
  iws::api::ModelProfile remote;
  remote.id = "p1";
  remote.provider = "deepseek";
  remote.model = "deepseek-chat";
  remote.model_name = "DeepSeek Chat";
  iws::api::ModelProfile offline;
  offline.id = "off";
  offline.provider = "offline";
  offline.model = "offline";
  runtime.model_profiles = {remote, offline};
  state.runtime = runtime;
  state.agent_channel = "local";
  state.model_profile_id = "p1";
  state.service_ready = true;
  state.loading = false;
  state.active_session = "s1";
  state.view = "chat";

  iws::api::ChatMessage message;
  message.message_id = "m1";
  message.session_id = "s1";
  message.role = "assistant";
  message.content = "The model is unavailable.";
  message.created_at_unix_ms = 1;
  iws::api::Outcome outcome;
  outcome.status = "failed";
  outcome.reason_code = "LLM_UNAVAILABLE";
  message.outcome = outcome;
  state.messages = {message};

  fx.driver.frames(2, [&]() { shell.draw(); });
  IWS_REQUIRE(fx.driver.exists("Use Offline"));
  IWS_CHECK(fx.driver.click("Use Offline", [&]() { shell.draw(); }));
  IWS_CHECK_EQ(state.model_profile_id, std::string("off"));
  IWS_CHECK(state.reasoning_effort.empty());
}

// ---------------------------------------------------------------------------
// INV 2.0 send flow: the composer message becomes an optimistic pending turn
// ---------------------------------------------------------------------------
IWS_TEST(shell, composer_sends_and_marks_pending_turn) {
  ShellFixture fx;
  ShellOptions options;
  fx.create(options);
  auto& shell = *fx.shell;
  auto& state = shell.state();

  iws::api::RuntimeInfo runtime;
  runtime.channels = {"local"};
  runtime.default_channel = "local";
  runtime.provider = "deepseek";
  runtime.model = "deepseek-chat";
  state.runtime = runtime;
  state.agent_channel = "local";
  state.service_ready = true;
  state.loading = false;
  state.active_session = "s1";
  state.view = "chat";
  state.draft = "Hello assistant";

  fx.driver.frames(2, [&]() { shell.draw(); });
  IWS_REQUIRE(fx.driver.click("Send message", [&]() { shell.draw(); }));
  IWS_CHECK(state.busy);
  IWS_CHECK(state.draft.empty());
  IWS_CHECK_EQ(state.pending_turns.count("s1"), static_cast<size_t>(1));
  IWS_CHECK(state.pending_turns["s1"].message.content == "Hello assistant");

  // The queued job fails quickly without a backend; draining keeps the shell in a clean state.
  wait_until(fx.jobs, [&]() { return !state.busy; });
  IWS_CHECK(!state.busy);
}
