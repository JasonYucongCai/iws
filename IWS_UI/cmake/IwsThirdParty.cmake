# Third-party targets from _source (read-only) — TECH 5.3, 5.4
set(IWS_UI_SOURCE_DIR ${IWS_UI_ROOT}/_source CACHE INTERNAL "")

function(iws_define_third_party)
  # ---- SDL3 (static) -----------------------------------------------------
  set(SDL_STATIC ON CACHE BOOL "" FORCE)
  set(SDL_SHARED OFF CACHE BOOL "" FORCE)
  set(SDL_TEST_LIBRARY OFF CACHE BOOL "" FORCE)
  set(SDL_TESTS OFF CACHE BOOL "" FORCE)
  set(SDL_EXAMPLES OFF CACHE BOOL "" FORCE)
  set(SDL_INSTALL OFF CACHE BOOL "" FORCE)
  add_subdirectory(${IWS_UI_SOURCE_DIR}/sdl ${CMAKE_BINARY_DIR}/_deps/sdl EXCLUDE_FROM_ALL SYSTEM)

  find_package(OpenGL REQUIRED)

  # ---- IWS assert object library (no other dependencies) -----------------
  add_library(iws_ui_assert STATIC
    ${IWS_UI_CORE_ROOT}/src/core/imgui_assert.cpp)
  iws_apply_compile_options(iws_ui_assert)
  target_include_directories(iws_ui_assert PUBLIC ${IWS_UI_CORE_ROOT}/include)

  # ---- Dear ImGui core ---------------------------------------------------
  set(IWS_IMGUI_DIR ${IWS_UI_SOURCE_DIR}/imgui)
  set(IWS_IMGUI_SOURCES
    ${IWS_IMGUI_DIR}/imgui.cpp
    ${IWS_IMGUI_DIR}/imgui_draw.cpp
    ${IWS_IMGUI_DIR}/imgui_tables.cpp
    ${IWS_IMGUI_DIR}/imgui_widgets.cpp
    ${IWS_IMGUI_DIR}/misc/cpp/imgui_stdlib.cpp)
  if(IWS_UI_IMGUI_DEMO)
    list(APPEND IWS_IMGUI_SOURCES ${IWS_IMGUI_DIR}/imgui_demo.cpp)
  endif()

  add_library(iws_imgui_core STATIC ${IWS_IMGUI_SOURCES})
  target_include_directories(iws_imgui_core SYSTEM PUBLIC
    ${IWS_IMGUI_DIR}
    ${IWS_IMGUI_DIR}/misc/cpp
    ${IWS_IMGUI_DIR}/backends)
  target_include_directories(iws_imgui_core PUBLIC
    ${IWS_UI_CORE_ROOT}/include)
  target_compile_definitions(iws_imgui_core PUBLIC
    "IMGUI_USER_CONFIG=\"iws_ui/iws_imconfig.h\"")
  target_link_libraries(iws_imgui_core PUBLIC iws_ui_assert)
  if(IWS_UI_IMGUI_DEMO)
    target_compile_definitions(iws_imgui_core PUBLIC IWS_UI_IMGUI_DEMO=1)
  endif()

  # ---- ImGui + SDL3 + OpenGL3 backends -----------------------------------
  add_library(iws_imgui_sdl3_gl3 STATIC
    ${IWS_IMGUI_DIR}/backends/imgui_impl_sdl3.cpp
    ${IWS_IMGUI_DIR}/backends/imgui_impl_opengl3.cpp)
  target_include_directories(iws_imgui_sdl3_gl3 SYSTEM PUBLIC ${IWS_IMGUI_DIR}/backends)
  target_link_libraries(iws_imgui_sdl3_gl3 PUBLIC iws_imgui_core SDL3::SDL3-static OpenGL::GL)
  if(APPLE)
    target_compile_definitions(iws_imgui_sdl3_gl3 PUBLIC GL_SILENCE_DEPRECATION)
  endif()

  # ---- ImGui null backend (headless tests) -------------------------------
  add_library(iws_imgui_null STATIC
    ${IWS_IMGUI_DIR}/backends/imgui_impl_null.cpp)
  target_include_directories(iws_imgui_null SYSTEM PUBLIC ${IWS_IMGUI_DIR}/backends)
  target_link_libraries(iws_imgui_null PUBLIC iws_imgui_core)
endfunction()
