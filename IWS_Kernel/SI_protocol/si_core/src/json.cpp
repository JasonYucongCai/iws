// si_core/src/json.cpp
// Implementation of the ordered Json value: typed accessors, object/array mutation, serialization (compact or
// indented), and a strict recursive-descent RFC 8259 parser with UTF-16 surrogate handling.
// Linked to: json.hpp; parse used by service.cpp, app/main.cpp, standards.cpp; dump used by service/main/migrate.
#include "si/core/json.hpp"

#include <charconv>
#include <cmath>
#include <cstdio>

namespace si::core {

// Strict bool accessor. Called by: registry.cpp arg_bool and handlers reading flags.
bool Json::as_bool() const {
    if (!is_bool()) throw JsonError("JSON value is not a boolean");
    return std::get<bool>(value_);
}

// Accepts Integer, integral Number, or a fully decimal String (CLI arguments arrive as strings).
// Called by: registry.cpp arg_int, standards.cpp (EQF levels), handlers.
std::int64_t Json::as_int() const {
    if (type() == Type::Integer) return std::get<std::int64_t>(value_);
    if (type() == Type::Number) {
        const double value = std::get<double>(value_);
        if (std::floor(value) == value) return static_cast<std::int64_t>(value);
    }
    if (type() == Type::String) {
        const std::string& text = std::get<std::string>(value_);
        std::int64_t value = 0;
        const auto [end, ec] = std::from_chars(text.data(), text.data() + text.size(), value);
        if (ec == std::errc() && end == text.data() + text.size()) return value;
    }
    throw JsonError("JSON value is not an integer");
}

// Integer or Number as double; throws JsonError otherwise.
double Json::as_number() const {
    if (type() == Type::Integer) return static_cast<double>(std::get<std::int64_t>(value_));
    if (type() == Type::Number) return std::get<double>(value_);
    throw JsonError("JSON value is not a number");
}

// Strict string accessor. Called by: registry.cpp arg_optional_string, classification.cpp, standards.cpp.
const std::string& Json::as_string() const {
    if (!is_string()) throw JsonError("JSON value is not a string");
    return std::get<std::string>(value_);
}

// Read-only array view; throws JsonError if not an array.
const Json::Array& Json::as_array() const {
    if (!is_array()) throw JsonError("JSON value is not an array");
    return std::get<Array>(value_);
}

// Mutable array view. Called by: push_back, Parser::parse_array.
Json::Array& Json::as_array() {
    if (!is_array()) throw JsonError("JSON value is not an array");
    return std::get<Array>(value_);
}

// Read-only member list; throws JsonError if not an object.
const Json::Object& Json::as_object() const {
    if (!is_object()) throw JsonError("JSON value is not an object");
    return std::get<Object>(value_);
}

// Mutable member list. Called by: operator[], Parser::parse_object.
Json::Object& Json::as_object() {
    if (!is_object()) throw JsonError("JSON value is not an object");
    return std::get<Object>(value_);
}

// Null becomes an empty object; missing keys are appended (preserving insertion order).
Json& Json::operator[](std::string_view key) {
    if (is_null()) value_ = Object{};
    Object& members = as_object();
    for (auto& [name, value] : members) {
        if (name == key) return value;
    }
    members.emplace_back(std::string(key), Json());
    return members.back().second;
}

// Linear scan of members (objects are small). Called by: at, contains, registry.cpp arg_*, classification.cpp.
const Json* Json::find(std::string_view key) const {
    if (!is_object()) return nullptr;
    for (const auto& [name, value] : std::get<Object>(value_)) {
        if (name == key) return &value;
    }
    return nullptr;
}

// find() that throws JsonError naming the missing member. Called by: standards.cpp and handlers.
const Json& Json::at(std::string_view key) const {
    const Json* value = find(key);
    if (!value) throw JsonError("JSON member is missing: " + std::string(key));
    return *value;
}

// Null becomes an empty array before appending.
void Json::push_back(Json value) {
    if (is_null()) value_ = Array{};
    as_array().push_back(std::move(value));
}

// Number of array elements or object members; 0 for scalars.
std::size_t Json::size() const {
    if (is_array()) return std::get<Array>(value_).size();
    if (is_object()) return std::get<Object>(value_).size();
    return 0;
}

// Escapes quotes, backslashes, and control characters (\uXXXX for other < 0x20); UTF-8 passes through.
// Called by: Json::dump_to for strings and object keys.
std::string json_escape(std::string_view text) {
    std::string out;
    out.reserve(text.size() + 2);
    for (unsigned char c : text) {
        switch (c) {
            case '"': out += "\\\""; break;
            case '\\': out += "\\\\"; break;
            case '\n': out += "\\n"; break;
            case '\r': out += "\\r"; break;
            case '\t': out += "\\t"; break;
            case '\b': out += "\\b"; break;
            case '\f': out += "\\f"; break;
            default:
                if (c < 0x20) {
                    char buffer[8];
                    std::snprintf(buffer, sizeof buffer, "\\u%04x", c);
                    out += buffer;
                } else {
                    out += static_cast<char>(c);
                }
        }
    }
    return out;
}

// Recursive writer; non-finite doubles become null, numbers use shortest round-trip to_chars.
// Called by: dump.
void Json::dump_to(std::string& out, int indent, int depth) const {
    // Emits a newline plus indentation when pretty-printing (indent >= 0).
    const auto newline = [&](int level) {
        if (indent < 0) return;
        out += '\n';
        out.append(static_cast<std::size_t>(indent * level), ' ');
    };
    switch (type()) {
        case Type::Null: out += "null"; break;
        case Type::Bool: out += std::get<bool>(value_) ? "true" : "false"; break;
        case Type::Integer: out += std::to_string(std::get<std::int64_t>(value_)); break;
        case Type::Number: {
            const double value = std::get<double>(value_);
            if (!std::isfinite(value)) {
                out += "null";
            } else {
                char buffer[32];
                const auto [end, ec] = std::to_chars(buffer, buffer + sizeof buffer, value);
                out.append(buffer, ec == std::errc() ? end : buffer);
            }
            break;
        }
        case Type::String:
            out += '"';
            out += json_escape(std::get<std::string>(value_));
            out += '"';
            break;
        case Type::Array: {
            const Array& items = std::get<Array>(value_);
            out += '[';
            for (std::size_t i = 0; i < items.size(); ++i) {
                if (i) out += ',';
                newline(depth + 1);
                items[i].dump_to(out, indent, depth + 1);
            }
            if (!items.empty()) newline(depth);
            out += ']';
            break;
        }
        case Type::Object: {
            const Object& members = std::get<Object>(value_);
            out += '{';
            for (std::size_t i = 0; i < members.size(); ++i) {
                if (i) out += ',';
                newline(depth + 1);
                out += '"';
                out += json_escape(members[i].first);
                out += indent < 0 ? "\":" : "\": ";
                members[i].second.dump_to(out, indent, depth + 1);
            }
            if (!members.empty()) newline(depth);
            out += '}';
            break;
        }
    }
}

// Public serializer. Called by: service.cpp (compact JSON-lines responses), app/main.cpp (dump(2)), migrate.cpp.
std::string Json::dump(int indent) const {
    std::string out;
    dump_to(out, indent, 0);
    return out;
}

namespace {

// Strict recursive-descent JSON parser over a UTF-8 string_view; depth-limited to 512. Used by: Json::parse.
class Parser {
public:
    explicit Parser(std::string_view text) : text_(text) {}

