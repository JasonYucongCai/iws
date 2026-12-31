#include "iws_ui/core/log.h"

#include <atomic>
#include <chrono>
#include <cstdarg>
#include <cstdio>
#include <cstring>
#include <ctime>
#include <filesystem>
#include <mutex>
#include <string>

namespace iws::core {
namespace {

std::mutex g_log_mu;
std::atomic<int> g_level{static_cast<int>(LogLevel::Info)};
std::string g_log_path;
std::FILE* g_file = nullptr;
std::uintmax_t g_bytes = 0;
constexpr std::uintmax_t kMaxBytes = 4 * 1024 * 1024;

const char* level_name(LogLevel l) {
  switch (l) {
    case LogLevel::Debug: return "DEBUG";
    case LogLevel::Info: return "INFO";
    case LogLevel::Warn: return "WARN";
    case LogLevel::Error: return "ERROR";
  }
  return "INFO";
}

void rotate_if_needed() {
  if (!g_file || g_log_path.empty()) return;
  if (g_bytes < kMaxBytes) return;
  std::fclose(g_file);
  g_file = nullptr;
  std::error_code ec;
  const std::string backup = g_log_path + ".1";
  std::filesystem::remove(backup, ec);
  std::filesystem::rename(g_log_path, backup, ec);
  g_file = std::fopen(g_log_path.c_str(), "ab");
  g_bytes = 0;
}

void write_line(const std::string& line) {
  std::lock_guard<std::mutex> lock(g_log_mu);
  std::fprintf(stderr, "%s\n", line.c_str());
  if (!g_file) return;
  const int n = std::fprintf(g_file, "%s\n", line.c_str());
  std::fflush(g_file);
  if (n > 0) g_bytes += static_cast<std::uintmax_t>(n);
  rotate_if_needed();
}

} // namespace

void log_init(const std::string& file_path, LogLevel level) {
  std::lock_guard<std::mutex> lock(g_log_mu);
  g_level.store(static_cast<int>(level));
  if (g_file) {
    std::fclose(g_file);
    g_file = nullptr;
  }
  g_log_path = file_path;
  g_bytes = 0;
  if (!file_path.empty()) {
    std::error_code ec;
    const auto parent = std::filesystem::path(file_path).parent_path();
    if (!parent.empty()) std::filesystem::create_directories(parent, ec);
    g_file = std::fopen(file_path.c_str(), "ab");
    if (g_file) {
      std::fseek(g_file, 0, SEEK_END);
      const long size = std::ftell(g_file);
      if (size > 0) g_bytes = static_cast<std::uintmax_t>(size);
    }
  }
}

void log_shutdown() {
  std::lock_guard<std::mutex> lock(g_log_mu);
  if (g_file) {
    std::fclose(g_file);
    g_file = nullptr;
  }
  g_log_path.clear();
}

void log_set_level(LogLevel level) { g_level.store(static_cast<int>(level)); }

LogLevel log_level() { return static_cast<LogLevel>(g_level.load()); }

bool log_is_enabled(LogLevel level) { return static_cast<int>(level) >= g_level.load(); }

void log_write(LogLevel level, const char* fmt, ...) {
  if (!fmt) return;
  if (static_cast<int>(level) < g_level.load()) return;

  char message[4096];
  va_list args;
  va_start(args, fmt);
  std::vsnprintf(message, sizeof(message), fmt, args);
  va_end(args);

  using namespace std::chrono;
  const auto now = system_clock::now();
  const auto t = system_clock::to_time_t(now);
  const auto ms = duration_cast<milliseconds>(now.time_since_epoch()).count() % 1000;
  std::tm tm_buf{};
#if defined(_WIN32)
  localtime_s(&tm_buf, &t);
#else
  localtime_r(&t, &tm_buf);
#endif
  char stamp[32];
  std::strftime(stamp, sizeof(stamp), "%Y-%m-%d %H:%M:%S", &tm_buf);
  char line[4600];
  std::snprintf(line, sizeof(line), "%s.%03lld %-5s %s", stamp, static_cast<long long>(ms),
                level_name(level), message);
  write_line(line);
}

} // namespace iws::core
