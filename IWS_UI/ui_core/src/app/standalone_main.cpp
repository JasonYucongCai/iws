// Standalone arsenal app entry point (TECH 11.6): iws_arsenal_<id>_app
// Opens one window containing only the selected arsenal module.
#include <SDL3/SDL.h>
#include <SDL3/SDL_main.h>

#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <string>

#include "iws_size/ui_scale.h"
#include "iws_ui/arsenal/arsenal_registry.h"
#include "iws_ui/core/job_queue.h"
#include "iws_ui/core/log.h"
#include "iws_ui/core/settings.h"
#include "iws_ui/core/strings.h"
#include "iws_ui/platform/clipboard.h"
#include "iws_ui/platform/window.h"
#include "iws_ui/theme/fonts.h"
#include "iws_ui/theme/theme.h"
#include "iws_ui/widgets/banner.h"
#include "iws_ui/widgets/buttons.h"
#include "iws_ui/widgets/text.h"

int main(int argc, char** argv) {
  std::string module_id;
  std::string screenshot;
  bool smoke_test = false;
  int frames = 0;
  for (int i = 1; i < argc; ++i) {
    const std::string arg = argv[i];
    if (arg == "--arsenal" && i + 1 < argc) module_id = argv[++i];
    else if (arg == "--screenshot" && i + 1 < argc) screenshot = argv[++i];
    else if (arg == "--smoke-test") smoke_test = true;
    else if (arg == "--frames" && i + 1 < argc) frames = std::atoi(argv[++i]);
    else if (arg == "--help") {
      std::printf("Usage: iws_arsenal_<id>_app [--arsenal <id>] [--smoke-test] [--screenshot png]\n");
      return 0;
    }
  }

  const std::string title = "IWS Arsenal" + (module_id.empty() ? "" : " \xE2\x80\x94 " + module_id);
  iws::platform::WindowConfig config;
  config.title = title;  // size: ui_size default (design size scaled to the display)

  iws::platform::Window window;
  auto created = window.create(config);
  if (!created.ok()) {
    iws::core::log_write(iws::core::LogLevel::Error, "startup failed: %s",
                         created.error().message.c_str());
    SDL_ShowSimpleMessageBox(SDL_MESSAGEBOX_ERROR, "IWS", created.error().message.c_str(), nullptr);
    return 2;
  }

  iws::size::SizePolicy policy{};
  float applied_scale = 0.0f;
  auto update_scale = [&]() {
    const ImVec2 logical = window.logical_size();
    const iws::size::UiScale computed = iws::size::compute_scale(
        window.display_metrics(), iws::size::WindowMetrics{logical.x, logical.y}, 1.0f, policy);
    if (std::fabs(computed.layout_scale - applied_scale) > 0.002f) {
      applied_scale = computed.layout_scale;
      iws::theme::apply(applied_scale);
      window.apply_minimum_layout_size(applied_scale);
    }
  };
  iws::theme::apply(1.0f);
  iws::theme::Fonts fonts;
  const char* env_assets = std::getenv("IWS_UI_ASSETS");
  fonts.load(iws::core::path_from_utf8(env_assets && *env_assets
                                           ? env_assets
                                           : iws::platform::base_path() + "assets"));
  iws::theme::set_fonts(&fonts);

  iws::core::JobQueue jobs;
  iws::core::Settings settings;
  settings.load(iws::core::path_from_utf8(iws::platform::pref_path() + "iws_ui_settings.json"));
  iws::core::Timers timers;

  const iws::ui::ArsenalRegistration* reg = nullptr;
  if (!module_id.empty()) {
    reg = iws::ui::find_arsenal(module_id);
  } else {
    const auto all = iws::ui::registered_arsenals();
    if (!all.empty()) reg = &all.front();
  }

  std::unique_ptr<iws::ui::ArsenalModule> module;
  iws::ui::ArsenalContext context{jobs, settings, timers, fonts, nullptr,
                                  std::filesystem::current_path(), {}, []() { iws::theme::request_redraw(); }};
  if (reg && reg->factory) {
    module = reg->factory();
    if (module) module->on_attach(context);
  }

  const int required_frames = frames > 0 ? frames : (smoke_test || !screenshot.empty() ? 3 : 0);
  bool quit = false;
  bool shown = false;
  int frame = 0;
  while (!quit) {
    const Uint64 wait_ms = jobs.has_pending() || iws::theme::consume_redraw_request() ? 30 : 200;
    SDL_Event event;
    if (SDL_WaitEventTimeout(&event, static_cast<Sint32>(wait_ms))) {
      do {
        if (window.process_event(event)) quit = true;
      } while (SDL_PollEvent(&event));
    }
    jobs.drain_completions();
    timers.tick();
    window.begin_frame();
    update_scale();
    const ImGuiViewport* vp = ImGui::GetMainViewport();
    ImGui::SetNextWindowPos(vp->WorkPos);
    ImGui::SetNextWindowSize(vp->WorkSize);
    ImGui::Begin("##arsenal-app", nullptr,
                 ImGuiWindowFlags_NoDecoration | ImGuiWindowFlags_NoMove |
                     ImGuiWindowFlags_NoSavedSettings | ImGuiWindowFlags_NoBringToFrontOnFocus);
    if (module && reg) {
      iws::ui::widgets::Eyebrow(reg->id.data());
      module->draw(ImGui::GetContentRegionAvail());
    } else {
      iws::ui::widgets::Heading(1, "Arsenal module not found");
      iws::ui::widgets::MutedText("Pass --arsenal <id>. Run iws_ui_core to see the registered modules.");
    }
    ImGui::End();
    const bool last_frame = required_frames > 0 && (frame + 1 >= required_frames);
    const std::string* shot = last_frame && !screenshot.empty() ? &screenshot : nullptr;
    window.end_frame(shot);
    ++frame;
    if (!shown && frame >= 1) {
      window.show();
      shown = true;
    }
    if (last_frame) quit = true;
  }
  if (module) module->on_detach();
  return 0;
}
