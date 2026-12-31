#include "iws_ui/core/settings.h"

#include <fstream>
#include <sstream>

#include "iws_ui/core/strings.h"

namespace iws::core {
namespace {
bool is_secret_key(std::string_view key) {
  const std::string lower = to_lower(key);
  return lower.find("token") != std::string::npos || lower.find("secret") != std::string::npos ||
         lower.find("cookie") != std::string::npos || lower.find("api_key") != std::string::npos ||
         lower.find("password") != std::string::npos;
}
} // namespace

bool Settings::load(const std::filesystem::path& file) {
  file_ = file;
  root_ = json::Value::object();
  std::ifstream in(file, std::ios::binary);
  if (!in) return false;
  std::ostringstream ss;
  ss << in.rdbuf();
  auto parsed = json::parse(ss.str());
  if (!parsed.ok() || !parsed->is_object()) return false;
  root_ = std::move(parsed.value());
  return true;
}

bool Settings::save() const {
  if (file_.empty()) return false;
  std::error_code ec;
  const auto parent = file_.parent_path();
  if (!parent.empty()) std::filesystem::create_directories(parent, ec);
  std::ofstream out(file_, std::ios::binary | std::ios::trunc);
  if (!out) return false;
  out << root_.dump(2) << "\n";
  return static_cast<bool>(out);
}

std::string Settings::get_string(std::string_view key, std::string_view fallback) const {
  const auto* v = root_.find(key);
  if (v && v->is_string()) return v->as_string();
  return std::string(fallback);
}

int64_t Settings::get_int(std::string_view key, int64_t fallback) const {
  const auto* v = root_.find(key);
  if (v && v->is_number()) return v->as_int(fallback);
  return fallback;
}

bool Settings::get_bool(std::string_view key, bool fallback) const {
  const auto* v = root_.find(key);
  if (v && v->is_bool()) return v->as_bool(fallback);
  return fallback;
}

double Settings::get_double(std::string_view key, double fallback) const {
  const auto* v = root_.find(key);
  if (v && v->is_number()) return v->as_double(fallback);
  return fallback;
}

void Settings::set(std::string_view key, json::Value value) {
  if (is_secret_key(key)) return; // TECH 16: secrets never persisted
  root_.set(std::string(key), std::move(value));
}

void Settings::set_string(std::string_view key, std::string value) {
  set(key, json::Value(std::move(value)));
}

void Settings::set_int(std::string_view key, int64_t value) { set(key, json::Value(value)); }

void Settings::set_bool(std::string_view key, bool value) { set(key, json::Value(value)); }

void Settings::set_double(std::string_view key, double value) { set(key, json::Value(value)); }

void Settings::remove(std::string_view key) { root_.erase(key); }

bool Settings::has(std::string_view key) const { return root_.find(key) != nullptr; }

} // namespace iws::core
