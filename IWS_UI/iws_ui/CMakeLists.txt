# iws_ui — the IWS customization built on ui_core: the shell views, the UI process executable
# `iws_ui_core` and the IWS compute worker `iws_api` (TECH §5.7, UI_PROCESS_ARCHITECTURE.md).

# ---- shell library (private to iws_ui_core) -------------------------------
add_library(iws_ui_shell_lib STATIC
  src/shell/shell.cpp
  src/shell/shell_actions.cpp
  src/shell/shell_views_chat.cpp
  src/shell/shell_views_workspace.cpp
  src/shell/shell_views_capability.cpp
  src/shell/compute_transport.cpp)
iws_apply_compile_options(iws_ui_shell_lib)
iws_apply_release_flags(iws_ui_shell_lib)
target_include_directories(iws_ui_shell_lib PUBLIC
  ${IWS_UI_CORE_INCLUDE_DIR}
  ${CMAKE_CURRENT_SOURCE_DIR}/src/shell)
target_link_libraries(iws_ui_shell_lib PUBLIC iws_ui_arsenal_api iws_ui_management_lib)

# ---- UI process executable (window, input, layout, drawing only) ----------
set(IWS_UI_APP_SOURCES src/app/main.cpp)
if(WIN32)
  list(APPEND IWS_UI_APP_SOURCES src/app/iws_ui.rc)
endif()
add_executable(iws_ui_core ${IWS_UI_APP_SOURCES})
if(WIN32)
  # The manifest is embedded through the .rc file (PerMonitorV2 DPI, UTF-8 code page).
  set_source_files_properties(src/app/iws_ui.rc PROPERTIES
    OBJECT_DEPENDS ${CMAKE_CURRENT_SOURCE_DIR}/src/app/iws_ui.manifest)
endif()
iws_apply_compile_options(iws_ui_core)
iws_apply_release_flags(iws_ui_core)
target_link_libraries(iws_ui_core PRIVATE iws_ui_shell_lib iws_imgui_sdl3_gl3)
set_target_properties(iws_ui_core PROPERTIES
  WIN32_EXECUTABLE $<CONFIG:Release>
  MACOSX_BUNDLE ON)
iws_copy_assets(iws_ui_core)
iws_write_third_party_notices(iws_ui_core)

# ---- IWS compute worker: the local service HTTP client (cookie stays here) --
# iws_api.call { method, path, base, timeout, body? } -> parsed JSON or Error.
iws_add_compute_worker(
  ID      iws_api
  SOURCES src/compute/iws_api_worker.cpp)
