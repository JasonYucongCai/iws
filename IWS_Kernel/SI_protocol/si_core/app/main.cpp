// si_core/app/main.cpp
// iws_si: composition root for the SI v4.0.0 kernel component. Builds the Runtime (operation
// registry, Standards provider, file map), parses the command line, and either runs one operation
// (printing {"ok", "operation", "result"|"error"}) or starts the JSON-lines service (`serve`).
// Linked to: si/core/service.hpp (Runtime, execute, serve, register_core_operations),
// si/operation/operations.hpp (register_all), si/core/text.hpp; invoked per operation by
// IWS_System/IWS_System_core/src/si_workbench.rs (`<op> --map ... --corpus ... --args-json ...`).
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include <fcntl.h>
#include <io.h>

#include <cstdio>
#include <iostream>
#include <string>
#include <vector>

#include "si/core/service.hpp"
#include "si/core/text.hpp"
#include "si/operation/operations.hpp"

namespace {

// Converts a UTF-16 command-line argument to UTF-8 so all kernel APIs work on UTF-8 strings.
// Called by wmain for every argv entry; Win32 WideCharToMultiByte.
std::string narrow(const wchar_t* text) {
    const int size = WideCharToMultiByte(CP_UTF8, 0, text, -1, nullptr, 0, nullptr, nullptr);
    std::string out(static_cast<std::size_t>(size > 0 ? size - 1 : 0), '\0');
    if (size > 1) WideCharToMultiByte(CP_UTF8, 0, text, -1, out.data(), size, nullptr, nullptr);
    return out;
}

// Prints CLI usage (operations, serve, global --map/--standards options) to stdout.
// Called by wmain for no arguments or help/--help/-h.
void print_help() {
    std::cout << "iws_si - Scientific Infrastructure (SI v4.0.0) kernel component\n\n"
                 "Usage:\n"
                 "  iws_si operations                       list operations and arguments\n"
                 "  iws_si <operation> [--corpus KEY | --database PATH] [--name value ...] [--args-json JSON]\n"
                 "  iws_si serve [--allow-write]            JSON-lines service on stdin/stdout\n\n"
                 "Global options: --map PATH (SI file map), --standards DIR (classification Standards).\n"
                 "Argument names use '-' on the command line and '_' in JSON (--si-id -> si_id).\n";
}

}  // namespace

// Entry point of iws_si.exe: sets UTF-8/binary stdio, registers core + operation-layer operations,
// maps --corpus/--database/--map/--standards/--allow-write/--args-json and --name value arguments
// (dashes -> underscores), then dispatches to si::core::serve or si::core::execute (writes allowed).
// Returns 0 on success, 1 on error or missing arguments.
int wmain(int argc, wchar_t** argv) {
    SetConsoleOutputCP(CP_UTF8);
    _setmode(_fileno(stdout), _O_BINARY);
    _setmode(_fileno(stdin), _O_BINARY);

    std::vector<std::string> args;
    for (int i = 1; i < argc; ++i) args.push_back(narrow(argv[i]));
    if (args.empty() || args[0] == "help" || args[0] == "--help" || args[0] == "-h") {
        print_help();
        return args.empty() ? 1 : 0;
    }

    si::core::Runtime runtime;
    si::core::register_core_operations(runtime.registry);
    si::operation::register_all(runtime.registry);

    const std::string operation = args[0];
    si::core::Target target;
    si::core::Json op_args = si::core::Json::object();
    std::optional<std::filesystem::path> standards_root;
    bool allow_write = false;
    try {
        for (std::size_t i = 1; i < args.size(); ++i) {
            const std::string& token = args[i];
            if (!si::core::starts_with(token, "--")) throw std::invalid_argument("Unexpected argument: " + token);
            std::string name = token.substr(2);
            std::optional<std::string> value;
            if (const auto eq = name.find('='); eq != std::string::npos) {
                value = name.substr(eq + 1);
                name.resize(eq);
            } else if (i + 1 < args.size() && !si::core::starts_with(args[i + 1], "--")) {
                value = args[++i];
            }
            if (name == "corpus") {
                target.corpus = value.value_or("");
            } else if (name == "database") {
                target.database = si::core::utf8_to_path(value.value_or(""));
            } else if (name == "map") {
                runtime.map_path = si::core::utf8_to_path(value.value_or(""));
            } else if (name == "standards") {
                standards_root = si::core::utf8_to_path(value.value_or(""));
            } else if (name == "allow-write") {
                allow_write = true;
            } else if (name == "args-json") {
                const si::core::Json extra = si::core::Json::parse(value.value_or("{}"));
                for (const auto& [key, item] : extra.as_object()) op_args[key] = item;
            } else {
                op_args[si::core::replace_all(name, "-", "_")] =
                    value ? si::core::Json(*value) : si::core::Json(true);
            }
        }
        runtime.standards = si::core::StandardsProvider(standards_root);
        if (operation == "serve") return si::core::serve(runtime, std::cin, std::cout, allow_write);
        // Command-line invocations name one operation explicitly, so writes are permitted.
        si::core::Json result = si::core::execute(runtime, operation, target, op_args, true);
        std::cout << si::core::Json::object({{"ok", true}, {"operation", operation}, {"result", std::move(result)}}).dump(2)
                  << "\n";
        return 0;
    } catch (const std::exception& error) {
        std::cout << si::core::Json::object({{"ok", false}, {"operation", operation}, {"error", error.what()}}).dump(2)
                  << "\n";
        return 1;
    }
}
