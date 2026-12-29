// si_core/include/si/core/service.hpp
// Public API of the SI v4.0.0 operation dispatcher: process Runtime, operation Target, one-shot
// execution, the JSON-lines service (`iws_si serve`), and registration of kernel-level operations.
// Linked to: src/service.cpp (implementation), registry.hpp (Registry/Operation), app/main.cpp,
// si_tests (Python, through iws_si.exe); operations from si_operation are added via register_all.
#pragma once

#include <filesystem>
#include <iosfwd>
#include <optional>
#include <string>
#include <string_view>

#include "si/core/json.hpp"
#include "si/core/registry.hpp"

namespace si::core {

// Process-wide state shared by every operation call: registry, lazily loaded Standards, file-map override.
// Built by app/main.cpp (--map, --standards) and the operation tests.
struct Runtime {
    Registry registry;
    StandardsProvider standards;
    std::optional<std::filesystem::path> map_path;
};

// Which corpus an operation acts on (--corpus KEY or --database PATH; corpus/database in service requests).
struct Target {
    std::optional<std::string> corpus;               // corpus key resolved through the file map
    std::optional<std::filesystem::path> database;  // direct corpus.sqlite path
};

// Resolves the target, opens the corpus (read-only unless the operation mutates), and runs the handler.
// Throws on unknown operations or writes without allow_write. Used by: app/main.cpp (CLI), handle_request, tests.
Json execute(Runtime& runtime, std::string_view operation, const Target& target, const Json& args, bool allow_write);

// JSON-lines service: one request object per input line, one response object per output line.
// Request: {"request_id", "operation", "corpus" | "database", "args": {}}.
// Response: {"request_id", "ok", "result"} or {"request_id", "ok": false, "error"}.
// handle_request: answers one parsed request (never throws). Used by: serve, operation tests.
Json handle_request(Runtime& runtime, const Json& request, bool allow_write);
// serve: reads requests line by line until EOF and writes flushed responses; returns 0.
// Used by: app/main.cpp for `iws_si serve [--allow-write]`.
int serve(Runtime& runtime, std::istream& input, std::ostream& output, bool allow_write);

// Kernel-level operations: operations, map-list, map-register, map-unregister, standards-info, migrate, migrate-tree.
// Used by: app/main.cpp and operation tests, before si::operation::register_all.
void register_core_operations(Registry& registry);

}  // namespace si::core
