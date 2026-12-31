#include <cstdio>
#include <cstring>
#include <string>

#include "iws_test.h"

int main(int argc, char** argv) {
  std::setvbuf(stdout, nullptr, _IONBF, 0); // keep progress visible when a test aborts
  std::string filter;
  bool list = false;
  for (int i = 1; i < argc; ++i) {
    if (std::strcmp(argv[i], "--list") == 0) {
      list = true;
    } else if (std::strcmp(argv[i], "--filter") == 0 && i + 1 < argc) {
      filter = argv[++i];
    }
  }

  int passed = 0;
  int failed = 0;
  for (const auto& test : iws_test::registry()) {
    const std::string full = std::string(test.suite) + "." + test.name;
    if (list) {
      std::printf("%s\n", full.c_str());
      continue;
    }
    if (!filter.empty() && full.find(filter) == std::string::npos) continue;
    iws_test::g_failures = 0;
    std::printf("[ RUN  ] %s\n", full.c_str());
    test.fn();
    if (iws_test::g_failures == 0) {
      ++passed;
      std::printf("[  OK  ] %s\n", full.c_str());
    } else {
      ++failed;
      std::printf("[ FAIL ] %s (%d checks failed)\n", full.c_str(), iws_test::g_failures);
    }
  }
  if (list) return 0;
  std::printf("%d passed, %d failed\n", passed, failed);
  return failed == 0 ? 0 : 1;
}
