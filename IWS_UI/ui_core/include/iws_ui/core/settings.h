#pragma once
#include <cstdint>
#include <filesystem>
#include <string>
#include <string_view>

#include "iws_ui/core/json.h"

namespace iws::core {

// Flat key/value settings persisted as JSON (TECH 6.6). Never stores secrets.
class Settings {
 public:
  bool load(const std::filesystem::path& file);
  bool save() const;

  std::string get_string(std::string_view key, std::string_view fallback = "") const;
  int64_t get_int(std::string_view key, int64_t fallback = 0) const;
  bool get_bool(std::string_view key, bool fallback = false) const;
  double get_double(std::string_view key, double fallback = 0.0) const;

  void set(std::string_view key, json::Value value);
  void set_string(std::string_view key, std::string value);
  void set_int(std::string_view key, int64_t value);
  void set_bool(std::string_view key, bool value);
  void set_double(std::string_view key, double value);
  void remove(std::string_view key);
  bool has(std::string_view key) const;

  const json::Value& root() const { return root_; }
  const std::filesystem::path& file() const { return file_; }

 private:
  json::Value root_ = json::Value::object();
  std::filesystem::path file_;
};

} // namespace iws::core
