#pragma once
#include <string>

namespace iws::core {

enum class LogLevel { Debug = 0, Info = 1, Warn = 2, Error = 3 };

// Log file path (e.g. <pref>/logs/iws_ui.log). Thread-safe, 2 x 4 MiB rotation (TECH 6.5).
void log_init(const std::string& file_path, LogLevel level);
void log_shutdown();
void log_set_level(LogLevel level);
LogLevel log_level();
bool log_is_enabled(LogLevel level);
void log_write(LogLevel level, const char* fmt, ...);

} // namespace iws::core

#define IWS_LOG_DEBUG(...) ::iws::core::log_write(::iws::core::LogLevel::Debug, __VA_ARGS__)
#define IWS_LOG_INFO(...) ::iws::core::log_write(::iws::core::LogLevel::Info, __VA_ARGS__)
#define IWS_LOG_WARN(...) ::iws::core::log_write(::iws::core::LogLevel::Warn, __VA_ARGS__)
#define IWS_LOG_ERROR(...) ::iws::core::log_write(::iws::core::LogLevel::Error, __VA_ARGS__)
