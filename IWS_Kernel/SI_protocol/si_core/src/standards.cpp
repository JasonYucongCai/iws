// si_core/src/standards.cpp
// Implementation of the Standards loader: discovers the Standards directory and parses its JSON
// reference files for Subsection 1.3 classification validation (protocol Section 2.2.3).
// Linked to: include/si/core/standards.hpp; uses json.hpp and text.hpp; consumed via registry.cpp's StandardsProvider.
#include "si/core/standards.hpp"

#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include <cstdlib>
#include <stdexcept>

#include "si/core/json.hpp"
#include "si/core/text.hpp"

namespace si::core {
namespace {

const std::filesystem::path kIscedFile = std::filesystem::path("ISCED-F 2013") / "isced_f_2013.json";

// Reads and parses one Standards JSON file. Called by Standards::load and esco_uri_known.
Json load_json(const std::filesystem::path& path) { return Json::parse(read_text_file(path)); }

// String member of a JSON object, or "" when absent/non-string. Called by the Standards loaders.
std::string string_member(const Json& object, std::string_view key) {
    const Json* value = object.find(key);
    return value && value->is_string() ? value->as_string() : std::string();
}

// Walks parent directories from start looking for Standards, SI_protocol/Standards, or
// IWS_Kernel/SI_protocol/Standards containing the ISCED file. Called by Standards::discover.
std::optional<std::filesystem::path> search_upward(std::filesystem::path start) {
    std::error_code ec;
    start = std::filesystem::absolute(start, ec);
    for (auto dir = start; !dir.empty(); dir = dir.parent_path()) {
        for (const auto& candidate : {dir / "Standards", dir / "SI_protocol" / "Standards",
                                      dir / "IWS_Kernel" / "SI_protocol" / "Standards"}) {
            if (std::filesystem::exists(candidate / kIscedFile, ec)) return candidate;
        }
        if (dir == dir.parent_path()) break;
    }
    return std::nullopt;
}

}  // namespace

// Win32 GetModuleFileNameW into a 32K buffer. Called by Standards::discover and file_map.cpp.
std::filesystem::path executable_path() {
    std::wstring buffer(32768, L'\0');
    const DWORD size = GetModuleFileNameW(nullptr, buffer.data(), static_cast<DWORD>(buffer.size()));
    buffer.resize(size);
    return std::filesystem::path(buffer);
}

// Resolution order: --standards path, IWS_SI_STANDARDS, upward from the executable, upward from the
// working directory; throws if none contain the ISCED file. Called by StandardsProvider (registry.cpp).
std::filesystem::path Standards::discover(const std::optional<std::filesystem::path>& explicit_root) {
    if (explicit_root) {
        if (!std::filesystem::exists(*explicit_root / kIscedFile)) {
            throw std::runtime_error("Standards directory lacks " + generic_utf8(kIscedFile) + ": " +
                                     path_to_utf8(*explicit_root));
        }
        return *explicit_root;
    }
    wchar_t* env = nullptr;
    std::size_t length = 0;
    if (_wdupenv_s(&env, &length, L"IWS_SI_STANDARDS") == 0 && env) {
        std::filesystem::path root(env);
        std::free(env);
        if (!std::filesystem::exists(root / kIscedFile)) {
            throw std::runtime_error("IWS_SI_STANDARDS does not point to the Standards directory");
        }
        return root;
    }
    if (auto found = search_upward(executable_path().parent_path())) return *found;
    if (auto found = search_upward(std::filesystem::current_path())) return *found;
    throw std::runtime_error("Standards directory not found; pass --standards or set IWS_SI_STANDARDS");
}

// Loads ISCED-F detailed fields, CIP six-digit series, EQF levels, Bloom (revised 2001) levels, and
// ICSC factors; throws if any table is missing or incomplete. ESCO is deferred to esco_uri_known.
Standards Standards::load(const std::filesystem::path& root) {
    Standards standards;
    standards.root_ = root;

    const Json isced = load_json(root / kIscedFile);
    for (const Json& field : isced.at("detailed_fields").as_array()) {
        standards.isced_[string_member(field, "code")] = string_member(field, "label");
    }

    const Json cip = load_json(root / "NCES CIP 2020" / "nces_cip_2020.json");
    for (const Json& series : cip.at("six_digit_series").as_array()) {
        CipEntry entry;
        entry.title = string_member(series, "title");
        entry.action = string_member(series, "action");
        entry.current = entry.action != "Deleted" && entry.action != "Moved from";
        const std::string code = string_member(series, "code");
        auto existing = standards.cip_.find(code);
        // A code may appear both as an obsolete and a current entry; the current one wins.
        if (existing == standards.cip_.end() || (!existing->second.current && entry.current)) {
            standards.cip_[code] = std::move(entry);
        }
    }

    const Json eqf = load_json(root / "EQF" / "eqf_levels.json");
    for (const Json& level : eqf.at("levels").as_array()) {
        standards.eqf_knowledge_[static_cast<int>(level.at("level").as_int())] = string_member(level, "knowledge");
    }

    const Json bloom = load_json(root / "BloomsTaxonomy" / "blooms_taxonomy.json");
    for (const Json& level : bloom.at("revised_2001").at("levels").as_array()) {
        standards.bloom_levels_.push_back(string_member(level, "level"));
    }

    const Json icsc = load_json(root / "ICSC" / "icsc_master_standard.json");
    for (const Json& factor : icsc.at("master_standard").at("factors").as_array()) {
        standards.icsc_factors_.push_back(string_member(factor, "name"));
    }

    if (standards.isced_.empty() || standards.cip_.empty() || standards.eqf_knowledge_.size() != 8 ||
        standards.bloom_levels_.size() != 6) {
        throw std::runtime_error("Standards files are incomplete under " + path_to_utf8(root));
    }
    return standards;
}

// ISCED-F 2013 detailed-field label for a 4-digit code. Called by classification.cpp.
const std::string* Standards::isced_label(std::string_view code) const {
    auto it = isced_.find(code);
    return it == isced_.end() ? nullptr : &it->second;
}

// NCES CIP 2020 entry for a six-digit code. Called by classification.cpp.
const Standards::CipEntry* Standards::cip(std::string_view code) const {
    auto it = cip_.find(code);
    return it == cip_.end() ? nullptr : &it->second;
}

// EQF knowledge descriptor for levels 1-8. Called by classification.cpp.
const std::string* Standards::eqf_knowledge(int level) const {
    auto it = eqf_knowledge_.find(level);
    return it == eqf_knowledge_.end() ? nullptr : &it->second;
}

// Lazily loads ESCO concept URIs into a shared set on first call, then checks membership.
// Called by classification.cpp.
bool Standards::esco_uri_known(std::string_view uri) const {
    if (!esco_) {
        auto uris = std::make_shared<std::set<std::string, std::less<>>>();
        Json esco = load_json(root_ / "ESCO" / "esco_knowledge_concepts.json");
        for (const Json& concept_entry : esco.at("concepts").as_array()) uris->insert(string_member(concept_entry, "uri"));
        esco_ = uris;
    }
    return esco_->find(uri) != esco_->end();
}

}  // namespace si::core
