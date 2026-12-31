#pragma once
#include "imgui.h"

// Vector icons drawn with ImDrawList paths (TECH 9.3) — no icon font, no extra asset.
namespace iws::theme {

enum class Icon {
  Workflow,
  Archive,
  Chart,
  Book,
  Folder,
  Message,
  Plus,
  Refresh,
  Gear,
  More,
  Close,
  ArrowUp,
  Stop,
  Sparkles,
  Activity,
  Shield,
  Key,
  Wrench,
  Search,
  ChevronLeft,
  ChevronRight,
  ChevronDown,
  Check,
  Play,
  Edit,
  Trash,
  ExternalLink,
  Image,
  Cube,
};

void draw_icon(ImDrawList* draw_list, Icon icon, ImVec2 center, float size, ImU32 color,
               float stroke = 1.5f);

// 32x32 logical icon button with tooltip; returns true when clicked.
bool icon_button(const char* id, Icon icon, const char* tooltip = nullptr);

} // namespace iws::theme
