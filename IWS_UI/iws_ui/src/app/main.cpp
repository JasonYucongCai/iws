#include <SDL3/SDL.h>
#include <SDL3/SDL_main.h>

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <iostream>
#include <string>
#include <vector>

#include "iws_ui/core/job_queue.h"
#include "iws_ui/core/log.h"
#include "iws_ui/core/settings.h"
#include "iws_ui/core/strings.h"
#include "iws_ui/management/compute_pool.h"
#include "iws_ui/platform/clipboard.h"
#include "iws_ui/platform/window.h"
#include "iws_ui/theme/fonts.h"
#include "iws_ui/theme/theme.h"
#include "../shell/shell.h"

namespace {

struct CliOptions {
  std::string api;
  std::string connection;
  std::string launch_url;
  bool token_stdin = false;
  std::string view = "chat";
  std::string arsenal;
  int width = 0;  // 0 = derived from the display by ui_size
  int height = 0;
  float scale = 0.0f;   // > 0 pins the layout scale
  bool no_compute = false;
  std::string compute_executable;
  std::string compute_workers = "iws_api";
  bool smoke_test = false;
  std::string screenshot;
  int frames = 3;
  bool reset_layout = false;
  bool reduce_motion = false;
  bool demo = false;
  bool console = false;
  std::string log_level;
  std::string log_file;
  bool help = false;
};

void print_usage() {
  std::printf(
      "iws_ui_core " IWS_UI_VERSION "\n"
      "Usage: iws_ui_core [options]\n"
      "  --api <url>             API base URL (default http://127.0.0.1:8787)\n"
      "  --connection <path>     path to connection.json\n"
      "  --launch-url <url>      sign in with a launch link\n"
      "  --token-stdin           read the sign-in token from stdin\n"
      "  --view <chat|projects|sessions|automations|arsenal|spear|iws_si>  initial view\n"
      "  --arsenal <id>          open the Arsenal view with module <id>\n"
      "  --width <px> --height <px>  window client size in points (default: ui_size)\n"
      "  --scale <f>             pin the layout scale (default: automatic, see ui_size)\n"
      "  --no-compute            keep API/markdown work in this process\n"
      "  --compute <path>        compute host executable (default iws_ui_compute next to this exe)\n"
      "  --compute-workers <ids> comma-separated worker ids (default iws_api)\n"
      "  --smoke-test            render a few frames and exit 0\n"
      "  --screenshot <png>      write a PNG of the last frame and exit 0\n"
      "  --frames <n>            frames to render before screenshot/smoke exit (default 3)\n"
      "  --reset-layout          delete imgui.ini before start\n"
      "  --reduce-motion         disable animations\n"
      "  --demo                  open the ImGui demo window\n"
      "  --console               attach to the parent console (Release)\n"
      "  --log-level <debug|info|warn|error> --log-file <path>\n"
      "\n"
      "Environment: IWS_UI_API, IWS_UI_LAUNCH_URL, IWS_UI_SCALE, IWS_UI_COMPUTE,\n"
      "             IWS_UI_COMPUTE_WORKERS\n");
}

CliOptions parse_args(int argc, char** argv) {
  CliOptions o;
  for (int i = 1; i < argc; ++i) {
    const std::string arg = argv[i];
    auto next = [&]() -> std::string {
      if (i + 1 < argc) return argv[++i];
      return {};
    };
    if (arg == "--help" || arg == "-h") o.help = true;
    else if (arg == "--api") o.api = next();
    else if (arg == "--connection") o.connection = next();
    else if (arg == "--launch-url") o.launch_url = next();
    else if (arg == "--token-stdin") o.token_stdin = true;
    else if (arg == "--view") o.view = next();
    else if (arg == "--arsenal") o.arsenal = next();
    else if (arg == "--width") o.width = std::atoi(next().c_str());
    else if (arg == "--height") o.height = std::atoi(next().c_str());
    else if (arg == "--scale") o.scale = static_cast<float>(std::atof(next().c_str()));
    else if (arg == "--no-compute") o.no_compute = true;
    else if (arg == "--compute") o.compute_executable = next();
    else if (arg == "--compute-workers") o.compute_workers = next();
    else if (arg == "--smoke-test") o.smoke_test = true;
    else if (arg == "--screenshot") o.screenshot = next();
    else if (arg == "--frames") o.frames = std::atoi(next().c_str());
    else if (arg == "--reset-layout") o.reset_layout = true;
    else if (arg == "--reduce-motion") o.reduce_motion = true;
    else if (arg == "--demo") o.demo = true;
    else if (arg == "--console") o.console = true;
    else if (arg == "--log-level") o.log_level = next();
    else if (arg == "--log-file") o.log_file = next();
  }
  return o;
}

std::filesystem::path find_repo_root() {
  std::filesystem::path dir = std::filesystem::current_path();
  for (int i = 0; i < 6; ++i) {
    if (std::filesystem::exists(dir / "IWS_Aresenal") || std::filesystem::exists(dir / "IWS_UI")) {
      return dir;
    }
    if (!dir.has_parent_path() || dir.parent_path() == dir) break;
    dir = dir.parent_path();
  }
  return std::filesystem::current_path();
}

std::string resolve_assets_dir() {
  if (const char* env = std::getenv("IWS_UI_ASSETS"); env && *env) return env;
  return iws::platform::base_path() + "assets";
}

std::string env_string(const char* name) {
  const char* value = std::getenv(name);
  return value ? std::string(value) : std::string();
}

std::string compute_host_name() {
#ifdef _WIN32
  return "iws_ui_compute.exe";
#else
  return "iws_ui_compute";
#endif
}

std::vector<std::string> split_csv(const std::string& text) {
  std::vector<std::string> items;
  std::string current;
  for (const char ch : text) {
    if (ch == ',') {
      const std::string item = iws::core::trim(current);
      if (!item.empty()) items.push_back(item);
      current.clear();
    } else {
      current.push_back(ch);
    }
  }
  const std::string item = iws::core::trim(current);
  if (!item.empty()) items.push_back(item);
  return items;
}

iws::core::LogLevel parse_log_level(const std::string& text) {
  const std::string lower = iws::core::to_lower(text);
  if (lower == "debug") return iws::core::LogLevel::Debug;
  if (lower == "warn") return iws::core::LogLevel::Warn;
  if (lower == "error") return iws::core::LogLevel::Error;
  return iws::core::LogLevel::Info;
}

} // namespace

