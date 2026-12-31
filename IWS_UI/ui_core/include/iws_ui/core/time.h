#pragma once
#include <cstdint>
#include <string>

namespace iws::core {

// INV formats: local time, "h:mm", medium date, short time.
std::string format_h_mm(int64_t unix_ms);
std::string format_short_time(int64_t unix_ms);
std::string format_medium_date(int64_t unix_ms);
std::string format_date_time(int64_t unix_ms);
int64_t now_unix_ms();

} // namespace iws::core
