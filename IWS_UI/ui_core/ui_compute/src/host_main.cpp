// iws_ui_compute — generic compute host executable for the IWS UI process family.
//
// Serves registered compute workers over the JSON-lines compute protocol on stdin/stdout. The UI
// process (iws_ui_core) spawns it through ui_management::ComputePool; it can also be run by hand
// for debugging (```echo '{"v":1,"id":1,"method":"hello","params":{}}' | iws_ui_compute --worker markdown```).
//
// Usage:
//   iws_ui_compute [--worker <id>]... [--workers a,b] [--all] [--threads <n>] [--list] [-- <worker args>]
//
// Without --worker/--workers/--all every registered worker is served.
#include <cstdio>
#include <cstring>
#include <iostream>
#include <memory>
#include <string>
#include <vector>

#if defined(_WIN32)
#include <fcntl.h>
#include <io.h>
#endif

#include "iws_ui/compute/compute_registry.h"
#include "iws_ui/compute/worker_host.h"
#include "iws_ui/core/log.h"
#include "iws_ui/core/strings.h"

namespace {

void print_usage() {
  std::printf(
      "iws_ui_compute " IWS_UI_VERSION "\n"
      "Usage: iws_ui_compute [--worker <id>]... [--workers a,b] [--all] [--threads <n>] [--list]\n"
      "                      [-- <worker args...>]\n"
      "  --worker <id>    serve the registered worker <id> (repeatable)\n"
      "  --workers a,b    serve a comma-separated list of workers\n"
      "  --all            serve every registered worker (default)\n"
      "  --threads <n>    request threads (default 4)\n"
      "  --list           list the registered workers and their methods\n"
      "  --help           show this help\n"
      "-h, --help       show this help\n"
      "Arguments after `--` are passed to every served worker.\n");
}

std::vector<std::string> split_commas(const std::string& text) {
  std::vector<std::string> out;
  std::string current;
  for (const char ch : text) {
    if (ch == ',') {
      const std::string item = iws::core::trim(current);
      if (!item.empty()) out.push_back(item);
      current.clear();
    } else {
      current.push_back(ch);
    }
  }
  const std::string item = iws::core::trim(current);
  if (!item.empty()) out.push_back(item);
  return out;
}

} // namespace

int main(int argc, char** argv) {
#if defined(_WIN32)
  // Binary stdin/stdout: no CRLF translation and no Ctrl-Z end-of-file handling.
  _setmode(_fileno(stdin), _O_BINARY);
  _setmode(_fileno(stdout), _O_BINARY);
#endif

  std::vector<std::string> requested;
  std::vector<std::string> worker_args;
  int threads = 4;
  bool list = false;
  bool all = false;

  for (int i = 1; i < argc; ++i) {
    const std::string arg = argv[i];
    if (arg == "--") {
      for (int k = i + 1; k < argc; ++k) worker_args.emplace_back(argv[k]);
      break;
    }
    if (arg == "--help" || arg == "-h") {
      print_usage();
      return 0;
    }
    if (arg == "--list") {
      list = true;
      continue;
    }
    if (arg == "--all") {
      all = true;
      continue;
    }
    if (arg == "--worker" && i + 1 < argc) {
      requested.emplace_back(argv[++i]);
      continue;
    }
    if (arg == "--workers" && i + 1 < argc) {
      for (auto& id : split_commas(argv[++i])) requested.push_back(std::move(id));
      continue;
    }
    if (arg == "--threads" && i + 1 < argc) {
      threads = std::atoi(argv[++i]);
      if (threads < 1) threads = 1;
      if (threads > 32) threads = 32;
      continue;
    }
    std::fprintf(stderr, "iws_ui_compute: unknown argument: %s\n", arg.c_str());
    print_usage();
    return 1;
  }

  const auto registered = iws::ui::compute::registered_workers();

  if (list) {
    for (const auto& registration : registered) {
      std::printf("%s\n", std::string(registration.id).c_str());
      if (registration.factory) {
        std::unique_ptr<iws::ui::compute::ComputeWorker> probe = registration.factory();
        if (probe) {
          for (const auto& method : probe->methods()) {
            std::printf("  %s.%s\n", std::string(registration.id).c_str(), method.c_str());
          }
        }
      }
    }
    return 0;
  }

  std::vector<std::unique_ptr<iws::ui::compute::ComputeWorker>> workers;
  auto add_worker = [&](const std::string& id) -> bool {
    const auto* registration = iws::ui::compute::find_worker(id);
    if (!registration) {
      std::fprintf(stderr, "iws_ui_compute: unknown worker '%s'\n", id.c_str());
      return false;
    }
    std::unique_ptr<iws::ui::compute::ComputeWorker> worker = registration->factory();
    if (!worker) {
      std::fprintf(stderr, "iws_ui_compute: worker '%s' could not be created\n", id.c_str());
      return false;
    }
    workers.push_back(std::move(worker));
    return true;
  };

  if (all || requested.empty()) {
    for (const auto& registration : registered) {
      if (!add_worker(std::string(registration.id))) return 1;
    }
  } else {
    for (const auto& id : requested) {
      if (!add_worker(id)) return 1;
    }
  }
  if (workers.empty()) {
    std::fprintf(stderr, "iws_ui_compute: no workers registered\n");
    return 1;
  }

  iws::ui::compute::WorkerHost host(std::move(workers), threads);
  host.start(worker_args);
  return host.run();
}
