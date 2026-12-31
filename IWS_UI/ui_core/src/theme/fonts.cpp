#include "iws_ui/theme/fonts.h"

#include <cstdlib>

#include "iws_ui/core/log.h"
#include "iws_ui/core/strings.h"

namespace iws::theme {
namespace {

Fonts* g_fonts = nullptr;

ImFont* add_font(const std::filesystem::path& path, float size) {
  const std::string utf8 = core::path_to_utf8(path);
  if (!std::filesystem::exists(path)) return nullptr;
  return ImGui::GetIO().Fonts->AddFontFromFileTTF(utf8.c_str(), size);
}

} // namespace

void set_fonts(Fonts* fonts_ptr) { g_fonts = fonts_ptr; }

Fonts& fonts() {
  static Fonts fallback;
  return g_fonts ? *g_fonts : fallback;
}

void Fonts::load(const std::filesystem::path& assets_dir) {
  const auto fonts_dir = assets_dir / "fonts";
  const auto plex_regular = fonts_dir / "IBMPlexSans-Regular.ttf";
  const auto plex_medium = fonts_dir / "IBMPlexSans-Medium.ttf";
  const auto plex_semibold = fonts_dir / "IBMPlexSans-SemiBold.ttf";
  const auto plex_bold = fonts_dir / "IBMPlexSans-Bold.ttf";
  const auto plex_mono = fonts_dir / "IBMPlexMono-Regular.ttf";
  const auto plex_mono_medium = fonts_dir / "IBMPlexMono-Medium.ttf";
  const auto fallback_body = fonts_dir / "Roboto-Medium.ttf";
  const auto fallback_mono = fonts_dir / "Cousine-Regular.ttf";

  const bool has_plex = std::filesystem::exists(plex_regular);
  using_fallback = !has_plex;
  if (using_fallback) {
    IWS_LOG_WARN("IBM Plex fonts not found in assets/fonts; using fallback Roboto/Cousine");
  }

  auto pick = [&](const std::filesystem::path& plex, const std::filesystem::path& fallback) {
    return has_plex ? plex : fallback;
  };

  body = add_font(pick(plex_regular, fallback_body), kBodySize);
  medium = add_font(pick(plex_medium, fallback_body), kBodySize);
  semibold = add_font(pick(plex_semibold, fallback_body), kBodySize);
  bold = add_font(pick(plex_bold, fallback_body), kBodySize);
  mono = add_font(pick(plex_mono, fallback_mono), kMonoSize);
  if (!mono) mono = add_font(fallback_mono, kMonoSize);

  // CJK fallback merged into body (TECH 9.2). Opt-in through IWS_UI_CJK_FONT: merging a full
  // system CJK collection makes the first frame slow on ImGui >= 1.92 dynamic fonts, so it is
  // only loaded when a font path is configured.
  if (body) {
    if (const char* cjk = std::getenv("IWS_UI_CJK_FONT"); cjk && *cjk) {
      const std::filesystem::path cjk_path = core::path_from_utf8(cjk);
      if (std::filesystem::exists(cjk_path)) {
        ImFontConfig merge;
        merge.MergeMode = true;
        merge.SizePixels = kBodySize;
        const std::string utf8 = core::path_to_utf8(cjk_path);
        ImGui::GetIO().Fonts->AddFontFromFileTTF(utf8.c_str(), kBodySize, &merge);
      } else {
        IWS_LOG_WARN("IWS_UI_CJK_FONT does not exist: %s", cjk);
      }
    }
  }

  if (!body) body = ImGui::GetIO().Fonts->AddFontDefault();
  if (!medium) medium = body;
  if (!semibold) semibold = body;
  if (!bold) bold = body;
  if (!mono) mono = body;
}

} // namespace iws::theme
