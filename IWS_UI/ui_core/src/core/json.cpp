#include "iws_ui/core/json.h"

#include <cerrno>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <limits>

namespace iws::core::json {
namespace {

constexpr int kMaxDepth = 128;
const std::string kEmptyString;

bool valid_utf8(std::string_view s) {
  size_t i = 0;
  while (i < s.size()) {
    const unsigned char c = static_cast<unsigned char>(s[i]);
    if (c < 0x80) {
      ++i;
      continue;
    }
    size_t extra = 0;
    unsigned char lo = 0x80;
    unsigned char hi = 0xBF;
    if ((c & 0xE0) == 0xC0) {
      extra = 1;
      if (c < 0xC2) return false;
    } else if ((c & 0xF0) == 0xE0) {
      extra = 2;
      lo = c == 0xE0 ? 0xA0 : 0x80;
      hi = c == 0xED ? 0x9F : 0xBF;
    } else if ((c & 0xF8) == 0xF0) {
      extra = 3;
      lo = c == 0xF0 ? 0x90 : 0x80;
      hi = c == 0xF4 ? 0x8F : 0xBF;
    } else {
      return false;
    }
    if (i + extra >= s.size()) return false;
    const unsigned char c1 = static_cast<unsigned char>(s[i + 1]);
    if (c1 < lo || c1 > hi) return false;
    for (size_t k = 2; k <= extra; ++k) {
      const unsigned char ck = static_cast<unsigned char>(s[i + k]);
      if (ck < 0x80 || ck > 0xBF) return false;
    }
    i += extra + 1;
  }
  return true;
}

void append_utf8(std::string& out, uint32_t cp) {
  if (cp < 0x80) {
    out.push_back(static_cast<char>(cp));
  } else if (cp < 0x800) {
    out.push_back(static_cast<char>(0xC0 | (cp >> 6)));
    out.push_back(static_cast<char>(0x80 | (cp & 0x3F)));
  } else if (cp < 0x10000) {
    out.push_back(static_cast<char>(0xE0 | (cp >> 12)));
    out.push_back(static_cast<char>(0x80 | ((cp >> 6) & 0x3F)));
    out.push_back(static_cast<char>(0x80 | (cp & 0x3F)));
  } else {
    out.push_back(static_cast<char>(0xF0 | (cp >> 18)));
    out.push_back(static_cast<char>(0x80 | ((cp >> 12) & 0x3F)));
    out.push_back(static_cast<char>(0x80 | ((cp >> 6) & 0x3F)));
    out.push_back(static_cast<char>(0x80 | (cp & 0x3F)));
  }
}

class Parser {
 public:
  explicit Parser(std::string_view text) : text_(text) {}

  bool parse(Value& out) {
    skip_ws();
    if (!parse_value(out, 0)) return false;
    skip_ws();
    if (pos_ != text_.size()) return fail("trailing characters after JSON value");
    return true;
  }

  const std::string& error() const { return error_; }
  size_t offset() const { return error_offset_; }

 private:
  bool fail(const char* message) {
    if (error_.empty()) {
      error_ = message;
      error_offset_ = pos_;
    }
    return false;
  }

  void skip_ws() {
    while (pos_ < text_.size()) {
      const char c = text_[pos_];
      if (c == ' ' || c == '\t' || c == '\n' || c == '\r') {
        ++pos_;
      } else {
        break;
      }
    }
  }

  bool parse_value(Value& out, int depth) {
    if (depth > kMaxDepth) return fail("maximum nesting depth exceeded");
    if (pos_ >= text_.size()) return fail("unexpected end of input");
    const char c = text_[pos_];
    switch (c) {
      case '{': return parse_object(out, depth);
      case '[': return parse_array(out, depth);
      case '"': {
        std::string s;
        if (!parse_string(s)) return false;
        out = Value(std::move(s));
        return true;
      }
      case 't': return parse_literal("true", Value(true), out);
      case 'f': return parse_literal("false", Value(false), out);
      case 'n': return parse_literal("null", Value(nullptr), out);
      default:
        if (c == '-' || (c >= '0' && c <= '9')) return parse_number(out);
        return fail("unexpected character");
    }
  }

