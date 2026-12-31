cmake_minimum_required(VERSION 3.25)
project(iws_ui LANGUAGES C CXX VERSION 0.1.0)

if(CMAKE_SOURCE_DIR STREQUAL CMAKE_BINARY_DIR)
  message(FATAL_ERROR "In-source builds are not allowed. Configure into build/<preset> (PLAN P1.1).")
endif()

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
set(CMAKE_C_STANDARD 11)
set(CMAKE_EXPORT_COMPILE_COMMANDS ON)

# Consistent MSVC runtime across SDL, ImGui and IWS (TECH 5.5).
set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded$<$<CONFIG:Debug>:Debug>DLL")

set(CMAKE_RUNTIME_OUTPUT_DIRECTORY ${CMAKE_BINARY_DIR}/bin)
set(CMAKE_LIBRARY_OUTPUT_DIRECTORY ${CMAKE_BINARY_DIR}/lib)
set(CMAKE_ARCHIVE_OUTPUT_DIRECTORY ${CMAKE_BINARY_DIR}/lib)

if(NOT CMAKE_BUILD_TYPE AND NOT CMAKE_CONFIGURATION_TYPES)
  set(CMAKE_BUILD_TYPE Debug CACHE STRING "Build type" FORCE)
endif()

option(IWS_UI_BUILD_TESTS "Build test executables and enable CTest" ON)
option(IWS_UI_BUILD_ARSENALS "Build arsenal UI modules" ON)
option(IWS_UI_WARNINGS_AS_ERRORS "Treat IWS warnings as errors" ON)
option(IWS_UI_SANITIZE "Enable AddressSanitizer for IWS targets" OFF)
option(IWS_UI_IMGUI_DEMO "Compile imgui_demo.cpp and allow --demo" ON)

if(CMAKE_BUILD_TYPE STREQUAL "Debug")
  set(IWS_UI_IMGUI_DEMO ON)
endif()

# ---------------------------------------------------------------------------
# Layout (TECH §4)
#
#   ui_core/      essential, program-independent UI functionality: shared library (core, net, api,
#                 platform, theme, widgets, markdown, arsenal module API), compute process
#                 supervision (ui_management) and the compute host/worker framework (ui_compute).
#   ui_size/      automatic scaling policy used by every program.
#   iws_ui/       the IWS customization built on ui_core: shell views, the UI process executable
#                 (iws_ui_core), the IWS compute worker (iws_api).
#   arsenal_ui/   one UI module per arsenal, built on ui_core.
#   ui_tests/     all tests.
#   ui_documents/ TECH, PLAN and dated reference documents.
#   _source/      read-only upstream clones (imgui, sdl, glfw).
# ---------------------------------------------------------------------------
set(IWS_UI_ROOT ${CMAKE_CURRENT_SOURCE_DIR} CACHE INTERNAL "IWS_UI root")
set(IWS_UI_SOURCE_DIR ${CMAKE_CURRENT_SOURCE_DIR}/_source CACHE INTERNAL "vendored upstream sources")
set(IWS_UI_CORE_ROOT ${CMAKE_CURRENT_SOURCE_DIR}/ui_core CACHE INTERNAL "ui_core root")
set(IWS_UI_COMPUTE_ROOT ${CMAKE_CURRENT_SOURCE_DIR}/ui_core/ui_compute CACHE INTERNAL "ui_compute root")
set(IWS_UI_SIZE_ROOT ${CMAKE_CURRENT_SOURCE_DIR}/ui_size CACHE INTERNAL "ui_size root")
set(IWS_UI_IWS_ROOT ${CMAKE_CURRENT_SOURCE_DIR}/iws_ui CACHE INTERNAL "iws_ui customization root")

list(APPEND CMAKE_MODULE_PATH ${CMAKE_CURRENT_SOURCE_DIR}/cmake)
include(IwsCompileOptions)
include(IwsThirdParty)
include(IwsAssets)
include(IwsArsenal)
include(IwsCompute)

# Third-party targets come first: iws_imgui_core, iws_imgui_sdl3_gl3, iws_imgui_null, SDL3::SDL3-static
iws_define_third_party()

add_subdirectory(ui_size)
add_subdirectory(ui_core)
add_subdirectory(iws_ui)
if(IWS_UI_BUILD_ARSENALS)
  add_subdirectory(arsenal_ui)
endif()

# Generated registries (arsenal modules, compute workers).
iws_generate_arsenal_registry()
iws_generate_compute_registry()

# ---- executable aggregation ------------------------------------------------
# iws_ui_core (UI process) links the shell, every enabled arsenal module and the generated arsenal
# registry; the standalone arsenal apps link every module too so the registry resolves (TECH 11.3).
get_property(_arsenal_targets GLOBAL PROPERTY IWS_ARSENAL_TARGETS)
if(TARGET iws_ui_core)
  if(_arsenal_targets)
    target_link_libraries(iws_ui_core PRIVATE ${_arsenal_targets})
  endif()
  target_link_libraries(iws_ui_core PRIVATE iws_ui_arsenal_registry)
endif()
foreach(_t IN LISTS _arsenal_targets)
  if(TARGET ${_t}_app)
    target_link_libraries(${_t}_app PRIVATE ${_arsenal_targets})
  endif()
endforeach()

# iws_ui_compute (compute host) serves every worker registered by ui_core and iws_ui.
iws_add_compute_host(TARGET iws_ui_compute)
if(TARGET iws_ui_compute)
  target_link_libraries(iws_ui_compute PRIVATE iws_ui_compute_host_lib)
endif()

if(IWS_UI_BUILD_TESTS)
  enable_testing()
  add_subdirectory(ui_tests)
endif()
