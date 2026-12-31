# Compute host framework and the workers it serves (TECH §6.1, UI_PROCESS_ARCHITECTURE.md).
#
# The framework (compute_worker.h, worker_host, registry, host_main.cpp) is program-independent;
# workers are registered with iws_add_compute_worker() (cmake/IwsCompute.cmake). The registry and
# the host executable are generated at the top level, after ui_core and the programs (iws_ui,
# arsenal_ui) have registered their workers, so one host serves all of them.

# ---- framework ------------------------------------------------------------
add_library(iws_ui_compute_host_lib STATIC
  src/worker_host.cpp)
iws_apply_compile_options(iws_ui_compute_host_lib)
iws_apply_release_flags(iws_ui_compute_host_lib)
target_include_directories(iws_ui_compute_host_lib PUBLIC
  ${CMAKE_CURRENT_SOURCE_DIR}/include
  ${IWS_UI_CORE_ROOT}/ui_management/include)
target_link_libraries(iws_ui_compute_host_lib PUBLIC iws_ui_core_lib)

# ---- generic workers ------------------------------------------------------
# markdown.parse: pure markdown -> block/inline JSON, used by the markdown view and available to
# other programs.
iws_add_compute_worker(
  ID      markdown
  SOURCES workers/markdown_worker.cpp
  LIBS    iws_ui_widgets_lib)
