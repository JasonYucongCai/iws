#pragma once
#include <string>
#include <string_view>

#include "iws_ui/core/result.h"

namespace iws::platform {

// Clipboard helpers (SDL3). Runs on the UI thread.
void set_clipboard(std::string_view text);
std::string get_clipboard();

// Opens an http/https/mailto URL externally (SDL_OpenURL).
core::Result<void> open_url(std::string_view url);

// Base path of the executable (SDL_GetBasePath).
std::string base_path();

// Preferred user data directory for iws_ui (SDL_GetPrefPath).
std::string pref_path();

} // namespace iws::platform
