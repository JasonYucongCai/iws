# IWS UI management library: compute process supervision, IPC and request routing (generic).
add_library(iws_ui_management_lib STATIC
  src/compute_pool.cpp)
iws_apply_compile_options(iws_ui_management_lib)
iws_apply_release_flags(iws_ui_management_lib)
target_include_directories(iws_ui_management_lib PUBLIC ${CMAKE_CURRENT_SOURCE_DIR}/include)
target_link_libraries(iws_ui_management_lib PUBLIC iws_ui_core_lib)
