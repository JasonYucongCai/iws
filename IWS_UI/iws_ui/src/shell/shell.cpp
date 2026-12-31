#include "shell.h"

#include <algorithm>
#include <cmath>

#include "iws_ui/core/log.h"
#include "iws_ui/core/strings.h"
#include "iws_ui/core/time.h"
#include "iws_ui/platform/clipboard.h"
#include "iws_ui/theme/icons.h"
#include "iws_ui/theme/theme.h"
#include "iws_ui/theme/tokens.h"
#include "iws_ui/widgets/badges.h"
#include "iws_ui/widgets/banner.h"
#include "iws_ui/widgets/buttons.h"
#include "iws_ui/widgets/card.h"
#include "iws_ui/widgets/kv_table.h"
#include "iws_ui/widgets/probe.h"
#include "iws_ui/widgets/progress.h"
#include "iws_ui/widgets/text.h"
#include "imgui.h"
#include "imgui_stdlib.h"

namespace iws::ui::shell {
namespace {

using namespace iws::theme;

bool nav_item(const char* label, Icon icon, bool active, bool disabled) {
  ImGui::PushID(label);
  const float width = ImGui::GetContentRegionAvail().x;
  const ImVec2 size(width, dp(36));
  const ImVec2 pos = ImGui::GetCursorScreenPos();
  if (disabled) ImGui::BeginDisabled();
  const bool clicked = ImGui::InvisibleButton("##nav", size);
  const bool hovered = ImGui::IsItemHovered();
  if (disabled) ImGui::EndDisabled();
  ImDrawList* dl = ImGui::GetWindowDrawList();
  if (active) {
    dl->AddRectFilled(pos, pos + size, colors::nav_active, dp(8));
  } else if (hovered && !disabled) {
    dl->AddRectFilled(pos, pos + size, colors::nav_hover, dp(8));
  }
  const ImU32 fg = disabled ? colors::muted : (active ? colors::green : colors::ink);
  draw_icon(dl, icon, pos + ImVec2(dp(20), size.y * 0.5f), dp(16), fg);
  dl->AddText(ImVec2(pos.x + dp(38), pos.y + (size.y - ImGui::GetFontSize()) * 0.5f), fg, label);
  IWS_PROBE(label, ImVec4(pos.x, pos.y, size.x, size.y), "nav");
  ImGui::PopID();
  return clicked && !disabled;
}

} // namespace

Shell::Shell(core::JobQueue& jobs, platform::Window& window, core::Settings& settings,
             theme::Fonts& fonts, ShellOptions options)
    : jobs_(jobs),
      window_(window),
      settings_(settings),
      fonts_(fonts),
      options_(std::move(options)),
      api_(jobs, http_, cookies_) {
  state_.view = options_.initial_view.empty() ? "chat" : options_.initial_view;
  state_.arsenal_subview = options_.initial_arsenal;
  reduce_motion_ = options_.reduce_motion;
  show_demo_ = options_.demo;
  scale_override_ = options_.scale_override;
  user_zoom_ = size::clamp_user_zoom(
      static_cast<float>(settings_.get_double("ui.zoom", 1.0)), size_policy_);
  if (options_.compute && options_.compute->has_worker("iws_api")) {
    api_transport_ = std::make_unique<ComputeApiTransport>(*options_.compute);
    api_.set_transport(api_transport_.get());
  }
  markdown_.set_link_policy(LinkPolicy{
      [](std::string_view) { return false; },
      [](std::string_view href) { (void)platform::open_url(href); },
      true,
  });
}

Shell::~Shell() {
  if (activity_timer_ != 0) timers_.cancel(activity_timer_);
  if (automation_timer_ != 0) timers_.cancel(automation_timer_);
  for (auto& [id, module] : arsenal_modules_) {
    if (module) module->on_detach();
  }
  if (!token_.empty()) {
    std::fill(token_.begin(), token_.end(), '\0');
    token_.clear();
  }
}

void Shell::start() {
  // Resolve the API base URL: --api, IWS_UI_API, connection.json, default.
  std::string base = options_.api_base;
  if (base.empty()) {
    const char* env = std::getenv("IWS_UI_API");
    if (env && *env) base = env;
  }
  if (base.empty()) {
    const std::filesystem::path candidates[] = {
        options_.repo_root / "IWS_UI" / "runtime" / "connection.json",
        options_.repo_root / "assets" / "20261229 pyside6 IWS_UI" / "runtime" / "connection.json",
    };
    for (const auto& path : candidates) {
      if (!std::filesystem::exists(path)) continue;
      core::Settings conn;
      if (conn.load(path)) {
        const std::string authority = conn.get_string("payload.api_authority");
        if (!authority.empty()) {
          base = "http://" + authority;
          break;
        }
      }
    }
  }
  if (base.empty()) base = "http://127.0.0.1:8787";
  auto url = net::parse_url(base);
  if (url.ok()) {
    api_.set_base(url.value());
  } else {
    set_error("The configured API address is invalid: " + base);
  }

  // Launch URL / token from environment or CLI.
  std::string launch = options_.launch_url;
  if (launch.empty()) {
    if (const char* env = std::getenv("IWS_UI_LAUNCH_URL"); env && *env) launch = env;
  }
  if (!launch.empty()) {
    const size_t hash = launch.find("#token=");
    if (hash != std::string::npos) {
      token_ = launch.substr(hash + 7);
      const size_t amp = token_.find('&');
      if (amp != std::string::npos) token_.resize(amp);
    } else if (launch.find("://") == std::string::npos) {
      token_ = core::trim(launch);
    }
  }

  // Activity polling every 350 ms (UI thread timer only; skips while in flight).
  activity_timer_ = timers_.every(0.35, [this]() { poll_activity(); });

  startup();
}

void Shell::tick() { timers_.tick(); }

// IWS_UI/ui_size/UI_SIZE_SCALING.md — one layout scale derived from the hosting display, the
// window size and the user zoom; nothing else in the UI reads raw DPI.
void Shell::update_scale() {
  const iws::size::DisplayMetrics display = window_.display_metrics();
  const ImVec2 logical = window_.logical_size();
  const iws::size::WindowMetrics window_metrics{logical.x, logical.y};
  scale_ = iws::size::compute_scale(display, window_metrics, user_zoom_, size_policy_);
  float layout = scale_.layout_scale;
  if (scale_override_ > 0.0f) {
    layout = std::clamp(scale_override_, size_policy_.min_layout_scale,
                        size_policy_.max_layout_scale);
    scale_.layout_scale = layout;
  }
  if (std::fabs(layout - applied_scale_) > 0.002f) {
    applied_scale_ = layout;
    theme::apply(layout);
    window_.apply_minimum_layout_size(layout);
  }
}

void Shell::set_user_zoom(float zoom) {
  const float clamped = size::clamp_user_zoom(zoom, size_policy_);
  if (std::fabs(clamped - user_zoom_) < 0.0005f) return;
  user_zoom_ = clamped;
  settings_.set_double("ui.zoom", static_cast<double>(user_zoom_));
  settings_.save();
}

void Shell::draw() {
  update_scale();
  ImGuiIO& io = ImGui::GetIO();
  if (io.KeyCtrl) {
    if (ImGui::IsKeyPressed(ImGuiKey_Equal, false) || ImGui::IsKeyPressed(ImGuiKey_KeypadAdd, false)) {
      set_user_zoom(user_zoom_ + 0.1f);
    } else if (ImGui::IsKeyPressed(ImGuiKey_Minus, false) ||
               ImGui::IsKeyPressed(ImGuiKey_KeypadSubtract, false)) {
      set_user_zoom(user_zoom_ - 0.1f);
    } else if (ImGui::IsKeyPressed(ImGuiKey_0, false)) {
      set_user_zoom(1.0f);
    }
  }

  probe::clear();

  if (state_.auth_required && !state_.service_ready) {
    // Still allow the auth screen when the service is not ready.
  }
  if (state_.auth_required) {
    draw_auth();
  } else {
    draw_shell();
  }
  draw_incidence_dialog();
  draw_history_dialogs();
  draw_automation_editor();
  if (state_.settings_open) draw_backend_dialog();
#ifdef IWS_UI_IMGUI_DEMO
  if (show_demo_) ImGui::ShowDemoWindow(&show_demo_);
#else
  show_demo_ = false;
#endif
}

// ---------------------------------------------------------------------------
// Auth screen (INV 1 "Auth screen")
// ---------------------------------------------------------------------------
void Shell::draw_auth() {
  const ImGuiViewport* vp = ImGui::GetMainViewport();
  ImDrawList* dl = ImGui::GetBackgroundDrawList();
  dl->AddRectFilled(vp->WorkPos, vp->WorkPos + vp->WorkSize, colors::page);
  // Green 9px strip on the left edge
  dl->AddRectFilled(vp->WorkPos, vp->WorkPos + ImVec2(dp(9), vp->WorkSize.y), colors::green);
  // "IW" mark top-left
  dl->AddRectFilled(vp->WorkPos + ImVec2(dp(28), dp(24)), vp->WorkPos + ImVec2(dp(62), dp(58)),
                    colors::green, dp(10));
  dl->AddText(ImVec2(vp->WorkPos.x + dp(37), vp->WorkPos.y + dp(31)), IM_COL32_WHITE, "IW");

  ImGui::SetNextWindowPos(vp->WorkPos + vp->WorkSize * 0.5f, ImGuiCond_Always, ImVec2(0.5f, 0.45f));
  ImGui::SetNextWindowSize(ImVec2(dp(410), 0));
  ImGui::PushStyleVar(ImGuiStyleVar_WindowPadding, ImVec2(dp(28), dp(26)));
  ImGui::PushStyleVar(ImGuiStyleVar_WindowRounding, dp(14));
  ImGui::PushStyleColor(ImGuiCol_WindowBg, ImGui::ColorConvertU32ToFloat4(colors::paper));
  const ImGuiWindowFlags flags = ImGuiWindowFlags_NoDecoration | ImGuiWindowFlags_NoMove |
                                 ImGuiWindowFlags_NoSavedSettings | ImGuiWindowFlags_NoResize;
  if (ImGui::Begin("##auth", nullptr, flags)) {
    widgets::Eyebrow("LOCAL WORKSPACE");
    widgets::AuthHeading("Connect to IWS");
    widgets::MutedText("Sign in to your local Information Welfare System workspace.");
    ImGui::Spacing();
    ImGui::TextUnformatted("Launch link or token");
    ImGui::SetNextItemWidth(-1.0f);
    ImGui::InputTextWithHint("##auth-token", "http://127.0.0.1:8787/#token=...",
                             &state_.auth_input, ImGuiInputTextFlags_Password);
    ImGui::Spacing();
    if (state_.error.empty() == false) {
      widgets::Banner(state_.error.c_str());
      ImGui::Spacing();
    }
    if (state_.auth_connecting) ImGui::BeginDisabled();
    const char* label = state_.auth_connecting ? "Connecting" : "Connect locally";
    if (widgets::Button(label, widgets::ButtonKind::Primary, ImVec2(-1.0f, 0))) {
      connect_with_token(state_.auth_input);
    }
    if (state_.auth_connecting) ImGui::EndDisabled();
    ImGui::Spacing();
    widgets::StatusLine(state_.service_ready,
                        state_.service_ready ? "Local service ready" : "Local service checking");
  }
  ImGui::End();
  ImGui::PopStyleColor();
  ImGui::PopStyleVar(2);
}

// ---------------------------------------------------------------------------
// Main three-column layout (INV 1 "Main layout")
// ---------------------------------------------------------------------------
void Shell::draw_shell() {
  const ImGuiViewport* vp = ImGui::GetMainViewport();
  ImGui::SetNextWindowPos(vp->WorkPos);
  ImGui::SetNextWindowSize(vp->WorkSize);
  ImGui::PushStyleVar(ImGuiStyleVar_WindowPadding, ImVec2(0, 0));
  const ImGuiWindowFlags flags = ImGuiWindowFlags_NoDecoration | ImGuiWindowFlags_NoMove |
                                 ImGuiWindowFlags_NoSavedSettings | ImGuiWindowFlags_NoBringToFrontOnFocus |
                                 ImGuiWindowFlags_NoScrollbar | ImGuiWindowFlags_NoScrollWithMouse;
  ImGui::Begin("##iws-shell", nullptr, flags);

  const float total_width = vp->WorkSize.x / theme::scale();
  const bool show_details = total_width >= theme::kLeftBreakpoint;
  const bool has_attachment = !state_.attachments.empty();
  const bool details_visible = show_details && !(state_.view == "chat" && has_attachment);

  const float sidebar_w = dp(theme::kSidebarWidth);
  const float details_w = details_visible ? dp(theme::kDetailsWidth) : 0.0f;

  draw_sidebar();
  ImGui::SameLine(0, 0);
  const float center_w = ImGui::GetContentRegionAvail().x - details_w;
  ImGui::BeginChild("##center", ImVec2(center_w, 0), ImGuiChildFlags_None,
                    ImGuiWindowFlags_NoSavedSettings);
  draw_topbar();
  if (!state_.error.empty() && state_.view != "chat") {
    ImGui::SetCursorPosX(ImGui::GetCursorPosX() + dp(20));
    ImGui::PushItemWidth(-dp(20));
    widgets::Banner(state_.error.c_str());
    ImGui::PopItemWidth();
  }
  ImGui::BeginChild("##view-body", ImVec2(0, 0), ImGuiChildFlags_None,
                    ImGuiWindowFlags_NoSavedSettings);
  if (state_.view == "chat") draw_chat();
  else if (state_.view == "sessions") draw_sessions();
  else if (state_.view == "projects") draw_projects();
  else if (state_.view == "automations") draw_automations();
  else if (state_.view == "arsenal" || state_.view == "spear") draw_capability();
  else if (state_.view == "iws_si") draw_si();
  ImGui::EndChild();
  ImGui::EndChild();

  if (details_visible) {
    ImGui::SameLine(0, 0);
    ImGui::PushStyleColor(ImGuiCol_ChildBg, ImGui::ColorConvertU32ToFloat4(colors::details));
    ImGui::BeginChild("##details", ImVec2(details_w, 0), ImGuiChildFlags_None,
                      ImGuiWindowFlags_NoSavedSettings);
    draw_details();
    ImGui::EndChild();
    ImGui::PopStyleColor();
  }
  ImGui::End();
  ImGui::PopStyleVar();

  (void)sidebar_w;
}

// ---------------------------------------------------------------------------
// Left sidebar (INV 1 "Left sidebar")
// ---------------------------------------------------------------------------
void Shell::draw_sidebar() {
  ImGui::PushStyleColor(ImGuiCol_ChildBg, ImGui::ColorConvertU32ToFloat4(colors::sidebar));
  ImGui::PushStyleVar(ImGuiStyleVar_WindowPadding, ImVec2(dp(14), dp(14)));
  ImGui::BeginChild("##sidebar", ImVec2(dp(theme::kSidebarWidth), 0), ImGuiChildFlags_None,
                    ImGuiWindowFlags_NoSavedSettings | ImGuiWindowFlags_NoScrollbar |
                        ImGuiWindowFlags_NoScrollWithMouse);
  ImDrawList* dl = ImGui::GetWindowDrawList();
  const bool disabled = state_.busy || !state_.runtime.has_value();

  // Brand row
  {
    const ImVec2 p = ImGui::GetCursorScreenPos();
    dl->AddRectFilled(p, p + ImVec2(dp(34), dp(34)), colors::green, dp(10));
    dl->AddText(p + ImVec2(dp(10), dp(9)), IM_COL32_WHITE, "IW");
    ImGui::SetCursorScreenPos(p + ImVec2(dp(46), dp(2)));
    ImGui::PushFont(fonts_.semibold, theme::kBodySize);
    ImGui::TextUnformatted("Information");
    ImGui::PopFont();
    ImGui::SetCursorScreenPos(p + ImVec2(dp(46), dp(19)));
    widgets::MutedText("Welfare System");
    ImGui::SetCursorScreenPos(p + ImVec2(0, dp(44)));
  }
  ImGui::Spacing();

  // "+ New conversation"
  if (disabled) ImGui::BeginDisabled();
  if (widgets::Button("+ New conversation", widgets::ButtonKind::Quiet, ImVec2(-1.0f, 0))) {
    create_session();
  }
  if (disabled) ImGui::EndDisabled();
  ImGui::Spacing();

  // Workspace nav
  struct NavDef {
    const char* key;
    const char* label;
    Icon icon;
  };
  const NavDef navs[] = {
      {"automations", "Automations", Icon::Workflow},
      {"arsenal", "Arsenal", Icon::Archive},
      {"spear", "Spear", Icon::Chart},
      {"iws_si", "IWS_SI", Icon::Book},
      {"projects", "Projects", Icon::Folder},
      {"sessions", "Sessions", Icon::Message},
  };
  for (const auto& nav : navs) {
    if (nav_item(nav.label, nav.icon, state_.view == nav.key, disabled)) {
      navigate(nav.key);
    }
  }
  ImGui::Spacing();
  ImGui::Separator();
  ImGui::Spacing();

  // RECENT + refresh icon
  widgets::Eyebrow("RECENT");
  ImGui::SameLine();
  if (theme::icon_button("##refresh-recent", Icon::Refresh, "Refresh workspace")) {
    refresh_workspace();
  }

  const int recent_count = std::min<int>(8, static_cast<int>(state_.sessions.size()));
  if (recent_count == 0) {
    widgets::MutedText("Your conversations will appear here.");
  }
  for (int i = 0; i < recent_count; ++i) {
    const auto& session = state_.sessions[static_cast<std::size_t>(i)];
    const std::string name = session.title.empty() ? "New conversation" : session.title;
    const bool active = session.session_id == state_.active_session;
    ImGui::PushID(session.session_id.c_str());
    const ImVec2 p = ImGui::GetCursorScreenPos();
    const float width = ImGui::GetContentRegionAvail().x;
    const bool clicked = ImGui::InvisibleButton("##session", ImVec2(width - dp(30), dp(28)));
    const bool hovered = ImGui::IsItemHovered();
    if (active) dl->AddRectFilled(p, p + ImVec2(width - dp(30), dp(28)), colors::nav_active, dp(6));
    else if (hovered) dl->AddRectFilled(p, p + ImVec2(width - dp(30), dp(28)), colors::nav_hover, dp(6));
    const std::string shown = core::ellipsize(name, 28);
    dl->AddText(p + ImVec2(dp(8), dp(6)), active ? colors::green : colors::ink, shown.c_str());
    IWS_PROBE(("session:" + name).c_str(), ImVec4(p.x, p.y, width - dp(30), dp(28)), "row");
    if (clicked) select_session(session.session_id);
    ImGui::SameLine();
    if (theme::icon_button("##actions", Icon::More, "Actions")) {
      history_menu_id_ = "session:" + session.session_id;
      history_menu_pos_ = ImGui::GetIO().MousePos;
    }
    ImGui::PopID();
  }

  // Bottom profile chip
  const float bottom = dp(64);
  const float remaining = ImGui::GetContentRegionAvail().y - dp(24);
  if (remaining > bottom) ImGui::SetCursorPosY(ImGui::GetCursorPosY() + remaining - bottom);
  ImGui::Separator();
  {
    const ImVec2 p = ImGui::GetCursorScreenPos();
    dl->AddCircleFilled(p + ImVec2(dp(15), dp(15)), dp(15), colors::avatar_user);
    dl->AddText(p + ImVec2(dp(11), dp(7)), IM_COL32_WHITE, "L");
    ImGui::SetCursorScreenPos(p + ImVec2(dp(38), dp(1)));
    ImGui::TextUnformatted("Local profile");
    ImGui::SetCursorScreenPos(p + ImVec2(dp(38), dp(17)));
    widgets::MutedText("Private workspace");
    ImGui::SetCursorScreenPos(p + ImVec2(ImGui::GetContentRegionAvail().x - dp(30), dp(4)));
    if (theme::icon_button("##settings", Icon::Gear, "Local profile settings")) {
      state_.settings_open = true;
      settings_tab_focus_ = true;
      load_backends();
      load_guardrails();
    }
  }
  ImGui::EndChild();
  ImGui::PopStyleVar();
  ImGui::PopStyleColor();
}

// ---------------------------------------------------------------------------
// Topbar (INV 1)
// ---------------------------------------------------------------------------
void Shell::draw_topbar() {
  const float h = dp(theme::kTopbarHeight);
  ImGui::PushStyleVar(ImGuiStyleVar_WindowPadding, ImVec2(dp(20), dp(10)));
  ImGui::BeginChild("##topbar", ImVec2(0, h), ImGuiChildFlags_None, ImGuiWindowFlags_NoSavedSettings);
  ImDrawList* dl = ImGui::GetWindowDrawList();

  // Breadcrumbs
  std::string label = "Assistant";
  if (state_.view == "automations") label = "Automations";
  else if (state_.view == "arsenal") label = "Arsenal";
  else if (state_.view == "spear") label = "Spear";
  else if (state_.view == "iws_si") label = "IWS_SI";
  else if (state_.view == "projects") label = "Projects";
  else if (state_.view == "sessions") label = "Sessions";
  std::string crumbs = "Workspace / " + label;
  if (state_.view == "arsenal" && !state_.arsenal_subview.empty()) crumbs += " / " + state_.arsenal_subview;

  ImGui::AlignTextToFramePadding();
  ImGui::PushStyleColor(ImGuiCol_Text, ImGui::ColorConvertU32ToFloat4(colors::muted));
  ImGui::TextUnformatted(crumbs.c_str());
  ImGui::PopStyleColor();

  // Agent select
  const float right_section = dp(420);
  if (ImGui::GetContentRegionAvail().x > right_section) {
    ImGui::SameLine(ImGui::GetWindowWidth() - right_section);
  } else {
    ImGui::SameLine();
  }
  ImGui::AlignTextToFramePadding();
  widgets::MutedText("Agent");
  ImGui::SameLine();
  std::string channel_label = state_.agent_channel.empty() ? "Select" : core::capitalize_first(state_.agent_channel);
  ImGui::SetNextItemWidth(dp(140));
  if (ImGui::BeginCombo("##agent", channel_label.c_str())) {
    if (state_.runtime) {
      for (const auto& channel : state_.runtime->channels) {
        const std::string item = core::capitalize_first(channel);
        if (ImGui::Selectable(item.c_str(), state_.agent_channel == channel)) {
          state_.agent_channel = channel;
        }
      }
    }
    ImGui::EndCombo();
  }

  ImGui::SameLine();
  widgets::StatusLine(state_.service_ready,
                      state_.service_ready ? "Connected locally" : "Service unavailable");

  ImGui::SameLine();
  const ImVec2 p = ImGui::GetCursorScreenPos();
  dl->AddCircleFilled(p + ImVec2(dp(13), dp(13)), dp(13), colors::avatar_user);
  dl->AddText(p + ImVec2(dp(9), dp(5)), IM_COL32_WHITE, "L");
  ImGui::Dummy(ImVec2(dp(26), dp(26)));

  ImGui::EndChild();
  ImGui::PopStyleVar();
}

// ---------------------------------------------------------------------------
// Right details panel (INV 1)
// ---------------------------------------------------------------------------
void Shell::draw_details() {
  ImGui::Indent(dp(18));
  ImGui::Dummy(ImVec2(0, dp(14)));
  widgets::Heading(3, "Runtime");
  ImGui::Spacing();
  if (widgets::BeginCard("##runtime-card", ImVec2(0, 0))) {
    const bool ready = state_.runtime.has_value();
    theme::draw_icon(ImGui::GetWindowDrawList(), Icon::Activity,
                     ImGui::GetCursorScreenPos() + ImVec2(dp(8), dp(8)), dp(16), colors::green);
    ImGui::Dummy(ImVec2(dp(20), dp(16)));
    ImGui::SameLine();
    widgets::Badge(ready ? "READY" : "UNAVAILABLE", ready ? colors::pill_ok_bg : colors::pill_err_bg,
                   ready ? colors::pill_ok_text : colors::pill_err_text);
    ImGui::Spacing();
    widgets::Heading(3, "Local node");
    widgets::KeyValueTable({
        {"Agent", state_.agent_channel.empty() ? "Unavailable" : state_.agent_channel},
        {"Provider", selected_provider()},
        {"Model", selected_model()},
        {"History", "SQLite"},
    });
  }
  widgets::EndCard();

  ImGui::Spacing();
  ImGui::TextUnformatted("Execution path");
  ImGui::SameLine();
  widgets::MonoMuted("IPP");
  ImGui::Spacing();
  const std::pair<const char*, const char*> items[] = {
      {"Input guard", "Schema and origin checked"},
      {"Policy", "Local request authorized"},
      {"Audit", "Persisted before dispatch"},
  };
  for (const auto& [title, detail] : items) {
    theme::draw_icon(ImGui::GetWindowDrawList(), Icon::Shield,
                     ImGui::GetCursorScreenPos() + ImVec2(dp(8), dp(8)), dp(16), colors::green);
    ImGui::Dummy(ImVec2(dp(22), dp(16)));
    ImGui::SameLine();
    ImGui::BeginGroup();
    ImGui::TextUnformatted(title);
    widgets::MutedText(detail);
    ImGui::EndGroup();
    ImGui::Spacing();
  }
  ImGui::Separator();
  if (state_.active_session.empty()) {
    widgets::MonoMuted("No session selected");
  } else {
    widgets::MonoMuted(("Session " + state_.active_session.substr(0, 8)).c_str());
  }
  ImGui::Unindent(dp(18));
}

void Shell::set_error(const std::string& message) {
  state_.error = message;
  if (!message.empty()) IWS_LOG_WARN("shell error: %s", message.c_str());
}

std::string Shell::truncate(const std::string& text, std::size_t max_chars) const {
  return core::ellipsize(text, max_chars);
}

} // namespace iws::ui::shell