  bool parse_literal(const char* literal, Value value, Value& out) {
    const size_t len = std::strlen(literal);
    if (text_.substr(pos_, len) != literal) return fail("invalid literal");
    pos_ += len;
    out = std::move(value);
    return true;
  }

  bool parse_object(Value& out, int depth) {
    ++pos_; // '{'
    Value::Object obj;
    skip_ws();
    if (pos_ < text_.size() && text_[pos_] == '}') {
      ++pos_;
      out = Value(std::move(obj));
      return true;
    }
    while (true) {
      skip_ws();
      if (pos_ >= text_.size() || text_[pos_] != '"') return fail("expected object key");
      std::string key;
      if (!parse_string(key)) return false;
      skip_ws();
      if (pos_ >= text_.size() || text_[pos_] != ':') return fail("expected ':' after key");
      ++pos_;
      skip_ws();
      Value value;
      if (!parse_value(value, depth + 1)) return false;
      bool replaced = false;
      for (auto& member : obj) { // duplicate keys: last wins, keep original position
        if (member.first == key) {
          member.second = std::move(value);
          replaced = true;
          break;
        }
      }
      if (!replaced) obj.emplace_back(std::move(key), std::move(value));
      skip_ws();
      if (pos_ >= text_.size()) return fail("unterminated object");
      if (text_[pos_] == ',') {
        ++pos_;
        continue;
      }
      if (text_[pos_] == '}') {
        ++pos_;
        out = Value(std::move(obj));
        return true;
      }
      return fail("expected ',' or '}'");
    }
  }

  bool parse_array(Value& out, int depth) {
    ++pos_; // '['
    Value::Array arr;
    skip_ws();
    if (pos_ < text_.size() && text_[pos_] == ']') {
      ++pos_;
      out = Value(std::move(arr));
      return true;
    }
    while (true) {
      skip_ws();
      Value value;
      if (!parse_value(value, depth + 1)) return false;
      arr.push_back(std::move(value));
      skip_ws();
      if (pos_ >= text_.size()) return fail("unterminated array");
      if (text_[pos_] == ',') {
        ++pos_;
        continue;
      }
      if (text_[pos_] == ']') {
        ++pos_;
        out = Value(std::move(arr));
        return true;
      }
      return fail("expected ',' or ']'");
    }
  }

  bool parse_hex4(uint32_t& out) {
    if (pos_ + 4 > text_.size()) return fail("incomplete \\u escape");
    uint32_t v = 0;
    for (int i = 0; i < 4; ++i) {
      const char c = text_[pos_ + static_cast<size_t>(i)];
      v <<= 4;
      if (c >= '0' && c <= '9') {
        v |= static_cast<uint32_t>(c - '0');
      } else if (c >= 'a' && c <= 'f') {
        v |= static_cast<uint32_t>(c - 'a' + 10);
      } else if (c >= 'A' && c <= 'F') {
        v |= static_cast<uint32_t>(c - 'A' + 10);
      } else {
        return fail("invalid hex digit in \\u escape");
      }
    }
    pos_ += 4;
    out = v;
    return true;
  }

