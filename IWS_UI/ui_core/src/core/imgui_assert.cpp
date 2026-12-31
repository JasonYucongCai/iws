#include "iws_ui/iws_imconfig.h"

#include <cstdio>
#include <cstdlib>

namespace iws::ui::detail {

void imgui_assert_failed(const char* expr, const char* file, int line) {
  std::fprintf(stderr, "ImGui assertion failed: %s\n  at %s:%d\n", expr ? expr : "(null)",
               file ? file : "(null)", line);
  std::fflush(stderr);
  std::abort();
}

} // namespace iws::ui::detail
