# IWS UI scaling policy (documented in UI_SIZE_SCALING.md).
#
# Pure C++20, no ImGui / SDL dependency: any IWS program (iws_ui_core, iws_ui_compute, arsenal apps,
# future tools) can link iws_ui_size_lib to size windows and lay out UI from one layout scale.

add_library(iws_ui_size_lib STATIC src/ui_scale.cpp)
iws_apply_compile_options(iws_ui_size_lib)
iws_apply_release_flags(iws_ui_size_lib)
target_include_directories(iws_ui_size_lib PUBLIC ${CMAKE_CURRENT_SOURCE_DIR}/include)
target_compile_features(iws_ui_size_lib PUBLIC cxx_std_20)
