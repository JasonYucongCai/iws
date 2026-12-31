#include "iws_ui/core/time.h"

#include <chrono>
#include <cstdio>
#include <ctime>

namespace iws::core {
namespace {

std::tm to_local(int64_t unix_ms) {
  const std::time_t seconds = static_cast<std::time_t>(unix_ms / 1000);
  std::tm tm_buf{};
#if defined(_WIN32)
  localtime_s(&tm_buf, &seconds);
#else
  localtime_r(&seconds, &tm_buf);
#endif
  return tm_buf;
}

std::string format(const std::tm& tm, const char* fmt) {
  char buf[64];
  const size_t n = std::strftime(buf, sizeof(buf), fmt, &tm);
  return std::string(buf, n);
}

} // namespace

std::string format_h_mm(int64_t unix_ms) {
  std::tm tm = to_local(unix_ms);
  char buf[32];
  int hour = tm.tm_hour % 12;
  if (hour == 0) hour = 12;
  const char* suffix = tm.tm_hour < 12 ? "AM" : "PM";
  std::snprintf(buf, sizeof(buf), "%d:%02d %s", hour, tm.tm_min, suffix);
  return buf;
}

std::string format_short_time(int64_t unix_ms) { return format(to_local(unix_ms), "%H:%M"); }

std::string format_medium_date(int64_t unix_ms) {
  std::tm tm = to_local(unix_ms);
  char buf[64];
  int hour = tm.tm_hour % 12;
  if (hour == 0) hour = 12;
  const char* suffix = tm.tm_hour < 12 ? "AM" : "PM";
  std::snprintf(buf, sizeof(buf), "%s %d, %d, %d:%02d %s", format(tm, "%b").c_str(), tm.tm_mday,
                tm.tm_year + 1900, hour, tm.tm_min, suffix);
  return buf;
}

std::string format_date_time(int64_t unix_ms) {
  return format_medium_date(unix_ms) + " " + format_short_time(unix_ms);
}

int64_t now_unix_ms() {
  return std::chrono::duration_cast<std::chrono::milliseconds>(
             std::chrono::system_clock::now().time_since_epoch())
      .count();
}

} // namespace iws::core
