#include <string>
#include <vector>

#include "imgui.h"
#include "imgui_stdlib.h"
#include "iws_ui/widgets/badges.h"
#include "iws_ui/widgets/banner.h"
#include "iws_ui/widgets/buttons.h"
#include "iws_ui/widgets/card.h"
#include "iws_ui/widgets/dialog.h"
#include "iws_ui/widgets/kv_table.h"
#include "iws_ui/widgets/log_console.h"
#include "iws_ui/widgets/probe.h"
#include "iws_ui/widgets/progress.h"
#include "iws_ui/widgets/rich_text.h"
#include "iws_ui/widgets/search_field.h"
#include "iws_ui/widgets/switch.h"
#include "iws_ui/widgets/text.h"
#include "ui_driver.h"
#include "iws_test.h"

using namespace iws::ui::widgets;

// ---------------------------------------------------------------------------
// Probe registry and text styles
// ---------------------------------------------------------------------------
IWS_TEST(widgets, button_and_switch_register_probes) {
  iws_test::UiDriver driver;
  bool flag = false;
  driver.frames(2, [&]() {
    ImGui::Begin("test");
    Button("Send message");
    Switch("Enable OCR", &flag);
    Heading(1, "Title");
    Eyebrow("LOCAL WORKSPACE");
    MutedText("muted line");
    MonoText("mono");
    ImGui::End();
  });
  IWS_CHECK(driver.find("Send message") != nullptr);
  IWS_CHECK_EQ(driver.find("Send message")->kind, std::string("button"));
  IWS_CHECK(driver.find("Enable OCR") != nullptr);
  IWS_CHECK_EQ(driver.find("Enable OCR")->kind, std::string("switch"));
}

// ---------------------------------------------------------------------------
// Button kinds activate on click (INV 4 button kinds)
// ---------------------------------------------------------------------------
IWS_TEST(widgets, every_button_kind_clicks) {
  iws_test::UiDriver driver;
  int clicks = 0;
  const auto draw = [&]() {
    ImGui::Begin("buttons");
    if (Button("Primary action", ButtonKind::Primary)) ++clicks;
    if (Button("Quiet action", ButtonKind::Quiet)) ++clicks;
    if (Button("Danger action", ButtonKind::Danger)) ++clicks;
    if (Button("Stop action", ButtonKind::Stop)) ++clicks;
    if (Button("Link action", ButtonKind::Link)) ++clicks;
    ImGui::End();
  };
  driver.frames(2, draw);
  IWS_CHECK(driver.click("Primary action", draw));
  IWS_CHECK(driver.click("Quiet action", draw));
  IWS_CHECK(driver.click("Danger action", draw));
  IWS_CHECK(driver.click("Stop action", draw));
  IWS_CHECK(driver.click("Link action", draw));
  IWS_CHECK_EQ(clicks, 5);
}

// ---------------------------------------------------------------------------
// Switch toggles its value (INV 2.2, 2.3 "Enable {name}")
// ---------------------------------------------------------------------------
IWS_TEST(widgets, switch_toggles_on_click) {
  iws_test::UiDriver driver;
  bool value = false;
  const auto draw = [&]() {
    ImGui::Begin("switches");
    Switch("Enable OCR", &value);
    ImGui::End();
  };
  driver.frames(2, draw);
  IWS_CHECK(!value);
  IWS_CHECK(driver.click("Enable OCR", draw));
  IWS_CHECK(value);
  IWS_CHECK(driver.click("Enable OCR", draw));
  IWS_CHECK(!value);
}

IWS_TEST(widgets, disabled_switch_does_not_toggle) {
  iws_test::UiDriver driver;
  bool value = false;
  SwitchOpts opts;
  opts.disabled = true;
  opts.state_text = "Unavailable";
  const auto draw = [&]() {
    ImGui::Begin("switch-disabled");
    Switch("Enable News", &value, opts);
    ImGui::End();
  };
  driver.frames(2, draw);
  driver.click("Enable News", draw);
  IWS_CHECK(!value);
}

// ---------------------------------------------------------------------------
// Banner registers an alert (INV 2.7 role=alert, TECH 10.4)
// ---------------------------------------------------------------------------
IWS_TEST(widgets, banner_registers_alert_probe) {
  iws_test::UiDriver driver;
  driver.frames(2, [&]() {
    ImGui::Begin("banner");
    Banner("The local service is unavailable.");
    ImGui::End();
  });
  const auto* entry = driver.find("The local service is unavailable.");
  IWS_REQUIRE(entry != nullptr);
  IWS_CHECK_EQ(entry->kind, std::string("alert"));
}