    // Skips an optional UTF-8 BOM, parses one value, and rejects trailing content.
    Json parse_document() {
        if (text_.size() >= 3 && text_.substr(0, 3) == "\xEF\xBB\xBF") pos_ = 3;
        Json value = parse_value(0);
        skip_space();
        if (pos_ != text_.size()) error("trailing characters");
        return value;
    }

private:
    // Throws JsonError with the current byte offset.
    [[noreturn]] void error(std::string_view message) const {
        throw JsonError("JSON parse error at byte " + std::to_string(pos_) + ": " + std::string(message));
    }

    // Advances past JSON whitespace (space, tab, LF, CR).
    void skip_space() {
        while (pos_ < text_.size() &&
               (text_[pos_] == ' ' || text_[pos_] == '\t' || text_[pos_] == '\n' || text_[pos_] == '\r')) {
            ++pos_;
        }
    }

    // Consumes token if it appears at the current position.
    bool consume(std::string_view token) {
        if (text_.substr(pos_, token.size()) == token) {
            pos_ += token.size();
            return true;
        }
        return false;
    }

    // Dispatches on the next character to the object/array/string/literal/number parsers.
    Json parse_value(int depth) {
        if (depth > 512) error("nesting too deep");
        skip_space();
        if (pos_ >= text_.size()) error("unexpected end of input");
        const char c = text_[pos_];
        if (c == '{') return parse_object(depth);
        if (c == '[') return parse_array(depth);
        if (c == '"') return Json(parse_string());
        if (consume("null")) return Json();
        if (consume("true")) return Json(true);
        if (consume("false")) return Json(false);
        if (c == '-' || (c >= '0' && c <= '9')) return parse_number();
        error("unexpected character");
    }

    // Parses {"key": value, ...} preserving member order (duplicates are kept as-is).
    Json parse_object(int depth) {
        ++pos_;
        Json result = Json::object();
        skip_space();
        if (consume("}")) return result;
        while (true) {
            skip_space();
            if (pos_ >= text_.size() || text_[pos_] != '"') error("expected object key");
            std::string key = parse_string();
            skip_space();
            if (!consume(":")) error("expected ':'");
            result.as_object().emplace_back(std::move(key), parse_value(depth + 1));
            skip_space();
            if (consume("}")) return result;
            if (!consume(",")) error("expected ',' or '}'");
        }
    }

