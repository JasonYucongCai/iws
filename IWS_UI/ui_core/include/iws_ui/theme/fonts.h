#pragma once
#include <filesystem>
#include <string>

#include "imgui.h"

namespace iws::theme {

// Font roles of TECH 9.2.
struct Fonts {
  ImFont* body = nullptr;
  ImFont* medium = nullptr;
  ImFont* semibold = nullptr;
  ImFont* bold = nullptr;
  ImFont* mono = nullptr;
  bool using_fallback = false;

  // assets_dir contains assets/fonts/ (IBM Plex if present, else the fallback TTFs).
  void load(const std::filesystem::path& assets_dir);
};

// Active font set used by widgets.
void set_fonts(Fonts* fonts);
Fonts& fonts();

// Logical sizes (INV 4).
constexpr float kBodySize = 13.0f;
constexpr float kMonoSize = 12.0f;
constexpr float kH1Size = 21.0f;
constexpr float kAuthH1Size = 25.0f;
constexpr float kDialogH2Size = 18.0f;
constexpr float kH3Size = 14.0f;
constexpr float kEyebrowSize = 9.0f;
constexpr float kMicroSize = 10.0f;

} // namespace iws::theme
