// si_operation/src/operation_common.hpp
// Internal helpers shared by the si_operation sources: per-group registration functions and argument utilities.
// Linked to: operations.cpp (defines the helpers and register_all), read_operations.cpp, write_operations.cpp, verify_operation.cpp.
#pragma once

#include <string>
#include <vector>

#include "si/core/json.hpp"
#include "si/core/registry.hpp"

namespace si::operation::detail {

// Registers info, list, get, search, reader-page, graph, export-markdown, etc. Defined in read_operations.cpp; called by register_all.
void register_read_operations(si::core::Registry& registry);
// Registers create-corpus, create-document, set-section, import-markdown, etc. Defined in write_operations.cpp; called by register_all.
void register_write_operations(si::core::Registry& registry);
// Registers `verify`. Defined in verify_operation.cpp; called by register_all.
void register_verify_operation(si::core::Registry& registry);

// Open corpus Database from the operation context; throws when the operation ran without a corpus.
// Used by: every corpus-bound operation handler.
si::core::Database& database(si::core::OperationContext& ctx);
// Section list argument: comma-separated numbers, column names, or headings; empty means all entries.
// Used by: `get` (--sections).
std::vector<std::string> section_list(const si::core::Json& args, std::string_view name);
// Converts a string vector to a JSON array. Used by: parse-si-id, parse-markdown, extract-facsimiles, import-markdown.
si::core::Json string_array(const std::vector<std::string>& items);

}  // namespace si::operation::detail
