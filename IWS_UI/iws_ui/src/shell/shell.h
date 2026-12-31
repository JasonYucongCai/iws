#pragma once
#include <cstdint>
#include <filesystem>
#include <memory>
#include <string>
#include <unordered_map>
#include <vector>

#include "iws_size/ui_scale.h"
#include "iws_ui/api/iws_api.h"
#include "iws_ui/arsenal/arsenal_module.h"
#include "iws_ui/core/job_queue.h"
#include "iws_ui/core/settings.h"
#include "iws_ui/markdown/markdown_view.h"
#include "iws_ui/management/compute_client.h"
#include "iws_ui/platform/window.h"
#include "iws_ui/theme/fonts.h"
#include "compute_transport.h"
#include "shell_state.h"

namespace iws::ui::shell {

struct ShellOptions {
  std::string api_base;
  std::string launch_url;
  std::string initial_view = "chat";
  std::string initial_arsenal;
  bool demo = false;
  bool reduce_motion = false;
  std::string settings_file;
  std::filesystem::path repo_root;
  std::string assets_dir;
  // Optional compute processes (TECH §6.x). nullptr = everything in-process.
  management::ComputeClient* compute = nullptr;
  // > 0 pins the layout scale instead of deriving it from the display (ui_size §"Tuning").
  float scale_override = 0.0f;
};

class Shell {
 public:
  Shell(core::JobQueue& jobs, platform::Window& window, core::Settings& settings,
        theme::Fonts& fonts, ShellOptions options);
  ~Shell();

  void start();
  void draw();
  void tick();

  ShellState& state() { return state_; }
  const ShellState& state() const { return state_; }
  api::IwsApi& api() { return api_; }

 private:
  // ---- actions (shell_actions.cpp) ---------------------------------------
  void startup();
  void connect_with_token(std::string raw);
  void finish_sign_in();
  void refresh_workspace(const std::string& created_project_id = "");
  void apply_runtime_defaults();
  void select_session(const std::string& id);
  void load_messages(const std::string& id);
  void create_session();
  void send_message();
  void stop_turn(const std::string& session_id);
  void decide_approval(const std::string& session_id, const std::string& turn_id,
                       const std::string& approval_id, bool allow);
  void poll_activity();
  void navigate(const std::string& view);
  void set_error(const std::string& message);
  void load_capabilities(bool also_inventory);
  void run_capability(const std::string& view_key);
  void attach_capability(const std::string& view_key);
  void detach_capability();
  void load_automations();
  void save_automation_editor();
  void run_automation(const std::string& id);
  void load_backends();
  void load_guardrails();
  void save_backend_editor();
  void load_si_catalog();
  void run_si_operation();
  void open_si_document(const std::string& selector);
  void apply_history_dialog();

  // ---- views (shell_views_*.cpp) -----------------------------------------
  void draw_auth();
  void draw_shell();
  void draw_sidebar();
  void draw_topbar();
  void draw_details();
  void draw_chat();
  void draw_sessions();
  void draw_projects();
  void draw_automations();
  void draw_capability();
  void draw_workbench(const std::string& view_key, bool attached);
  void draw_si();
  void draw_backend_dialog();
  void draw_incidence_dialog();
  void draw_history_dialogs();
  void draw_automation_editor();
  void draw_arsenal_module(const std::string& id);
  void draw_demo_window();

  // ---- helpers -----------------------------------------------------------
  std::string profile_label(const api::ModelProfile& profile) const;
  const api::ModelProfile* selected_profile() const;
  std::string selected_provider() const;
  std::string selected_model() const;
  bool session_turn_in_progress(const std::string& session_id) const;
  PendingTurn* pending_turn(const std::string& session_id);
  ArsenalContext make_arsenal_context();
  ArsenalModule* arsenal_module_for(const std::string& id);
  void run_async_start();
  std::string truncate(const std::string& text, std::size_t max_chars) const;

  core::JobQueue& jobs_;
  platform::Window& window_;
  core::Settings& settings_;
  theme::Fonts& fonts_;
  ShellOptions options_;

  core::Timers timers_;
  net::HttpClient http_;
  net::CookieJar cookies_;
  api::IwsApi api_;

  ShellState state_;
  MarkdownView markdown_;
  std::string token_; // one-time bootstrap token, wiped after use

  // async bookkeeping
  uint64_t message_generation_ = 0;
  uint32_t activity_timer_ = 0;
  uint32_t automation_timer_ = 0;
  bool activity_in_flight_ = false;
  bool diagnostics_in_flight_ = false;
  uint64_t last_diagnostics_count_ = 0;

  // arsenal modules
  std::unordered_map<std::string, std::unique_ptr<ArsenalModule>> arsenal_modules_;
  std::string active_arsenal_module_;

  // view-local UI state
  std::string history_menu_id_;
  ImVec2 history_menu_pos_;
  bool settings_tab_focus_ = false;
  bool show_demo_ = false;
  bool reduce_motion_ = false;

  // fonts / scale (IWS_UI/ui_size)
  void update_scale();
  void set_user_zoom(float zoom);
  size::SizePolicy size_policy_{};
  size::UiScale scale_{};
  float user_zoom_ = 1.0f;
  float applied_scale_ = 0.0f;
  float scale_override_ = 0.0f;

  // compute-process API transport (TECH §6.x)
  std::unique_ptr<ComputeApiTransport> api_transport_;
};

} // namespace iws::ui::shell
