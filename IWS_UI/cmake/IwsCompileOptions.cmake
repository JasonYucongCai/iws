# iws_apply_compile_options(<target>)  — TECH 5.5
function(iws_apply_compile_options target)
  target_compile_features(${target} PUBLIC cxx_std_20)
  if(MSVC)
    target_compile_options(${target} PRIVATE /W4 /permissive- /utf-8 /Zc:__cplusplus /Zc:preprocessor /EHsc /bigobj)
    if(IWS_UI_WARNINGS_AS_ERRORS)
      target_compile_options(${target} PRIVATE /WX)
    endif()
    if(IWS_UI_SANITIZE)
      target_compile_options(${target} PRIVATE /fsanitize=address)
    endif()
    target_compile_definitions(${target} PRIVATE
      NOMINMAX WIN32_LEAN_AND_MEAN UNICODE _UNICODE _CRT_SECURE_NO_WARNINGS)
  else()
    target_compile_options(${target} PRIVATE
      -Wall -Wextra -Wpedantic -Wshadow -Wconversion -Wno-sign-conversion -fvisibility=hidden)
    if(IWS_UI_WARNINGS_AS_ERRORS)
      target_compile_options(${target} PRIVATE -Werror)
    endif()
    if(IWS_UI_SANITIZE)
      target_compile_options(${target} PRIVATE -fsanitize=address,undefined -fno-omit-frame-pointer)
      target_link_options(${target} PRIVATE -fsanitize=address,undefined)
    endif()
  endif()
  target_compile_definitions(${target} PRIVATE
    IWS_UI_VERSION="${PROJECT_VERSION}"
    $<$<CONFIG:Debug>:IWS_UI_DEBUG=1>)
endfunction()

# Release keeps PDBs (TECH 5.5).
function(iws_apply_release_flags target)
  if(MSVC)
    target_compile_options(${target} PRIVATE $<$<CONFIG:Release>:/O2 /Zi>)
    target_link_options(${target} PRIVATE $<$<CONFIG:Release>:/DEBUG /OPT:REF /OPT:ICF>)
  else()
    target_compile_options(${target} PRIVATE $<$<CONFIG:Release>:-O2 -g>)
  endif()
endfunction()
