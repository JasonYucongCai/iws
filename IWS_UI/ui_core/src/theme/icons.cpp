#include "iws_ui/theme/icons.h"

#include <cmath>
#include <utility>

#include "iws_ui/theme/theme.h"
#include "iws_ui/theme/tokens.h"
#include "iws_ui/widgets/probe.h"

namespace iws::theme {
namespace {

void poly(ImDrawList* dl, ImVec2 c, float r, std::initializer_list<ImVec2> points, ImU32 col,
          bool closed, float stroke) {
  for (auto it = points.begin(); it != points.end(); ++it) {
    auto next = it;
    ++next;
    if (next == points.end()) {
      if (!closed) break;
      next = points.begin();
    }
    dl->AddLine(c + *it * r, c + *next * r, col, stroke);
  }
}

} // namespace

void draw_icon(ImDrawList* dl, Icon icon, ImVec2 center, float size, ImU32 color, float stroke) {
  if (!dl) return;
  const float r = size * 0.5f;
  const float s = stroke * theme::scale();
  switch (icon) {
    case Icon::Plus:
      dl->AddLine(center + ImVec2(-r * 0.7f, 0), center + ImVec2(r * 0.7f, 0), color, s);
      dl->AddLine(center + ImVec2(0, -r * 0.7f), center + ImVec2(0, r * 0.7f), color, s);
      break;
    case Icon::Close:
      dl->AddLine(center + ImVec2(-r * 0.6f, -r * 0.6f), center + ImVec2(r * 0.6f, r * 0.6f), color, s);
      dl->AddLine(center + ImVec2(-r * 0.6f, r * 0.6f), center + ImVec2(r * 0.6f, -r * 0.6f), color, s);
      break;
    case Icon::Check:
      dl->AddLine(center + ImVec2(-r * 0.6f, 0.0f), center + ImVec2(-r * 0.1f, r * 0.5f), color, s);
      dl->AddLine(center + ImVec2(-r * 0.1f, r * 0.5f), center + ImVec2(r * 0.65f, -r * 0.5f), color, s);
      break;
    case Icon::ArrowUp:
      dl->AddLine(center + ImVec2(0, r * 0.7f), center + ImVec2(0, -r * 0.7f), color, s);
      dl->AddLine(center + ImVec2(-r * 0.5f, -r * 0.2f), center + ImVec2(0, -r * 0.7f), color, s);
      dl->AddLine(center + ImVec2(r * 0.5f, -r * 0.2f), center + ImVec2(0, -r * 0.7f), color, s);
      break;
    case Icon::ChevronDown:
      dl->AddLine(center + ImVec2(-r * 0.55f, -r * 0.25f), center + ImVec2(0, r * 0.3f), color, s);
      dl->AddLine(center + ImVec2(0, r * 0.3f), center + ImVec2(r * 0.55f, -r * 0.25f), color, s);
      break;
    case Icon::ChevronLeft:
      dl->AddLine(center + ImVec2(r * 0.25f, -r * 0.55f), center + ImVec2(-r * 0.3f, 0), color, s);
      dl->AddLine(center + ImVec2(-r * 0.3f, 0), center + ImVec2(r * 0.25f, r * 0.55f), color, s);
      break;
    case Icon::ChevronRight:
      dl->AddLine(center + ImVec2(-r * 0.25f, -r * 0.55f), center + ImVec2(r * 0.3f, 0), color, s);
      dl->AddLine(center + ImVec2(r * 0.3f, 0), center + ImVec2(-r * 0.25f, r * 0.55f), color, s);
      break;
    case Icon::More:
      for (float dx : {-r * 0.55f, 0.0f, r * 0.55f}) {
        dl->AddCircleFilled(center + ImVec2(dx, 0), s * 1.15f, color);
      }
      break;
    case Icon::Stop:
      dl->AddRectFilled(center + ImVec2(-r * 0.55f, -r * 0.55f), center + ImVec2(r * 0.55f, r * 0.55f),
                        color, s);
      break;
    case Icon::Play:
      dl->AddTriangleFilled(center + ImVec2(-r * 0.4f, -r * 0.6f), center + ImVec2(-r * 0.4f, r * 0.6f),
                            center + ImVec2(r * 0.65f, 0), color);
      break;
    case Icon::Refresh:
      dl->PathArcTo(center, r * 0.7f, 0.6f, 5.5f, 16);
      dl->PathStroke(color, s);
      dl->AddLine(center + ImVec2(r * 0.35f, -r * 0.75f), center + ImVec2(r * 0.85f, -r * 0.35f), color, s);
      dl->AddLine(center + ImVec2(r * 0.85f, -r * 0.35f), center + ImVec2(r * 0.45f, r * 0.05f), color, s);
      break;
    case Icon::Search:
      dl->AddCircle(center + ImVec2(-r * 0.12f, -r * 0.12f), r * 0.5f, color, 0, s);
      dl->AddLine(center + ImVec2(r * 0.25f, r * 0.25f), center + ImVec2(r * 0.7f, r * 0.7f), color, s);
      break;
    case Icon::Gear:
      dl->AddCircle(center, r * 0.35f, color, 0, s);
      for (int i = 0; i < 8; ++i) {
        const float a = static_cast<float>(i) * 3.14159265f / 4.0f;
        const ImVec2 dir(std::cos(a), std::sin(a));
        dl->AddLine(center + dir * (r * 0.45f), center + dir * (r * 0.75f), color, s);
      }
      break;
    case Icon::Folder:
      poly(dl, center, r,
           {ImVec2(-0.75f, -0.5f), ImVec2(-0.2f, -0.5f), ImVec2(0.0f, -0.25f), ImVec2(0.75f, -0.25f),
            ImVec2(0.75f, 0.6f), ImVec2(-0.75f, 0.6f)},
           color, true, s);
      break;
    case Icon::Message:
      poly(dl, center, r,
           {ImVec2(-0.7f, -0.55f), ImVec2(0.7f, -0.55f), ImVec2(0.7f, 0.35f), ImVec2(-0.1f, 0.35f),
            ImVec2(-0.45f, 0.75f), ImVec2(-0.45f, 0.35f), ImVec2(-0.7f, 0.35f)},
           color, true, s);
      break;
    case Icon::Workflow:
      for (const ImVec2& p : {ImVec2(-0.6f, -0.5f), ImVec2(0.6f, -0.5f), ImVec2(0.0f, 0.55f)}) {
        dl->AddRect(center + p * r - ImVec2(r * 0.25f, r * 0.25f),
                    center + p * r + ImVec2(r * 0.25f, r * 0.25f), color, s * 0.5f, s);
      }
      dl->AddLine(center + ImVec2(-0.35f, -0.25f), center + ImVec2(0, 0.3f), color, s);
      dl->AddLine(center + ImVec2(0.35f, -0.25f), center + ImVec2(0, 0.3f), color, s);
      break;
    case Icon::Archive:
      dl->AddRect(center + ImVec2(-r * 0.75f, -r * 0.65f), center + ImVec2(r * 0.75f, -r * 0.25f), color,
                  s * 0.5f, s);
      dl->AddRect(center + ImVec2(-r * 0.65f, -r * 0.25f), center + ImVec2(r * 0.65f, r * 0.65f), color,
                  s * 0.5f, s);
      dl->AddLine(center + ImVec2(-r * 0.25f, r * 0.15f), center + ImVec2(r * 0.25f, r * 0.15f), color, s);
      break;
    case Icon::Chart:
      dl->AddLine(center + ImVec2(-r * 0.7f, r * 0.6f), center + ImVec2(r * 0.7f, r * 0.6f), color, s);
      dl->AddLine(center + ImVec2(-r * 0.5f, r * 0.6f), center + ImVec2(-r * 0.5f, -r * 0.2f), color, s);
      dl->AddLine(center + ImVec2(0.0f, r * 0.6f), center + ImVec2(0.0f, -r * 0.6f), color, s);
      dl->AddLine(center + ImVec2(r * 0.5f, r * 0.6f), center + ImVec2(r * 0.5f, -r * 0.05f), color, s);
      break;
    case Icon::Book:
      poly(dl, center, r,
           {ImVec2(-0.7f, -0.55f), ImVec2(-0.05f, -0.35f), ImVec2(-0.05f, 0.65f), ImVec2(-0.7f, 0.45f)},
           color, true, s);
      poly(dl, center, r,
           {ImVec2(0.7f, -0.55f), ImVec2(0.05f, -0.35f), ImVec2(0.05f, 0.65f), ImVec2(0.7f, 0.45f)},
           color, true, s);
      break;
    case Icon::Sparkles:
      for (const auto& [p, k] : {std::pair<ImVec2, float>{ImVec2(0.0f, -0.15f), 0.65f},
                                 std::pair<ImVec2, float>{ImVec2(0.5f, 0.45f), 0.38f},
                                 std::pair<ImVec2, float>{ImVec2(-0.5f, 0.4f), 0.32f}}) {
      const ImVec2 c = center + p * r;
      const float kk = k * r;
      dl->AddLine(c + ImVec2(0, -kk), c + ImVec2(0, kk), color, s);
      dl->AddLine(c + ImVec2(-kk, 0), c + ImVec2(kk, 0), color, s);
    }
      break;
    case Icon::Activity:
      poly(dl, center, r,
           {ImVec2(-0.75f, 0.05f), ImVec2(-0.35f, 0.05f), ImVec2(-0.12f, -0.55f), ImVec2(0.12f, 0.55f),
            ImVec2(0.35f, 0.05f), ImVec2(0.75f, 0.05f)},
           color, false, s);
      break;
    case Icon::Shield:
      poly(dl, center, r,
           {ImVec2(0.0f, -0.7f), ImVec2(0.6f, -0.45f), ImVec2(0.6f, 0.1f), ImVec2(0.0f, 0.7f),
            ImVec2(-0.6f, 0.1f), ImVec2(-0.6f, -0.45f)},
           color, true, s);
      break;
    case Icon::Key:
      dl->AddCircle(center + ImVec2(-r * 0.35f, 0.0f), r * 0.3f, color, 0, s);
      dl->AddLine(center + ImVec2(-r * 0.05f, 0.0f), center + ImVec2(r * 0.7f, 0.0f), color, s);
      dl->AddLine(center + ImVec2(r * 0.45f, 0.0f), center + ImVec2(r * 0.45f, r * 0.28f), color, s);
      break;
    case Icon::Wrench:
      dl->AddLine(center + ImVec2(-r * 0.6f, r * 0.6f), center + ImVec2(r * 0.15f, -r * 0.15f), color, s);
      dl->AddCircle(center + ImVec2(r * 0.4f, -r * 0.4f), r * 0.28f, color, 0, s);
      break;
    case Icon::Edit:
      dl->AddLine(center + ImVec2(-r * 0.6f, r * 0.6f), center + ImVec2(r * 0.5f, -r * 0.5f), color, s);
      dl->AddLine(center + ImVec2(r * 0.15f, -r * 0.65f), center + ImVec2(r * 0.65f, -r * 0.15f), color, s);
      break;
    case Icon::Trash:
      dl->AddRect(center + ImVec2(-r * 0.5f, -r * 0.25f), center + ImVec2(r * 0.5f, r * 0.65f), color, s * 0.5f,
                  s);
      dl->AddLine(center + ImVec2(-r * 0.7f, -r * 0.45f), center + ImVec2(r * 0.7f, -r * 0.45f), color, s);
      dl->AddLine(center + ImVec2(-r * 0.2f, -r * 0.45f), center + ImVec2(-r * 0.2f, -r * 0.7f), color, s);
      dl->AddLine(center + ImVec2(-r * 0.2f, -r * 0.7f), center + ImVec2(r * 0.2f, -r * 0.7f), color, s);
      dl->AddLine(center + ImVec2(r * 0.2f, -r * 0.7f), center + ImVec2(r * 0.2f, -r * 0.45f), color, s);
      break;
    case Icon::ExternalLink:
      poly(dl, center, r,
           {ImVec2(-0.6f, -0.6f), ImVec2(0.05f, -0.6f), ImVec2(0.05f, -0.35f), ImVec2(-0.35f, -0.35f),
            ImVec2(-0.35f, 0.35f), ImVec2(0.35f, 0.35f), ImVec2(0.35f, -0.05f), ImVec2(0.6f, -0.05f),
            ImVec2(0.6f, 0.6f), ImVec2(-0.6f, 0.6f)},
           color, true, s);
      dl->AddLine(center + ImVec2(0.15f, -0.15f), center + ImVec2(0.6f, -0.6f), color, s);
      break;
    case Icon::Image:
      dl->AddRect(center + ImVec2(-r * 0.7f, -r * 0.55f), center + ImVec2(r * 0.7f, r * 0.55f), color, s * 0.5f,
                  s);
      dl->AddCircleFilled(center + ImVec2(-r * 0.25f, -r * 0.2f), r * 0.12f, color);
      break;
    case Icon::Cube:
      poly(dl, center, r,
           {ImVec2(0.0f, -0.7f), ImVec2(0.65f, -0.35f), ImVec2(0.65f, 0.35f), ImVec2(0.0f, 0.7f),
            ImVec2(-0.65f, 0.35f), ImVec2(-0.65f, -0.35f)},
           color, true, s);
      dl->AddLine(center + ImVec2(-0.65f, -0.35f), center + ImVec2(0.0f, 0.0f), color, s);
      dl->AddLine(center + ImVec2(0.65f, -0.35f), center + ImVec2(0.0f, 0.0f), color, s);
      dl->AddLine(center + ImVec2(0.0f, 0.0f), center + ImVec2(0.0f, 0.7f), color, s);
      break;
  }
}

bool icon_button(const char* id, Icon icon, const char* tooltip) {
  const ImVec2 size(theme::dp(32), theme::dp(32));
  const ImVec2 pos = ImGui::GetCursorScreenPos();
  const bool clicked = ImGui::InvisibleButton(id, size);
  const bool hovered = ImGui::IsItemHovered();
  ImDrawList* dl = ImGui::GetWindowDrawList();
  if (hovered) {
    dl->AddRectFilled(pos, pos + size, colors::nav_hover, theme::dp(6));
  }
  draw_icon(dl, icon, pos + size * 0.5f, theme::dp(16), hovered ? colors::green : colors::ink);
  if (tooltip && *tooltip) {
    // The tooltip doubles as the accessible name, so headless tests can click the button (TECH 10.3).
    IWS_PROBE(tooltip, ImVec4(pos.x, pos.y, size.x, size.y), "icon-button");
    if (hovered) ImGui::SetTooltip("%s", tooltip);
  }
  return clicked;
}

} // namespace iws::theme
