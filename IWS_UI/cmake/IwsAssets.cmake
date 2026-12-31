# Copy fonts and third-party notices next to the executables — TECH 5.8
function(iws_copy_assets target)
  set(dst ${CMAKE_BINARY_DIR}/bin/assets/fonts)
  add_custom_command(TARGET ${target} POST_BUILD
    COMMAND ${CMAKE_COMMAND} -E make_directory ${dst}
    COMMAND ${CMAKE_COMMAND} -E copy_directory_if_different
      ${IWS_UI_CORE_ROOT}/assets/fonts ${dst}
    COMMAND ${CMAKE_COMMAND} -E copy_directory_if_different
      ${IWS_UI_SOURCE_DIR}/imgui/misc/fonts ${dst}
    COMMENT "Copying font assets")
endfunction()

# Generate THIRD_PARTY_NOTICES.md in the bin folder.
function(iws_write_third_party_notices target)
  set(out ${CMAKE_BINARY_DIR}/bin/THIRD_PARTY_NOTICES.md)
  set(contents "# Third-party notices\n\n## Dear ImGui\n\nLicense: MIT\n\n")
  set(imgui_lic ${IWS_UI_SOURCE_DIR}/imgui/LICENSE.txt)
  set(sdl_lic ${IWS_UI_SOURCE_DIR}/sdl/LICENSE.txt)
  file(READ ${imgui_lic} _imgui_text)
  file(READ ${sdl_lic} _sdl_text)
  string(APPEND contents "## SDL3\n\nLicense: zlib\n\n")
  file(WRITE ${out}.tmp "${contents}")
  add_custom_command(TARGET ${target} POST_BUILD
    COMMAND ${CMAKE_COMMAND} -E copy_if_different ${out}.tmp ${out}
    COMMENT "Writing THIRD_PARTY_NOTICES.md")
endfunction()