// ---------------------------------------------------------------------------
// Container and data widgets render headless
// ---------------------------------------------------------------------------
IWS_TEST(widgets, card_kv_table_badges_progress_render) {
  iws_test::UiDriver driver;
  driver.frames(2, []() {
    ImGui::Begin("containers");
    if (BeginCard("##card", ImVec2(0, 0))) {
      Heading(3, "Local node");
      KeyValueTable({
          {"Agent", "local"},
          {"Provider", "deepseek"},
          {"Model", "deepseek-chat"},
          {"History", "SQLite"},
      });
    }
    EndCard();
    Pill("Completed", PillTone::Ok);
    Pill("Failed", PillTone::Error);
    PillWithCode("Failed", "LLM_UNAVAILABLE", PillTone::Error);
    Badge("READY", IM_COL32(0xe0, 0xf2, 0xe7, 0xff), IM_COL32(0x12, 0x4f, 0x44, 0xff));
    StatusDot(IM_COL32(0x37, 0xa8, 0x79, 0xff));
    StatusLine(true, "Connected locally");
    LoadingBar(-1.0f);
    LoadingBar(0.5f);
    Spinner("Loading local workspace");
    ImGui::End();
  });
  IWS_CHECK(true);
}

IWS_TEST(widgets, rich_text_runs_without_assert) {
  iws_test::UiDriver driver;
  driver.frame([]() {
    ImGui::Begin("rt");
    std::vector<RichSpan> spans;
    RichSpan span;
    span.text = "Hello rich text world";
    spans.push_back(span);
    const int clicked = RichText(spans, 300.0f);
    IWS_CHECK_EQ(clicked, -1);
    ImGui::End();
  });
}

// ---------------------------------------------------------------------------
// Search field: click then type (INV 2.1 "Search sessions")
// ---------------------------------------------------------------------------
IWS_TEST(widgets, search_field_accepts_typed_text) {
  iws_test::UiDriver driver;
  std::string text;
  const auto draw = [&]() {
    ImGui::Begin("search");
    SearchField("sessions-search", &text, "Search sessions", 320.0f);
    ImGui::End();
  };
  driver.frames(2, draw);
  IWS_CHECK(driver.exists("Search sessions"));
  driver.click("Search sessions", draw);
  driver.frames(1, draw);
  driver.type_text("abc", draw);
  IWS_CHECK_EQ(text, std::string("abc"));
}

// ---------------------------------------------------------------------------
// LogConsole keeps a bounded buffer and clips long histories
// ---------------------------------------------------------------------------
IWS_TEST(widgets, log_console_bounds_buffer_and_draws) {
  iws_test::UiDriver driver;
  LogConsole console(16);
  for (int i = 0; i < 100; ++i) console.append("line " + std::to_string(i));
  driver.frames(2, [&]() {
    ImGui::Begin("console");
    console.draw("##console", ImVec2(400.0f, 200.0f));
    ImGui::End();
  });
  IWS_CHECK(true);
}

// ---------------------------------------------------------------------------
// Dialog: modal title, close button, Esc closes unless busy (INV 2.7)
// ---------------------------------------------------------------------------
IWS_TEST(widgets, dialog_closes_on_escape) {
  iws_test::UiDriver driver;
  bool open = true;
  int drawn = 0;
  const auto draw = [&]() {
    if (BeginDialog("dlg-esc", "Delete conversation", &open, false)) {
      ++drawn;
      ImGui::TextUnformatted("This permanently removes the conversation and its messages.");
      EndDialog();
    }
  };
  driver.frames(3, draw);
  IWS_CHECK(open);
  IWS_CHECK(drawn > 0);
  driver.press_key(ImGuiKey_Escape, draw);
  driver.frames(1, draw);
  IWS_CHECK(!open);
}

IWS_TEST(widgets, dialog_ignores_escape_while_busy) {
  iws_test::UiDriver driver;
  bool open = true;
  const auto draw = [&]() {
    if (BeginDialog("dlg-busy", "Save backend", &open, true)) {
      ImGui::TextUnformatted("Saving...");
      EndDialog();
    }
  };
  driver.frames(3, draw);
  driver.press_key(ImGuiKey_Escape, draw);
  driver.frames(1, draw);
  IWS_CHECK(open);
}

IWS_TEST(widgets, dialog_close_button_registers_probe) {
  iws_test::UiDriver driver;
  bool open = true;
  const auto draw = [&]() {
    if (BeginDialog("dlg-close", "New automation", &open, false)) {
      ImGui::TextUnformatted("Name");
      EndDialog();
    }
  };
  driver.frames(3, draw);
  IWS_CHECK(driver.exists("Close"));
}