    // Parses [value, ...].
    Json parse_array(int depth) {
        ++pos_;
        Json result = Json::array();
        skip_space();
        if (consume("]")) return result;
        while (true) {
            result.as_array().push_back(parse_value(depth + 1));
            skip_space();
            if (consume("]")) return result;
            if (!consume(",")) error("expected ',' or ']'");
        }
    }

    // Reads four hex digits of a \u escape. Used by: parse_string.
    unsigned read_hex4() {
        if (pos_ + 4 > text_.size()) error("truncated unicode escape");
        unsigned value = 0;
        for (int i = 0; i < 4; ++i) {
            const char c = text_[pos_++];
            value <<= 4;
            if (c >= '0' && c <= '9') value |= static_cast<unsigned>(c - '0');
            else if (c >= 'a' && c <= 'f') value |= static_cast<unsigned>(c - 'a' + 10);
            else if (c >= 'A' && c <= 'F') value |= static_cast<unsigned>(c - 'A' + 10);
            else error("invalid unicode escape");
        }
        return value;
    }

    // Encodes a Unicode code point as UTF-8. Used by: parse_string.
    static void append_utf8(std::string& out, unsigned cp) {
        if (cp < 0x80) {
            out += static_cast<char>(cp);
        } else if (cp < 0x800) {
            out += static_cast<char>(0xC0 | (cp >> 6));
            out += static_cast<char>(0x80 | (cp & 0x3F));
        } else if (cp < 0x10000) {
            out += static_cast<char>(0xE0 | (cp >> 12));
            out += static_cast<char>(0x80 | ((cp >> 6) & 0x3F));
            out += static_cast<char>(0x80 | (cp & 0x3F));
        } else {
            out += static_cast<char>(0xF0 | (cp >> 18));
            out += static_cast<char>(0x80 | ((cp >> 12) & 0x3F));
            out += static_cast<char>(0x80 | ((cp >> 6) & 0x3F));
            out += static_cast<char>(0x80 | (cp & 0x3F));
        }
    }

    // Decodes a quoted string: standard escapes, \u with surrogate pairs; raw control characters are rejected.
    std::string parse_string() {
        ++pos_;
        std::string out;
        while (true) {
            if (pos_ >= text_.size()) error("unterminated string");
            const char c = text_[pos_++];
            if (c == '"') return out;
            if (static_cast<unsigned char>(c) < 0x20) error("control character in string");
            if (c != '\\') {
                out += c;
                continue;
            }
            if (pos_ >= text_.size()) error("unterminated escape");
            const char e = text_[pos_++];
            switch (e) {
                case '"': out += '"'; break;
                case '\\': out += '\\'; break;
                case '/': out += '/'; break;
                case 'b': out += '\b'; break;
                case 'f': out += '\f'; break;
                case 'n': out += '\n'; break;
                case 'r': out += '\r'; break;
                case 't': out += '\t'; break;
                case 'u': {
                    unsigned cp = read_hex4();
                    if (cp >= 0xD800 && cp <= 0xDBFF) {
                        if (!consume("\\u")) error("unpaired surrogate");
                        const unsigned low = read_hex4();
                        if (low < 0xDC00 || low > 0xDFFF) error("invalid low surrogate");
                        cp = 0x10000 + ((cp - 0xD800) << 10) + (low - 0xDC00);
                    } else if (cp >= 0xDC00 && cp <= 0xDFFF) {
                        error("unpaired surrogate");
                    }
                    append_utf8(out, cp);
                    break;
                }
                default: error("invalid escape");
            }
        }
    }

    // Scans number characters; plain integers become Integer (int64), otherwise Number (double).
    Json parse_number() {
        const std::size_t start = pos_;
        if (text_[pos_] == '-') ++pos_;
        bool is_float = false;
        while (pos_ < text_.size()) {
            const char c = text_[pos_];
            if (c >= '0' && c <= '9') {
                ++pos_;
            } else if (c == '.' || c == 'e' || c == 'E' || c == '+' || c == '-') {
                is_float = true;
                ++pos_;
            } else {
                break;
            }
        }
        const char* first = text_.data() + start;
        const char* last = text_.data() + pos_;
        if (!is_float) {
            std::int64_t value = 0;
            const auto [end, ec] = std::from_chars(first, last, value);
            if (ec == std::errc() && end == last) return Json(value);
        }
        double value = 0;
        const auto [end, ec] = std::from_chars(first, last, value);
        if (ec != std::errc() || end != last) error("invalid number");
        return Json(value);
    }

    std::string_view text_;
    std::size_t pos_ = 0;
};

}  // namespace

// Entry point for parsing. Called by: service.cpp (JSON-lines requests), app/main.cpp, standards.cpp, tests.
Json Json::parse(std::string_view text) { return Parser(text).parse_document(); }

}  // namespace si::core
