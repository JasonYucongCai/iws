#include "iws_ui/platform/clipboard.h"

#include <SDL3/SDL.h>

#include "iws_ui/core/strings.h"

namespace iws::platform {

void set_clipboard(std::string_view text) { SDL_SetClipboardText(std::string(text).c_str()); }

std::string get_clipboard() {
  char* text = SDL_GetClipboardText();
  if (!text) return {};
  std::string out(text);
  SDL_free(text);
  return out;
}

core::Result<void> open_url(std::string_view url) {
  if (!(core::starts_with(url, "http://") || core::starts_with(url, "https://") ||
        core::starts_with(url, "mailto:"))) {
    return core::Error{"UI_URL_SCHEME", "only http, https and mailto URLs may be opened", 0};
  }
  if (!SDL_OpenURL(std::string(url).c_str())) {
    return core::Error{"UI_OPEN_URL", std::string("cannot open URL: ") + SDL_GetError(), 0};
  }
  return core::Result<void>::success();
}

std::string base_path() {
  // SDL_GetBasePath returns a borrowed pointer owned by SDL: never free it.
  const char* p = SDL_GetBasePath();
  if (!p) return {};
  return std::string(p);
}

std::string pref_path() {
  char* p = SDL_GetPrefPath("IWS", "iws_ui");
  if (!p) return base_path();
  std::string out(p);
  SDL_free(p);
  return out;
}

} // namespace iws::platform