  bool parse_string(std::string& out) {
    ++pos_; // opening quote
    out.clear();
    while (true) {
      if (pos_ >= text_.size()) return fail("unterminated string");
      const unsigned char c = static_cast<unsigned char>(text_[pos_]);
      if (c == '"') {
        ++pos_;
        return true;
      }
      if (c < 0x20) return fail("unescaped control character in string");
      if (c == '\\') {
        ++pos_;
        if (pos_ >= text_.size()) return fail("unterminated escape");
        const char esc = text_[pos_++];
        switch (esc) {
          case '"': out.push_back('"'); break;
          case '\\': out.push_back('\\'); break;
          case '/': out.push_back('/'); break;
          case 'b': out.push_back('\b'); break;
          case 'f': out.push_back('\f'); break;
          case 'n': out.push_back('\n'); break;
          case 'r': out.push_back('\r'); break;
          case 't': out.push_back('\t'); break;
          case 'u': {
            uint32_t cp = 0;
            if (!parse_hex4(cp)) return false;
            if (cp >= 0xD800 && cp <= 0xDBFF) {
              if (pos_ + 1 < text_.size() && text_[pos_] == '\\' && text_[pos_ + 1] == 'u') {
                pos_ += 2;
                uint32_t low = 0;
                if (!parse_hex4(low)) return false;
                if (low < 0xDC00 || low > 0xDFFF) return fail("invalid low surrogate");
                cp = 0x10000 + ((cp - 0xD800) << 10) + (low - 0xDC00);
              } else {
                return fail("lone high surrogate");
              }
            } else if (cp >= 0xDC00 && cp <= 0xDFFF) {
              return fail("lone low surrogate");
            }
            append_utf8(out, cp);
            break;
          }
          default: return fail("invalid escape sequence");
        }
        continue;
      }
      // Raw UTF-8 byte sequence
      const size_t start = pos_;
      if (c < 0x80) {
        out.push_back(static_cast<char>(c));
        ++pos_;
      } else {
        size_t extra = 0;
        if ((c & 0xE0) == 0xC0) extra = 1;
        else if ((c & 0xF0) == 0xE0) extra = 2;
        else if ((c & 0xF8) == 0xF0) extra = 3;
        else return fail("invalid UTF-8 in string");
        if (pos_ + extra >= text_.size()) return fail("truncated UTF-8 in string");
        const std::string_view seq = text_.substr(pos_, extra + 1);
        if (!valid_utf8(seq)) return fail("invalid UTF-8 in string");
        out.append(seq.data(), seq.size());
        pos_ = start + extra + 1;
      }
    }
  }

  bool parse_number(Value& out) {
    const size_t start = pos_;
    if (text_[pos_] == '-') ++pos_;
    if (pos_ >= text_.size()) return fail("invalid number");
    if (text_[pos_] == '0') {
      ++pos_;
      if (pos_ < text_.size() && text_[pos_] >= '0' && text_[pos_] <= '9') {
        return fail("leading zero in number");
      }
    } else if (text_[pos_] >= '1' && text_[pos_] <= '9') {
      while (pos_ < text_.size() && text_[pos_] >= '0' && text_[pos_] <= '9') ++pos_;
    } else {
      return fail("invalid number");
    }
    bool is_float = false;
    if (pos_ < text_.size() && text_[pos_] == '.') {
      is_float = true;
      ++pos_;
      if (pos_ >= text_.size() || text_[pos_] < '0' || text_[pos_] > '9') {
        return fail("invalid fraction");
      }
      while (pos_ < text_.size() && text_[pos_] >= '0' && text_[pos_] <= '9') ++pos_;
    }
    if (pos_ < text_.size() && (text_[pos_] == 'e' || text_[pos_] == 'E')) {
      is_float = true;
      ++pos_;
      if (pos_ < text_.size() && (text_[pos_] == '+' || text_[pos_] == '-')) ++pos_;
      if (pos_ >= text_.size() || text_[pos_] < '0' || text_[pos_] > '9') {
        return fail("invalid exponent");
      }
      while (pos_ < text_.size() && text_[pos_] >= '0' && text_[pos_] <= '9') ++pos_;
    }
    const std::string token(text_.substr(start, pos_ - start));
    if (!is_float) {
      errno = 0;
      char* end = nullptr;
      const long long v = std::strtoll(token.c_str(), &end, 10);
      if (errno == 0 && end && *end == '\0') {
        out = Value(static_cast<int64_t>(v));
        return true;
      }
    }
    char* end = nullptr;
    const double d = std::strtod(token.c_str(), &end);
    if (!end || *end != '\0' || std::isnan(d) || std::isinf(d)) return fail("number out of range");
    out = Value(d);
    return true;
  }

