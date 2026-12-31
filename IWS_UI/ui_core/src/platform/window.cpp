#include "iws_ui/platform/window.h"

#include <SDL3/SDL.h>
#include <SDL3/SDL_opengl.h>

#include <algorithm>
#include <cmath>
#include <vector>

#include "imgui_impl_opengl3.h"
#include "imgui_impl_sdl3.h"
#include "iws_ui/core/log.h"

namespace iws::platform {
namespace {

const char* glsl_version() {
#if defined(__APPLE__)
  return "#version 150";
#else
  return "#version 330 core";
#endif
}

} // namespace

Window::Window() = default;

Window::~Window() { destroy(); }

void Window::refresh_display_metrics() {
  iws::size::DisplayMetrics metrics;
  SDL_DisplayID display = SDL_GetPrimaryDisplay();
  if (window_) display = SDL_GetDisplayForWindow(window_);
  if (display == 0) display = SDL_GetPrimaryDisplay();

  const float content = display ? SDL_GetDisplayContentScale(display) : 0.0f;
  metrics.content_scale = content > 0.0f ? content : 1.0f;

  if (const SDL_DisplayMode* mode = display ? SDL_GetCurrentDisplayMode(display) : nullptr) {
    // SDL3 reports the mode size in points and `pixel_density` as the points -> pixels factor.
    const float density = mode->pixel_density > 0.0f ? mode->pixel_density : metrics.content_scale;
    metrics.pixel_width = static_cast<int>(std::lround(static_cast<float>(mode->w) * density));
    metrics.pixel_height = static_cast<int>(std::lround(static_cast<float>(mode->h) * density));
    metrics.usable_width = mode->w;
    metrics.usable_height = mode->h;
  } else if (window_) {
    const ImVec2 logical = logical_size();
    metrics.usable_width = static_cast<int>(logical.x);
    metrics.usable_height = static_cast<int>(logical.y);
    metrics.pixel_width =
        static_cast<int>(std::lround(logical.x * metrics.content_scale));
    metrics.pixel_height =
        static_cast<int>(std::lround(logical.y * metrics.content_scale));
  }
  if (SDL_Rect usable{};
      display && SDL_GetDisplayUsableBounds(display, &usable) && usable.w > 0 && usable.h > 0) {
    metrics.usable_width = usable.w;
    metrics.usable_height = usable.h;
  }
  if (metrics.pixel_width <= 0) metrics.pixel_width = 1920;
  if (metrics.pixel_height <= 0) metrics.pixel_height = 1080;
  if (metrics.usable_width <= 0) metrics.usable_width = metrics.pixel_width;
  if (metrics.usable_height <= 0) metrics.usable_height = metrics.pixel_height;

  metrics_ = metrics;
  content_scale_ = metrics.content_scale;
}

core::Result<void> Window::create(const WindowConfig& config) {
  if (!SDL_Init(SDL_INIT_VIDEO | SDL_INIT_EVENTS)) {
    return core::Error{"UI_SDL_INIT", std::string("SDL_Init failed: ") + SDL_GetError(), 0};
  }

  SDL_GL_SetAttribute(SDL_GL_CONTEXT_FLAGS, SDL_GL_CONTEXT_FORWARD_COMPATIBLE_FLAG);
  SDL_GL_SetAttribute(SDL_GL_CONTEXT_PROFILE_MASK, SDL_GL_CONTEXT_PROFILE_CORE);
  SDL_GL_SetAttribute(SDL_GL_CONTEXT_MAJOR_VERSION, 3);
#if defined(__APPLE__)
  SDL_GL_SetAttribute(SDL_GL_CONTEXT_MINOR_VERSION, 2);
#else
  SDL_GL_SetAttribute(SDL_GL_CONTEXT_MINOR_VERSION, 3);
#endif
  SDL_GL_SetAttribute(SDL_GL_DOUBLEBUFFER, 1);
  SDL_GL_SetAttribute(SDL_GL_DEPTH_SIZE, 24);
  SDL_GL_SetAttribute(SDL_GL_STENCIL_SIZE, 8);

  // Display metrics of the primary display drive the default window size (ui_size policy).
  refresh_display_metrics();
  int width = config.width;
  int height = config.height;
  if (width <= 0 || height <= 0) {
    const iws::size::Size2 default_size = iws::size::default_window_size(metrics_);
    if (width <= 0) width = default_size.width;
    if (height <= 0) height = default_size.height;
  }

  SDL_WindowFlags flags = SDL_WINDOW_OPENGL | SDL_WINDOW_RESIZABLE | SDL_WINDOW_HIGH_PIXEL_DENSITY;
  if (config.hidden) flags |= SDL_WINDOW_HIDDEN;

  window_ = SDL_CreateWindow(config.title.c_str(), width, height, flags);
  if (!window_) {
    return core::Error{"UI_WINDOW_FAILED", std::string("SDL_CreateWindow failed: ") + SDL_GetError(),
                       2};
  }

  gl_context_ = SDL_GL_CreateContext(window_);
  if (!gl_context_) {
    return core::Error{"UI_GL_CONTEXT",
                       std::string("cannot create an OpenGL 3.3 core context (update your graphics "
                                   "driver): ") +
                           SDL_GetError(),
                       3};
  }
  SDL_GL_MakeCurrent(window_, reinterpret_cast<SDL_GLContext>(gl_context_));
  SDL_GL_SetSwapInterval(config.vsync ? 1 : 0);

  refresh_display_metrics();

  ImGui::CreateContext();
  ImGuiIO& io = ImGui::GetIO();
  io.ConfigFlags |= ImGuiConfigFlags_NavEnableKeyboard;
  // No layout file until the app sets one (main.cpp points io.IniFilename at the pref path), so
  // running a binary never drops an imgui.ini into the working directory.
  io.IniFilename = nullptr;

  if (!ImGui_ImplSDL3_InitForOpenGL(window_, reinterpret_cast<SDL_GLContext>(gl_context_))) {
    return core::Error{"UI_IMGUI_BACKEND", "ImGui SDL3 backend failed to initialise", 2};
  }
  if (!ImGui_ImplOpenGL3_Init(glsl_version())) {
    return core::Error{"UI_IMGUI_BACKEND", "ImGui OpenGL3 backend failed to initialise", 3};
  }
  imgui_backends_ = true;
  SDL_StartTextInput(window_);
  return core::Result<void>::success();
}

void Window::destroy() {
  if (imgui_backends_) {
    ImGui_ImplOpenGL3_Shutdown();
    ImGui_ImplSDL3_Shutdown();
    imgui_backends_ = false;
  }
  if (window_ && ImGui::GetCurrentContext()) {
    ImGui::DestroyContext();
  }
  if (gl_context_) {
    SDL_GL_DestroyContext(reinterpret_cast<SDL_GLContext>(gl_context_));
    gl_context_ = nullptr;
  }
  if (window_) {
    SDL_DestroyWindow(window_);
    window_ = nullptr;
  }
  SDL_Quit();
}

bool Window::process_event(const SDL_Event& event) {
  if (imgui_backends_) ImGui_ImplSDL3_ProcessEvent(&event);
  if (event.type == SDL_EVENT_QUIT) should_close_ = true;
  if (event.type == SDL_EVENT_WINDOW_CLOSE_REQUESTED) should_close_ = true;
  switch (event.type) {
    case SDL_EVENT_WINDOW_DISPLAY_SCALE_CHANGED:
    case SDL_EVENT_WINDOW_DISPLAY_CHANGED:
    case SDL_EVENT_WINDOW_MOVED:
    case SDL_EVENT_WINDOW_RESIZED:
    case SDL_EVENT_WINDOW_PIXEL_SIZE_CHANGED:
      refresh_display_metrics();
      break;
    default:
      break;
  }
  return should_close_;
}

void Window::begin_frame() {
  ImGui_ImplOpenGL3_NewFrame();
  ImGui_ImplSDL3_NewFrame();
  ImGui::NewFrame();
}

void Window::end_frame(const std::string* screenshot_path) {
  ImGui::Render();
  const ImVec2 pixels = pixel_size();
  glViewport(0, 0, static_cast<GLsizei>(pixels.x), static_cast<GLsizei>(pixels.y));
  glClearColor(0.957f, 0.969f, 0.957f, 1.0f); // page #f4f7f4
  glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
  ImGui_ImplOpenGL3_RenderDrawData(ImGui::GetDrawData());
  if (screenshot_path && !screenshot_path->empty()) save_screenshot(*screenshot_path);
  SDL_GL_SwapWindow(window_);
}

void Window::show() {
  if (window_) SDL_ShowWindow(window_);
}

void Window::set_ini_path(const std::string& path) {
  ini_path_ = path;
  ImGui::GetIO().IniFilename = ini_path_.empty() ? nullptr : ini_path_.c_str();
}

void Window::set_minimum_size(int w, int h) {
  if (window_) SDL_SetWindowMinimumSize(window_, w, h);
}

void Window::apply_minimum_layout_size(float layout_scale) {
  iws::size::UiScale scale;
  scale.layout_scale = layout_scale > 0.0f ? layout_scale : 1.0f;
  const iws::size::Size2 minimum = iws::size::minimum_window_size(scale);
  int width = minimum.width;
  int height = minimum.height;
  if (metrics_.usable_width > 0) width = std::min(width, metrics_.usable_width);
  if (metrics_.usable_height > 0) height = std::min(height, metrics_.usable_height);
  set_minimum_size(width, height);
}

ImVec2 Window::logical_size() const {
  int w = 0, h = 0;
  if (window_) SDL_GetWindowSize(window_, &w, &h);
  return ImVec2(static_cast<float>(w), static_cast<float>(h));
}

ImVec2 Window::pixel_size() const {
  int w = 0, h = 0;
  if (window_) SDL_GetWindowSizeInPixels(window_, &w, &h);
  return ImVec2(static_cast<float>(w), static_cast<float>(h));
}

bool Window::save_screenshot(const std::string& path) {
  if (!window_ || !gl_context_) return false;
  const ImVec2 pixels = pixel_size();
  const int w = static_cast<int>(pixels.x);
  const int h = static_cast<int>(pixels.y);
  if (w <= 0 || h <= 0) return false;
  std::vector<unsigned char> rgb(static_cast<size_t>(w) * static_cast<size_t>(h) * 3);
  glPixelStorei(GL_PACK_ALIGNMENT, 1);
  glReadPixels(0, 0, w, h, GL_RGB, GL_UNSIGNED_BYTE, rgb.data());

  SDL_Surface* surface = SDL_CreateSurface(w, h, SDL_PIXELFORMAT_RGB24);
  if (!surface) return false;
  if (!SDL_LockSurface(surface)) {
    SDL_DestroySurface(surface);
    return false;
  }
  auto* dst = static_cast<unsigned char*>(surface->pixels);
  for (int y = 0; y < h; ++y) {
    const unsigned char* src_row = rgb.data() + static_cast<size_t>(h - 1 - y) * static_cast<size_t>(w) * 3;
    std::copy(src_row, src_row + static_cast<size_t>(w) * 3, dst + static_cast<size_t>(y) * surface->pitch);
  }
  SDL_UnlockSurface(surface);
  const bool ok = SDL_SavePNG(surface, path.c_str());
  SDL_DestroySurface(surface);
  return ok;
}

} // namespace iws::platform
