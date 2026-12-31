#pragma once
#include <cstdint>
#include <string>
#include <string_view>
#include <utility>
#include <variant>
#include <vector>

#include "iws_ui/core/result.h"

namespace iws::core::json {

// In-house JSON DOM (TECH 8.3). Object members keep insertion order.
class Value {
 public:
  using Array = std::vector<Value>;
  using Object = std::vector<std::pair<std::string, Value>>;

  enum class Type { Null, Bool, Int, Double, String, Array, Object };

  Value() : data_(nullptr) {}
  Value(std::nullptr_t) : data_(nullptr) {}
  Value(bool b) : data_(b) {}
  Value(int i) : data_(static_cast<int64_t>(i)) {}
  Value(int64_t i) : data_(i) {}
  Value(double d) : data_(d) {}
  Value(const char* s) : data_(std::string(s)) {}
  Value(std::string s) : data_(std::move(s)) {}
  Value(Array a) : data_(std::move(a)) {}
  Value(Object o) : data_(std::move(o)) {}

  static Value array() { return Value(Array{}); }
  static Value object() { return Value(Object{}); }
  static Value string(std::string s) { return Value(std::move(s)); }

  Type type() const noexcept;
  bool is_null() const noexcept { return type() == Type::Null; }
  bool is_bool() const noexcept { return type() == Type::Bool; }
  bool is_int() const noexcept { return type() == Type::Int; }
  bool is_double() const noexcept { return type() == Type::Double; }
  bool is_number() const noexcept { return is_int() || is_double(); }
  bool is_string() const noexcept { return type() == Type::String; }
  bool is_array() const noexcept { return type() == Type::Array; }
  bool is_object() const noexcept { return type() == Type::Object; }

  bool as_bool(bool fallback = false) const noexcept;
  int64_t as_int(int64_t fallback = 0) const noexcept;
  double as_double(double fallback = 0.0) const noexcept;
  const std::string& as_string() const noexcept;

  // Array access
  void push_back(Value value);
  std::size_t size() const noexcept;
  Value& at(std::size_t index);
  const Value& at(std::size_t index) const;
  const Array& items() const noexcept;
  Array& items() noexcept;

  // Object access
  Value& set(std::string key, Value value);
  bool erase(std::string_view key);
  const Value* find(std::string_view key) const noexcept;
  Value* find(std::string_view key) noexcept;
  bool contains(std::string_view key) const noexcept { return find(key) != nullptr; }
  const Object& members() const noexcept;
  Object& members() noexcept;

  std::string dump(int indent = -1) const;

 private:
  std::variant<std::nullptr_t, bool, int64_t, double, std::string, Array, Object> data_;
};

// Strict RFC 8259 parser: UTF-8, \uXXXX + surrogate pairs, max depth 128.
Result<Value> parse(std::string_view text);
std::string dump(const Value& value, int indent = -1);

// Typed getters returning Result.
Result<std::string> get_string(const Value& obj, std::string_view key);
Result<bool> get_bool(const Value& obj, std::string_view key);
Result<int64_t> get_int(const Value& obj, std::string_view key);
Result<double> get_double(const Value& obj, std::string_view key);
const Value* opt_member(const Value& obj, std::string_view key);

} // namespace iws::core::json