  std::string_view text_;
  size_t pos_ = 0;
  std::string error_;
  size_t error_offset_ = 0;
};

void dump_string(std::string& out, std::string_view s) {
  out.push_back('"');
  for (const char ch : s) {
    const unsigned char c = static_cast<unsigned char>(ch);
    switch (c) {
      case '"': out += "\\\""; break;
      case '\\': out += "\\\\"; break;
      case '\b': out += "\\b"; break;
      case '\f': out += "\\f"; break;
      case '\n': out += "\\n"; break;
      case '\r': out += "\\r"; break;
      case '\t': out += "\\t"; break;
      default:
        if (c < 0x20) {
          char buf[8];
          std::snprintf(buf, sizeof(buf), "\\u%04x", static_cast<unsigned>(c));
          out += buf;
        } else {
          out.push_back(ch);
        }
        break;
    }
  }
  out.push_back('"');
}

void dump_value(std::string& out, const Value& v, int indent, int level) {
  auto newline = [&](int lvl) {
    if (indent < 0) return;
    out.push_back('\n');
    out.append(static_cast<size_t>(indent * lvl), ' ');
  };
  switch (v.type()) {
    case Value::Type::Null: out += "null"; break;
    case Value::Type::Bool: out += v.as_bool() ? "true" : "false"; break;
    case Value::Type::Int: out += std::to_string(v.as_int()); break;
    case Value::Type::Double: {
      char buf[32];
      std::snprintf(buf, sizeof(buf), "%.17g", v.as_double());
      out += buf;
      break;
    }
    case Value::Type::String: dump_string(out, v.as_string()); break;
    case Value::Type::Array: {
      const auto& items = v.items();
      if (items.empty()) {
        out += "[]";
        break;
      }
      out.push_back('[');
      for (size_t i = 0; i < items.size(); ++i) {
        if (i) out.push_back(',');
        newline(level + 1);
        dump_value(out, items[i], indent, level + 1);
      }
      newline(level);
      out.push_back(']');
      break;
    }
    case Value::Type::Object: {
      const auto& members = v.members();
      if (members.empty()) {
        out += "{}";
        break;
      }
      out.push_back('{');
      for (size_t i = 0; i < members.size(); ++i) {
        if (i) out.push_back(',');
        newline(level + 1);
        dump_string(out, members[i].first);
        out.push_back(':');
        if (indent >= 0) out.push_back(' ');
        dump_value(out, members[i].second, indent, level + 1);
      }
      newline(level);
      out.push_back('}');
      break;
    }
  }
}

} // namespace

Value::Type Value::type() const noexcept {
  switch (data_.index()) {
    case 0: return Type::Null;
    case 1: return Type::Bool;
    case 2: return Type::Int;
    case 3: return Type::Double;
    case 4: return Type::String;
    case 5: return Type::Array;
    default: return Type::Object;
  }
}

bool Value::as_bool(bool fallback) const noexcept {
  if (is_bool()) return std::get<1>(data_);
  return fallback;
}

int64_t Value::as_int(int64_t fallback) const noexcept {
  if (is_int()) return std::get<2>(data_);
  if (is_double()) return static_cast<int64_t>(std::get<3>(data_));
  return fallback;
}

double Value::as_double(double fallback) const noexcept {
  if (is_double()) return std::get<3>(data_);
  if (is_int()) return static_cast<double>(std::get<2>(data_));
  return fallback;
}

const std::string& Value::as_string() const noexcept {
  if (is_string()) return std::get<4>(data_);
  return kEmptyString;
}

void Value::push_back(Value value) {
  if (!is_array()) return;
  std::get<5>(data_).push_back(std::move(value));
}

std::size_t Value::size() const noexcept {
  if (is_array()) return std::get<5>(data_).size();
  if (is_object()) return std::get<6>(data_).size();
  return 0;
}

Value& Value::at(std::size_t index) {
  static Value null_value;
  if (!is_array()) return null_value;
  auto& arr = std::get<5>(data_);
  if (index >= arr.size()) return null_value;
  return arr[index];
}

const Value& Value::at(std::size_t index) const {
  static const Value null_value;
  if (!is_array()) return null_value;
  const auto& arr = std::get<5>(data_);
  if (index >= arr.size()) return null_value;
  return arr[index];
}

const Value::Array& Value::items() const noexcept {
  static const Array empty;
  if (!is_array()) return empty;
  return std::get<5>(data_);
}

Value::Array& Value::items() noexcept {
  static Array empty;
  if (!is_array()) return empty;
  return std::get<5>(data_);
}

Value& Value::set(std::string key, Value value) {
  if (!is_object()) data_ = Object{};
  auto& obj = std::get<6>(data_);
  for (auto& member : obj) {
    if (member.first == key) {
      member.second = std::move(value);
      return member.second;
    }
  }
  obj.emplace_back(std::move(key), std::move(value));
  return obj.back().second;
}

bool Value::erase(std::string_view key) {
  if (!is_object()) return false;
  auto& obj = std::get<6>(data_);
  for (auto it = obj.begin(); it != obj.end(); ++it) {
    if (it->first == key) {
      obj.erase(it);
      return true;
    }
  }
  return false;
}

const Value* Value::find(std::string_view key) const noexcept {
  if (!is_object()) return nullptr;
  const auto& obj = std::get<6>(data_);
  for (const auto& member : obj) {
    if (member.first == key) return &member.second;
  }
  return nullptr;
}

Value* Value::find(std::string_view key) noexcept {
  if (!is_object()) return nullptr;
  auto& obj = std::get<6>(data_);
  for (auto& member : obj) {
    if (member.first == key) return &member.second;
  }
  return nullptr;
}

const Value::Object& Value::members() const noexcept {
  static const Object empty;
  if (!is_object()) return empty;
  return std::get<6>(data_);
}

Value::Object& Value::members() noexcept {
  static Object empty;
  if (!is_object()) return empty;
  return std::get<6>(data_);
}

std::string Value::dump(int indent) const {
  std::string out;
  dump_value(out, *this, indent, 0);
  return out;
}

std::string dump(const Value& value, int indent) { return value.dump(indent); }

Result<Value> parse(std::string_view text) {
  Parser parser(text);
  Value value;
  if (!parser.parse(value)) {
    return Error{"JSON_PARSE_ERROR", parser.error() + " at offset " + std::to_string(parser.offset()), 0};
  }
  return value;
}

Result<std::string> get_string(const Value& obj, std::string_view key) {
  const Value* v = obj.find(key);
  if (!v || !v->is_string()) return Error{"JSON_INVALID", "missing string: " + std::string(key), 0};
  return v->as_string();
}

Result<bool> get_bool(const Value& obj, std::string_view key) {
  const Value* v = obj.find(key);
  if (!v || !v->is_bool()) return Error{"JSON_INVALID", "missing bool: " + std::string(key), 0};
  return v->as_bool();
}

Result<int64_t> get_int(const Value& obj, std::string_view key) {
  const Value* v = obj.find(key);
  if (!v || !v->is_int()) return Error{"JSON_INVALID", "missing integer: " + std::string(key), 0};
  return v->as_int();
}

Result<double> get_double(const Value& obj, std::string_view key) {
  const Value* v = obj.find(key);
  if (!v || !v->is_number()) return Error{"JSON_INVALID", "missing number: " + std::string(key), 0};
  return v->as_double();
}

const Value* opt_member(const Value& obj, std::string_view key) { return obj.find(key); }

} // namespace iws::core::json
