// si_core/src/service.cpp
// Operation dispatcher and JSON-lines service of the SI v4.0.0 kernel: resolves corpus targets via
// the SI file map, opens corpus.sqlite, runs registry handlers, and registers kernel-level operations.
// Linked to: include/si/core/service.hpp, registry, file_map, schema (open_corpus/get_metadata),
// migrate (register_migration_operations); called by app/main.cpp.
#include "si/core/service.hpp"

#include <filesystem>
#include <istream>
#include <optional>
#include <ostream>
#include <stdexcept>
#include <string>

#include "si/core/file_map.hpp"
#include "si/core/migrate.hpp"
#include "si/core/schema.hpp"
#include "si/core/text.hpp"

namespace si::core {
namespace {

// Keeps the file map's document_count in step with a corpus after a write. A corpus addressed by
// --database is refreshed only when the map registers that same file under its corpus_key.
// Called by execute after a mutating operation; uses FileMap::discover/resolve/set_document_count.
void refresh_registered_count(const Runtime& runtime, const Target& target, const OperationContext& ctx, Database& db) {
    const std::string key = target.corpus ? *target.corpus : ctx.corpus_key;
    if (key.empty()) return;
    std::optional<FileMap> map;
    try {
        map.emplace(FileMap::discover(runtime.map_path), false);
    } catch (const std::exception&) {
        if (target.corpus) throw;
        return;
    }
    const auto registered = map->resolve(key);
    std::error_code ec;
    if (!registered || (!target.corpus && !std::filesystem::equivalent(*registered, ctx.corpus_path, ec))) return;
    map->set_document_count(key, db.scalar_int("SELECT count(*) FROM documents"));
}

}  // namespace

// Looks up the operation in the registry, enforces the write permission, resolves the corpus path
// (--database directly or --corpus via FileMap), opens it with open_corpus, fills OperationContext,
// and runs the handler. Called by app/main.cpp and handle_request.
Json execute(Runtime& runtime, std::string_view operation_name, const Target& target, const Json& args,
             bool allow_write) {
    const Operation* operation = runtime.registry.find(operation_name);
    if (!operation) throw std::invalid_argument("Unknown operation: " + std::string(operation_name));
    if (operation->mutating && !allow_write) {
        throw std::runtime_error("Operation '" + operation->name + "' modifies data; the service needs --allow-write");
    }
    if (!args.is_null() && !args.is_object()) throw std::invalid_argument("args must be a JSON object");
    const Json arguments = args.is_null() ? Json::object() : args;

    OperationContext ctx;
    ctx.standards = &runtime.standards;
    ctx.map_path = runtime.map_path;
    ctx.registry = &runtime.registry;
    Database db;
    if (operation->needs_database) {
        if (target.database) {
            ctx.corpus_path = *target.database;
        } else if (target.corpus) {
            FileMap map(FileMap::discover(runtime.map_path), false);
            const auto resolved = map.resolve(*target.corpus);
            if (!resolved) throw std::runtime_error("Corpus key is not registered: " + *target.corpus);
            ctx.corpus_path = *resolved;
        } else {
            throw std::invalid_argument("Operation '" + operation->name + "' needs --corpus KEY or --database PATH");
        }
        db = open_corpus(ctx.corpus_path, operation->mutating);
        ctx.db = &db;
        ctx.corpus_key = get_metadata(db, "corpus_key");
    }
    Json result = operation->handler(ctx, arguments);
    if (operation->needs_database && operation->mutating) refresh_registered_count(runtime, target, ctx, db);
    return result;
}

// Converts one service request into a Target + args, calls execute, and wraps the result or the
// exception message in a response echoing request_id. Called by serve and operation tests.
Json handle_request(Runtime& runtime, const Json& request, bool allow_write) {
    Json response = Json::object();
    const Json* id = request.is_object() ? request.find("request_id") : nullptr;
    response["request_id"] = id ? *id : Json();
    try {
        if (!request.is_object()) throw std::invalid_argument("Request must be a JSON object");
        Target target;
        if (auto corpus = arg_optional_string(request, "corpus")) target.corpus = *corpus;
        if (auto database = arg_optional_string(request, "database")) target.database = utf8_to_path(*database);
        const Json* args = request.find("args");
        Json result = execute(runtime, arg_string(request, "operation"), target, args ? *args : Json::object(), allow_write);
        response["ok"] = true;
        response["result"] = std::move(result);
    } catch (const std::exception& error) {
        response["ok"] = false;
        response["error"] = error.what();
    }
    return response;
}

// JSON-lines loop: strips CR, skips blank lines, reports parse errors with a null request_id,
// and flushes each response. Called by app/main.cpp for `iws_si serve`.
int serve(Runtime& runtime, std::istream& input, std::ostream& output, bool allow_write) {
    std::string line;
    while (std::getline(input, line)) {
        if (!line.empty() && line.back() == '\r') line.pop_back();
        if (trim(line).empty()) continue;
        Json response;
        try {
            response = handle_request(runtime, Json::parse(line), allow_write);
        } catch (const std::exception& error) {
            response = Json::object({{"request_id", Json()}, {"ok", false}, {"error", error.what()}});
        }
        output << response.dump() << '\n';
        output.flush();
    }
    return 0;
}

// Registers the kernel-level operations (handlers are lambdas below) and the migration operations.
// Called by app/main.cpp and operation tests.
void register_core_operations(Registry& registry) {
    // operations: lists every registered operation with its arguments and flags (CLI discovery).
    registry.add({"operations", "List registered operations and their arguments.", "", false, false,
                  [](OperationContext& ctx, const Json&) {
                      Json items = Json::array();
                      for (const Operation* op : ctx.registry->list()) {
                          items.push_back(Json::object({{"name", op->name},
                                                        {"summary", op->summary},
                                                        {"arguments", op->arguments},
                                                        {"needs_corpus", op->needs_database},
                                                        {"mutating", op->mutating}}));
                      }
                      return items;
                  }});
    // map-list: lists corpus keys from the SI file map (FileMap::list).
    registry.add({"map-list", "List corpus keys registered in the SI file map.", "", false, false,
                  [](OperationContext& ctx, const Json&) {
                      FileMap map(FileMap::discover(ctx.map_path), false);
                      return Json::object({{"file_map", path_to_utf8(map.path())}, {"corpora", map.list()}});
                  }});
    // map-register: opens a v4 corpus to validate it, then records key, path, title, and document count.
    registry.add({"map-register", "Register a v4 corpus.sqlite under a corpus key.", "--corpus-key KEY --path PATH",
                  false, true, [](OperationContext& ctx, const Json& args) {
                      const std::string key = arg_string(args, "corpus_key");
                      const auto path = utf8_to_path(arg_string(args, "path"));
                      Database db = open_corpus(path, false);
                      const auto count = db.scalar_int("SELECT count(*) FROM documents");
                      FileMap map(FileMap::discover(ctx.map_path), true);
                      map.register_corpus(key, path, get_metadata(db, "corpus_title"), count);
                      return Json::object({{"corpus_key", key}, {"documents", count}, {"file_map", path_to_utf8(map.path())}});
                  }});
    // map-unregister: removes a corpus key from the file map; the corpus file itself is untouched.
    registry.add({"map-unregister", "Remove a corpus key from the SI file map (the corpus file is kept).",
                  "--corpus-key KEY", false, true, [](OperationContext& ctx, const Json& args) {
                      FileMap map(FileMap::discover(ctx.map_path), false);
                      return Json::object({{"removed", map.unregister(arg_string(args, "corpus_key"))}});
                  }});
    // standards-info: reports the Standards root and table sizes used by Subsection 1.3 validation.
    registry.add({"standards-info", "Show the Standards directory used for Subsection 1.3 validation.", "", false, false,
                  [](OperationContext& ctx, const Json&) {
                      const Standards& standards = ctx.standards->get();
                      Json bloom = Json::array();
                      for (const auto& level : standards.bloom_levels()) bloom.push_back(level);
                      Json factors = Json::array();
                      for (const auto& factor : standards.icsc_factors()) factors.push_back(factor);
                      return Json::object({{"root", path_to_utf8(standards.root())},
                                           {"isced_f_detailed_fields", static_cast<std::int64_t>(standards.isced_count())},
                                           {"nces_cip_six_digit_codes", static_cast<std::int64_t>(standards.cip_count())},
                                           {"eqf_levels", 8},
                                           {"bloom_levels", std::move(bloom)},
                                           {"icsc_factors", std::move(factors)}});
                  }});
    register_migration_operations(registry);
}

}  // namespace si::core
