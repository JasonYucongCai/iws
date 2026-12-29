// si_core/include/si/core/json.hpp
// Minimal ordered JSON value type for the SI v4.0.0 kernel: operation arguments/results, the JSON-lines
// service protocol, reports, and the Standards reference files. Object member order is preserved.
// Linked to: json.cpp (accessors, dump, parser), service.cpp (request parsing/responses), app/main.cpp,
// standards.cpp (loading the Standards JSON files), registry.hpp (Operation handlers), and every si_operation handler.
#pragma once

#include <cstdint>
#include <initializer_list>
#include <stdexcept>
#include <string>
#include <string_view>
#include <utility>
#include <variant>
#include <vector>

namespace si::core {

// Thrown on type mismatches, missing members, and parse errors.
// Used by: Json accessors/parser; caught by registry.cpp arg_int; thrown by classification_from_json.
class JsonError : public std::runtime_error {
public:
    using std::runtime_error::runtime_error;
};

// Ordered JSON value used by the service protocol, reports, and the Standards files.
class Json {
public:
    // Type order matches the variant alternatives below, so type() is the variant index.
    enum class Type { Null, Bool, Integer, Number, String, Array, Object };
    using Array = std::vector<Json>;
    using Object = std::vector<std::pair<std::string, Json>>;

    // Implicit constructors from null, bool, integer types (stored as int64), double, strings, arrays, objects.
    Json() = default;
    Json(std::nullptr_t) {}
    Json(bool value) : value_(value) {}
    Json(int value) : value_(static_cast<std::int64_t>(value)) {}
    Json(long value) : value_(static_cast<std::int64_t>(value)) {}
    Json(long long value) : value_(static_cast<std::int64_t>(value)) {}
    Json(unsigned value) : value_(static_cast<std::int64_t>(value)) {}
    Json(unsigned long value) : value_(static_cast<std::int64_t>(value)) {}
    Json(unsigned long long value) : value_(static_cast<std::int64_t>(value)) {}
    Json(double value) : value_(value) {}
    Json(const char* value) : value_(std::string(value)) {}
    Json(std::string_view value) : value_(std::string(value)) {}
    Json(std::string value) : value_(std::move(value)) {}
    Json(Array value) : value_(std::move(value)) {}
    Json(Object value) : value_(std::move(value)) {}

    // Factories for empty or initialized containers. Used throughout handlers to build responses.
    static Json object() { return Json(Object{}); }
    static Json array() { return Json(Array{}); }
    static Json object(std::initializer_list<std::pair<std::string, Json>> items) {
        return Json(Object(items.begin(), items.end()));
    }

    // Type queries; is_number covers both Integer and Number.
    Type type() const { return static_cast<Type>(value_.index()); }
    bool is_null() const { return type() == Type::Null; }
    bool is_bool() const { return type() == Type::Bool; }
    bool is_number() const { return type() == Type::Integer || type() == Type::Number; }
    bool is_integer() const { return type() == Type::Integer; }
    bool is_string() const { return type() == Type::String; }
    bool is_array() const { return type() == Type::Array; }
    bool is_object() const { return type() == Type::Object; }

    // Typed accessors; throw JsonError on mismatch. as_int also accepts integral doubles and decimal strings
    // (CLI arguments); used by registry.cpp arg_int, standards.cpp, and handlers.
    bool as_bool() const;
    std::int64_t as_int() const;
    double as_number() const;
    const std::string& as_string() const;
    const Array& as_array() const;
    Array& as_array();
    const Object& as_object() const;
    Object& as_object();

    // Object access; operator[] inserts a null member when absent.
    Json& operator[](std::string_view key);
    // Linear member lookup; nullptr when absent or not an object. Used by: registry.cpp arg_*, classification.cpp.
    const Json* find(std::string_view key) const;
    // Throws when the member is absent.
    const Json& at(std::string_view key) const;
    // True when the object has the member.
    bool contains(std::string_view key) const { return find(key) != nullptr; }
    // Appends to an array (a null value becomes an empty array first).
    void push_back(Json value);
    // Element/member count for arrays/objects; 0 for scalars.
    std::size_t size() const;

    // Serializes to JSON text; indent < 0 is compact (service JSON-lines), >= 0 pretty-prints (CLI output).
    // Used by: service.cpp, app/main.cpp, migrate.cpp, tests.
    std::string dump(int indent = -1) const;
    // Parses a complete JSON document (UTF-8 BOM allowed); throws JsonError.
    // Used by: service.cpp (requests), app/main.cpp, standards.cpp (Standards files), tests.
    static Json parse(std::string_view text);

private:
    // Recursive serializer behind dump().
    void dump_to(std::string& out, int indent, int depth) const;
    std::variant<std::monostate, bool, std::int64_t, double, std::string, Array, Object> value_;
};

// Escapes a string's contents for a JSON string literal (no surrounding quotes). Used by: Json::dump_to.
std::string json_escape(std::string_view text);

}  // namespace si::core
