#pragma once
#include <cstdio>
#include <string>
#include <vector>

// In-house header-only test framework (TECH 12.1). No third-party test framework.
namespace iws_test {

struct Case {
  const char* suite;
  const char* name;
  void (*fn)();
};

inline std::vector<Case>& registry() {
  static std::vector<Case> cases;
  return cases;
}

struct Registrar {
  Registrar(const char* suite, const char* name, void (*fn)()) {
    registry().push_back({suite, name, fn});
  }
};

inline int g_failures = 0;

inline void check(bool condition, const char* expr, const char* file, int line) {
  if (!condition) {
    std::fprintf(stderr, "  FAIL %s:%d: %s\n", file, line, expr);
    ++g_failures;
  }
}

} // namespace iws_test

#define IWS_TEST(suite, name)                                                                       \
  static void iws_test_fn_##suite##_##name();                                                       \
  static ::iws_test::Registrar iws_test_reg_##suite##_##name(#suite, #name,                         \
                                                             &iws_test_fn_##suite##_##name);        \
  static void iws_test_fn_##suite##_##name()

#define IWS_CHECK(expr) ::iws_test::check(static_cast<bool>(expr), #expr, __FILE__, __LINE__)
#define IWS_CHECK_EQ(a, b)                                                                          \
  ::iws_test::check(static_cast<bool>((a) == (b)), #a " == " #b, __FILE__, __LINE__)
// Evaluates the expression exactly once, so side-effecting setup calls are safe.
#define IWS_REQUIRE(expr)                                                                           \
  do {                                                                                              \
    const bool iws_test_required_ok_ = static_cast<bool>(expr);                                     \
    ::iws_test::check(iws_test_required_ok_, #expr, __FILE__, __LINE__);                            \
    if (!iws_test_required_ok_) return;                                                             \
  } while (0)
