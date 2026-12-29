// si_core/include/si/core/registry.hpp
// Operation registry of the SI v4.0.0 kernel: the Operation record (name, summary, flags, handler), the
// per-call OperationContext, a lazy StandardsProvider, and shared argument-parsing helpers.
// Linked to: registry.cpp (impl), service.hpp/.cpp (Runtime, execute, "operations" op), migrate.cpp and
// si_operation read/write/verify operations (register handlers), app/main.cpp (populates the registry).
#pragma once

#include <filesystem>
#include <functional>
#include <map>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

#include "si/core/json.hpp"
#include "si/core/sqlite.hpp"
#include "si/core/standards.hpp"

namespace si::core {

class FileMap;

// Loads the Standards directory on first use.
// Used by: service.hpp Runtime (constructed in app/main.cpp), reached by handlers via OperationContext::standards.
class StandardsProvider {
public:
    // explicit_root is the --standards override; nullopt means Standards::discover's default search.
    explicit StandardsProvider(std::optional<std::filesystem::path> explicit_root = std::nullopt)
        : explicit_root_(std::move(explicit_root)) {}
    // Returns the cached Standards, loading them on the first call.
    // Used by: service.cpp "standards-info", si_operation read/write/verify operations (Subsection 1.3 validation).
    const Standards& get();

private:
    std::optional<std::filesystem::path> explicit_root_;
    std::optional<Standards> cache_;
};

// Per-call state handed to an Operation handler; filled by service.cpp execute.
struct OperationContext {
    Database* db = nullptr;  // set when Operation::needs_database
    std::filesystem::path corpus_path;
    std::string corpus_key;
    StandardsProvider* standards = nullptr;
    std::optional<std::filesystem::path> map_path;  // explicit --map, if any
    const class Registry* registry = nullptr;
};

// One named CLI/service operation; needs_database makes execute open the corpus, mutating requires --allow-write.
struct Operation {
    std::string name;
    std::string summary;
    std::string arguments;  // human-readable argument list
    bool needs_database = false;
    bool mutating = false;
    std::function<Json(OperationContext&, const Json& args)> handler;
};

// Name-keyed table of all operations exposed by iws_si.exe; held in service.hpp Runtime.
class Registry {
public:
    // Registers an operation; throws std::logic_error on duplicate names.
    // Used by: service.cpp register_core_operations, migrate.cpp register_migration_operations,
    // si_operation register_read/write_operations and register_verify_operation.
    void add(Operation operation);
    // Looks up an operation by name (nullptr if unknown). Used by: service.cpp execute.
    const Operation* find(std::string_view name) const;
    // All operations sorted by name. Used by: service.cpp "operations".
    std::vector<const Operation*> list() const;

private:
    std::map<std::string, Operation, std::less<>> operations_;
};

// Argument helpers shared by operation handlers. Arguments arrive as JSON values or CLI strings.
// Used by: handlers in service.cpp, migrate.cpp, and si_operation read/write/verify operations.
// Required argument as a string; throws std::invalid_argument if missing.
std::string arg_string(const Json& args, std::string_view name);
// Optional argument as a string (bools as "true"/"false", other non-strings dumped as JSON).
std::optional<std::string> arg_optional_string(const Json& args, std::string_view name);
// Integer argument or fallback when absent/null; throws std::invalid_argument if not an integer.
std::int64_t arg_int(const Json& args, std::string_view name, std::int64_t fallback);
// Boolean argument (true/false, 1/0, yes/no) or fallback; throws std::invalid_argument otherwise.
bool arg_bool(const Json& args, std::string_view name, bool fallback);

}  // namespace si::core
