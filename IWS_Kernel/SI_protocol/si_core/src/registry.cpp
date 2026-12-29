// si_core/src/registry.cpp
// Implementation of the operation Registry, the lazy StandardsProvider, and the arg_* helpers that convert
// JSON/CLI arguments for operation handlers in the SI v4.0.0 kernel.
// Linked to: registry.hpp, standards.hpp (Standards::discover/load), text.hpp (to_lower_ascii); used by
// service.cpp execute, migrate.cpp, and si_operation operation handlers.
#include "si/core/registry.hpp"

#include <stdexcept>

#include "si/core/text.hpp"

namespace si::core {

// Discovers and loads Standards once, then serves the cache. Called by: handlers via ctx.standards->get().
const Standards& StandardsProvider::get() {
    if (!cache_) cache_ = Standards::load(Standards::discover(explicit_root_));
    return *cache_;
}

// Called by: register_* functions in service.cpp, migrate.cpp, and si_operation.
void Registry::add(Operation operation) {
    if (operations_.count(operation.name)) throw std::logic_error("Duplicate operation: " + operation.name);
    std::string name = operation.name;
    operations_.emplace(std::move(name), std::move(operation));
}

// Heterogeneous lookup (std::less<>) avoids building a std::string. Called by: service.cpp execute.
const Operation* Registry::find(std::string_view name) const {
    auto it = operations_.find(name);
    return it == operations_.end() ? nullptr : &it->second;
}

// Pointers in map (name) order. Called by: service.cpp "operations".
std::vector<const Operation*> Registry::list() const {
    std::vector<const Operation*> items;
    for (const auto& [name, operation] : operations_) items.push_back(&operation);
    return items;
}

// Null/missing -> nullopt; strings as-is; bools as "true"/"false"; others dumped. Called by: arg_string, handlers.
std::optional<std::string> arg_optional_string(const Json& args, std::string_view name) {
    const Json* value = args.find(name);
    if (!value || value->is_null()) return std::nullopt;
    if (value->is_string()) return value->as_string();
    if (value->is_bool()) return std::string(value->as_bool() ? "true" : "false");
    return value->dump();
}

// Required variant of arg_optional_string; throws std::invalid_argument("Missing argument") when absent.
std::string arg_string(const Json& args, std::string_view name) {
    auto value = arg_optional_string(args, name);
    if (!value) throw std::invalid_argument("Missing argument: " + std::string(name));
    return *value;
}

// Uses Json::as_int (integers, integral doubles, or decimal strings from the CLI); maps JsonError to invalid_argument.
std::int64_t arg_int(const Json& args, std::string_view name, std::int64_t fallback) {
    const Json* value = args.find(name);
    if (!value || value->is_null()) return fallback;
    try {
        return value->as_int();
    } catch (const JsonError&) {
        throw std::invalid_argument("Argument must be an integer: " + std::string(name));
    }
}

// Accepts JSON bools or case-insensitive true/false, 1/0, yes/no (e.g. "--register true" from the CLI).
bool arg_bool(const Json& args, std::string_view name, bool fallback) {
    const Json* value = args.find(name);
    if (!value || value->is_null()) return fallback;
    if (value->is_bool()) return value->as_bool();
    const std::string text = to_lower_ascii(value->is_string() ? value->as_string() : value->dump());
    if (text == "true" || text == "1" || text == "yes") return true;
    if (text == "false" || text == "0" || text == "no") return false;
    throw std::invalid_argument("Argument must be a boolean: " + std::string(name));
}

}  // namespace si::core
