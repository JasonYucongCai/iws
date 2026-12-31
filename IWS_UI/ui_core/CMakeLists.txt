# IWS UI core — essential, program-independent UI functionality (TECH §5.7).
#
# Everything built here can be reused by any program that wants the IWS look and behaviour:
#   iws_ui_core_lib      core (result, json, log, strings, settings, jobs), net (HTTP, URL, cookie),
#                        api (IWS local service client)
#   iws_ui_widgets_lib   theme, widgets, markdown, platform (SDL3 window, clipboard)
#   iws_ui_arsenal_api   arsenal module interface + registry + generic module
#   ui_management/       compute process supervision, protocol and routing (iws_ui_management_lib)
#   ui_compute/          compute host framework and generic workers (iws_ui_compute_host_lib)
#
# The IWS customization is built on top of it in ../iws_ui (shell, UI process executable, IWS
# worker) and ../arsenal_ui (per-arsenal modules).

set(IWS_UI_INCLUDE_DIR ${CMAKE_CURRENT_SOURCE_DIR}/include)
set(IWS_UI_CORE_INCLUDE_DIR ${IWS_UI_INCLUDE_DIR})

# ---- core library (no ImGui, no SDL video) --------------------------------
add_library(iws_ui_core_lib STATIC
  src/core/log.cpp
  src/core/strings.cpp
  src/core/time.cpp
  src/core/uuid.cpp
  src/core/json.cpp
  src/core/job_queue.cpp
  src/core/settings.cpp
  src/net/url.cpp
  src/net/http_client.cpp
  src/api/api_parse.cpp
  src/api/iws_api.cpp)
iws_apply_compile_options(iws_ui_core_lib)
iws_apply_release_flags(iws_ui_core_lib)
target_include_directories(iws_ui_core_lib PUBLIC ${IWS_UI_INCLUDE_DIR})
target_link_libraries(iws_ui_core_lib PUBLIC SDL3::SDL3-static iws_ui_size_lib)
if(WIN32)
  target_link_libraries(iws_ui_core_lib PUBLIC ws2_32)
endif()

# ---- widgets library (theme, widgets, markdown, platform) -----------------
add_library(iws_ui_widgets_lib STATIC
  src/theme/theme.cpp
  src/theme/fonts.cpp
  src/theme/icons.cpp
  src/widgets/probe.cpp
  src/widgets/text.cpp
  src/widgets/buttons.cpp
  src/widgets/controls.cpp
  src/widgets/badges.cpp
  src/widgets/containers.cpp
  src/widgets/kv_table.cpp
  src/widgets/rich_text.cpp
  src/widgets/log_console.cpp
  src/markdown/markdown.cpp
  src/markdown/markdown_view.cpp
  src/platform/window.cpp
  src/platform/clipboard.cpp)
iws_apply_compile_options(iws_ui_widgets_lib)
iws_apply_release_flags(iws_ui_widgets_lib)
target_include_directories(iws_ui_widgets_lib PUBLIC ${IWS_UI_INCLUDE_DIR})
target_link_libraries(iws_ui_widgets_lib PUBLIC iws_ui_core_lib iws_imgui_core)

# ---- arsenal module API ----------------------------------------------------
# Interface, registry contract and the generic host module shared by every arsenal_ui module.
# The standalone arsenal app entry point (src/app/standalone_main.cpp) is compiled into each
# iws_arsenal_<id>_app by IwsArsenal.cmake.
add_library(iws_ui_arsenal_api STATIC
  src/arsenal/generic_module.cpp)
iws_apply_compile_options(iws_ui_arsenal_api)
iws_apply_release_flags(iws_ui_arsenal_api)
target_include_directories(iws_ui_arsenal_api PUBLIC ${IWS_UI_INCLUDE_DIR})
target_link_libraries(iws_ui_arsenal_api PUBLIC iws_ui_widgets_lib)

# ---- compute process supervision and compute host framework (TECH §6.1) ---
add_subdirectory(ui_management)
add_subdirectory(ui_compute)