int main(int argc, char** argv) {
  const CliOptions cli = parse_args(argc, argv);
  if (cli.help) {
    print_usage();
    return 0;
  }

  const std::string pref = iws::platform::pref_path();
  const std::string log_file = cli.log_file.empty() ? pref + "logs/iws_ui_core.log" : cli.log_file;
  iws::core::log_init(log_file, parse_log_level(cli.log_level));
  iws::core::log_write(iws::core::LogLevel::Info, "iws_ui_core %s starting", IWS_UI_VERSION);

  iws::core::Settings settings;
  const std::string settings_file = pref + "iws_ui_settings.json";
  settings.load(iws::core::path_from_utf8(settings_file));

  const std::string ini_path = pref + "imgui.ini";
  if (cli.reset_layout) {
    std::error_code ec;
    std::filesystem::remove(iws::core::path_from_utf8(ini_path), ec);
  }

  // Layout scale: --scale > IWS_UI_SCALE > automatic (IWS_UI/ui_size).
  float scale_override = cli.scale;
  if (scale_override <= 0.0f) {
    const std::string env_scale = env_string("IWS_UI_SCALE");
    if (!env_scale.empty()) scale_override = static_cast<float>(std::atof(env_scale.c_str()));
    if (scale_override < 0.0f) scale_override = 0.0f;
  }

  iws::platform::WindowConfig window_config;
  window_config.width = cli.width;
  window_config.height = cli.height;
  const bool automated = cli.smoke_test || !cli.screenshot.empty();

  iws::platform::Window window;
  auto created = window.create(window_config);
  if (!created.ok()) {
    const auto& err = created.error();
    iws::core::log_write(iws::core::LogLevel::Error, "startup failed: %s", err.message.c_str());
    if (window.valid() || true) {
      SDL_ShowSimpleMessageBox(SDL_MESSAGEBOX_ERROR, "IWS", err.message.c_str(), nullptr);
    }
    return err.http_status == 3 ? 3 : 2;
  }
  window.set_ini_path(ini_path);

  // Baseline theme; Shell::update_scale() re-applies the display-derived layout scale per frame.
  iws::theme::apply(1.0f);
  iws::theme::Fonts fonts;
  iws::core::log_write(iws::core::LogLevel::Debug, "loading fonts from %s",
                       resolve_assets_dir().c_str());
  fonts.load(iws::core::path_from_utf8(resolve_assets_dir()));
  iws::theme::set_fonts(&fonts);

  iws::core::JobQueue jobs;

  // Compute processes (TECH §6.x "UI process architecture"). The UI process stays thin: API
  // transport, markdown parsing and other CPU work run in supervised iws_ui_compute processes.
  iws::ui::management::ComputePool compute_pool;
  bool compute_configured = false;
  if (!cli.no_compute) {
    std::string compute_exe = cli.compute_executable;
    if (compute_exe.empty()) compute_exe = env_string("IWS_UI_COMPUTE");
    if (compute_exe.empty()) compute_exe = iws::platform::base_path() + compute_host_name();
    std::string workers_csv = cli.compute_workers;
    if (workers_csv == "iws_api") {
      const std::string env_workers = env_string("IWS_UI_COMPUTE_WORKERS");
      if (!env_workers.empty()) workers_csv = env_workers;
    }
    const auto workers = split_csv(workers_csv);
    for (const auto& worker : workers) {
      iws::ui::management::ComputeProcessSpec spec;
      spec.name = worker;
      spec.executable = iws::core::path_from_utf8(compute_exe);
      spec.args = {"--worker", worker};
      spec.worker_ids = {worker};
      compute_pool.add_process(std::move(spec));
      compute_configured = true;
    }
    if (compute_configured) {
      const bool started = compute_pool.start_all();
      iws::core::log_write(iws::core::LogLevel::Info, "compute host %s (%s): %s",
                           compute_exe.c_str(), workers_csv.c_str(),
                           started ? "running" : "unavailable (in-process fallback)");
      if (!started) compute_configured = false;
    }
  }
  if (!compute_configured) {
    iws::core::log_write(iws::core::LogLevel::Info, "compute processes disabled: in-process mode");
  }

  iws::ui::shell::ShellOptions options;
  options.api_base = cli.api;
  options.launch_url = cli.launch_url;
  options.initial_view = cli.view;
  options.initial_arsenal = cli.arsenal;
  options.demo = cli.demo;
  options.reduce_motion = cli.reduce_motion;
  options.settings_file = settings_file;
  options.repo_root = find_repo_root();
  options.assets_dir = resolve_assets_dir();
  options.compute = compute_configured ? &compute_pool : nullptr;
  options.scale_override = scale_override;

  if (cli.token_stdin) {
    std::string token;
    if (std::getline(std::cin, token)) {
      token = iws::core::trim(token);
      if (!token.empty()) options.launch_url = token;
    }
  }

  iws::ui::shell::Shell shell(jobs, window, settings, fonts, options);
  iws::core::log_write(iws::core::LogLevel::Debug, "shell constructed, starting");
  shell.start();
  iws::core::log_write(iws::core::LogLevel::Debug, "shell started");

  const int required_frames = std::max(3, cli.frames);
  bool quit = false;
  bool shown = false;
  int frame = 0;

  while (!quit) {
    const bool redraw = iws::theme::consume_redraw_request();
    const Uint64 wait_ms = (jobs.has_pending() || redraw) ? 30 : 120;

    SDL_Event event;
    if (SDL_WaitEventTimeout(&event, static_cast<Sint32>(wait_ms))) {
      do {
        if (window.process_event(event)) quit = true;
      } while (SDL_PollEvent(&event));
    }

    jobs.drain_completions();
    shell.tick();

    window.begin_frame();
    shell.draw();
    const bool last_frame = automated && (frame + 1 >= required_frames);
    const std::string* shot = (last_frame && !cli.screenshot.empty()) ? &cli.screenshot : nullptr;
    window.end_frame(shot);
    ++frame;

    if (!shown && frame >= 1) {
      window.show();
      shown = true;
    }
    if (last_frame) {
      if (!cli.screenshot.empty() && !std::filesystem::exists(iws::core::path_from_utf8(cli.screenshot))) {
        iws::core::log_write(iws::core::LogLevel::Error, "screenshot failed: %s", cli.screenshot.c_str());
        return 4;
      }
      quit = true;
    }
  }

  const auto pool_stats = compute_pool.stats();
  iws::core::log_write(iws::core::LogLevel::Info,
                       "compute pool: %llu requests, %llu failures, %llu timeouts, %llu restarts",
                       static_cast<unsigned long long>(pool_stats.requests),
                       static_cast<unsigned long long>(pool_stats.failures),
                       static_cast<unsigned long long>(pool_stats.timeouts),
                       static_cast<unsigned long long>(pool_stats.restarts));
  iws::core::log_write(iws::core::LogLevel::Info, "iws_ui_core exiting after %d frames", frame);
  compute_pool.shutdown();
  iws::core::log_shutdown();
  return 0;
}
