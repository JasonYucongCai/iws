// si_operation/src/operations.cpp
// si_operation entry point: defines the shared detail helpers declared in operation_common.hpp and register_all.
// Linked to: operations.hpp, read_operations.cpp, write_operations.cpp, verify_operation.cpp; register_all is called by si_core/app/main.cpp.
#include "si/operation/operations.hpp"

#include <stdexcept>

#include "operation_common.hpp"
#include "si/core/protocol.hpp"
#include "si/core/text.hpp"

namespace si::operation {

namespace detail {

// ctx.db is set by si_core service execution for operations with needs_database; throws otherwise.
// Called by: handlers in read_operations.cpp, write_operations.cpp, verify_operation.cpp.
si::core::Database& database(si::core::OperationContext& ctx) {
    if (!ctx.db) throw std::logic_error("Operation needs an open corpus");
    return *ctx.db;
}

// Normalises each comma-separated item with si::core::normalize_section_column; empty selects all section_specs.
// Called by: the `get` operation.
std::vector<std::string> section_list(const si::core::Json& args, std::string_view name) {
    std::vector<std::string> columns;
    const auto value = si::core::arg_optional_string(args, name);
    if (!value || si::core::trim(*value).empty()) {
        for (const auto& spec : si::core::section_specs()) columns.emplace_back(spec.column);
        return columns;
    }
    std::string_view rest = *value;
    while (!rest.empty()) {
        const auto comma = rest.find(',');
        const std::string_view item = si::core::trim(rest.substr(0, comma));
        rest = comma == std::string_view::npos ? std::string_view() : rest.substr(comma + 1);
        if (item.empty()) continue;
        const auto column = si::core::normalize_section_column(item);
        if (!column) throw std::invalid_argument("Unknown section: " + std::string(item));
        columns.push_back(*column);
    }
    return columns;
}

// Called by: read/write operation handlers that return string lists (warnings, extracted files).
si::core::Json string_array(const std::vector<std::string>& items) {
    si::core::Json array = si::core::Json::array();
    for (const auto& item : items) array.push_back(item);
    return array;
}

}  // namespace detail

// Registers read, write, and verify operations. Called by: si_core/app/main.cpp.
void register_all(si::core::Registry& registry) {
    detail::register_read_operations(registry);
    detail::register_write_operations(registry);
    detail::register_verify_operation(registry);
}

}  // namespace si::operation
