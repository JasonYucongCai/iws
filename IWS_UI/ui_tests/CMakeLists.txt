# IWS UI tests (TECH 12): in-house iws_test.h + headless ImGui driver + loopback mock backend.
# Sources live in IWS_UI/ui_tests (core/, ui/, shell/, support/). Target names follow TECH 5.7.

set(IWS_UI_TEST_SUPPORT
  support/test_main.cpp)

# ---- core tests: no ImGui -------------------------------------------------
add_executable(iws_ui_core_tests
  ${IWS_UI_TEST_SUPPORT}
  support/mock_http_server.cpp
  core/test_core.cpp
  core/test_api.cpp
  core/test_ui_size.cpp)
iws_apply_compile_options(iws_ui_core_tests)
target_include_directories(iws_ui_core_tests PRIVATE ${CMAKE_CURRENT_SOURCE_DIR}/support)
target_link_libraries(iws_ui_core_tests PRIVATE iws_ui_core_lib)
add_test(NAME iws_ui_core_tests COMMAND iws_ui_core_tests)
set_tests_properties(iws_ui_core_tests PROPERTIES LABELS "core")

# ---- compute process tests: protocol, worker host, supervised process pool (TECH §6.x) --------
add_executable(iws_ui_compute_tests
  ${IWS_UI_TEST_SUPPORT}
  core/test_compute.cpp)
iws_apply_compile_options(iws_ui_compute_tests)
target_include_directories(iws_ui_compute_tests PRIVATE ${CMAKE_CURRENT_SOURCE_DIR}/support)
target_link_libraries(iws_ui_compute_tests PRIVATE
  iws_ui_management_lib iws_ui_compute_host_lib)
# The pool test spawns the real compute host executable built by ui_compute/.
target_compile_definitions(iws_ui_compute_tests PRIVATE
  IWS_COMPUTE_HOST_PATH="$<TARGET_FILE:iws_ui_compute>")
add_test(NAME iws_ui_compute_tests COMMAND iws_ui_compute_tests)
set_tests_properties(iws_ui_compute_tests PROPERTIES LABELS "core")

# ---- UI tests: theme, widgets, markdown on the ImGui null backend ----------
add_executable(iws_ui_tests
  ${IWS_UI_TEST_SUPPORT}
  support/ui_driver.cpp
  ui/test_theme.cpp
  ui/test_widgets.cpp
  ui/test_markdown.cpp)
iws_apply_compile_options(iws_ui_tests)
target_include_directories(iws_ui_tests PRIVATE ${CMAKE_CURRENT_SOURCE_DIR}/support)
target_link_libraries(iws_ui_tests PRIVATE iws_ui_widgets_lib iws_imgui_null)
add_test(NAME iws_ui_tests COMMAND iws_ui_tests)
set_tests_properties(iws_ui_tests PROPERTIES LABELS "ui")

# ---- shell tests: INV 1-2 behaviour with the mock IWS backend --------------
add_executable(iws_ui_shell_tests
  ${IWS_UI_TEST_SUPPORT}
  support/ui_driver.cpp
  support/mock_http_server.cpp
  shell/test_shell.cpp)
iws_apply_compile_options(iws_ui_shell_tests)
target_include_directories(iws_ui_shell_tests PRIVATE ${CMAKE_CURRENT_SOURCE_DIR}/support)
# iws_ui_widgets_lib contains platform/window.cpp, which references the SDL3/GL3 backends even
# though the tests use the null backend and never create a window; link the GL backend for the
# symbols so no unresolved-externals error occurs headless.
target_link_libraries(iws_ui_shell_tests PRIVATE
  iws_ui_shell_lib iws_imgui_null iws_imgui_sdl3_gl3 iws_ui_arsenal_api iws_ui_arsenal_registry)
get_property(_ui_test_arsenal_targets GLOBAL PROPERTY IWS_ARSENAL_TARGETS)
if(_ui_test_arsenal_targets)
  target_link_libraries(iws_ui_shell_tests PRIVATE ${_ui_test_arsenal_targets})
endif()
add_test(NAME iws_ui_shell_tests COMMAND iws_ui_shell_tests)
set_tests_properties(iws_ui_shell_tests PROPERTIES LABELS "ui")

# ---- GL smoke test (skipped on headless CI) --------------------------------
if(TARGET iws_ui_core AND NOT IWS_UI_HEADLESS_CI)
  add_test(NAME iws_ui_smoke COMMAND iws_ui_core --smoke-test)
  set_tests_properties(iws_ui_smoke PROPERTIES LABELS "slow")
endif()
