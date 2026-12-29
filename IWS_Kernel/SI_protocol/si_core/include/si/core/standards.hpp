// si_core/include/si/core/standards.hpp
// Loader for the classification reference data in IWS_Kernel/SI_protocol/Standards (ISCED-F 2013,
// NCES CIP 2020, EQF, Bloom, ICSC, ESCO) used to validate Subsection 1.3 (protocol Section 2.2.3).
// Linked to: src/standards.cpp; registry.cpp (StandardsProvider loads lazily), classification.cpp, service.cpp (standards-info).
#pragma once

#include <filesystem>
#include <map>
#include <memory>
#include <optional>
#include <set>
#include <string>
#include <string_view>
#include <vector>

namespace si::core {

// Read-only view of the classification references in IWS_Kernel/SI_protocol/Standards (Section 2.2.3).
class Standards {
public:
    // One NCES CIP 2020 six-digit code; current = false for "Deleted"/"Moved from" actions.
    struct CipEntry {
        std::string title;
        std::string action;
        bool current = false;
    };

    // Parses the Standards JSON files under root and checks completeness. Used by: StandardsProvider (registry.cpp), tests.
    static Standards load(const std::filesystem::path& root);
    // Explicit path, then IWS_SI_STANDARDS, then a search upward from the executable and working directory.
    // Used by: StandardsProvider (registry.cpp, from --standards), tests.
    static std::filesystem::path discover(const std::optional<std::filesystem::path>& explicit_root);

    // Directory the data was loaded from. Used by: standards-info operation.
    const std::filesystem::path& root() const { return root_; }
    // Lookups used by classification.cpp to validate Subsection 1.3 codes; nullptr when unknown.
    const std::string* isced_label(std::string_view code) const;
    const CipEntry* cip(std::string_view code) const;
    const std::string* eqf_knowledge(int level) const;
    // Allowed Bloom levels / ICSC factor names. Used by: classification.cpp, standards-info.
    const std::vector<std::string>& bloom_levels() const { return bloom_levels_; }
    const std::vector<std::string>& icsc_factors() const { return icsc_factors_; }
    // Table sizes reported by standards-info.
    std::size_t isced_count() const { return isced_.size(); }
    std::size_t cip_count() const { return cip_.size(); }
    // The ESCO subset is large, so it is loaded on first use.
    // Used by: classification.cpp (ESCO knowledge-concept URIs in Subsection 1.3).
    bool esco_uri_known(std::string_view uri) const;

private:
    std::filesystem::path root_;
    std::map<std::string, std::string, std::less<>> isced_;
    std::map<std::string, CipEntry, std::less<>> cip_;
    std::map<int, std::string> eqf_knowledge_;
    std::vector<std::string> bloom_levels_;
    std::vector<std::string> icsc_factors_;
    mutable std::shared_ptr<std::set<std::string, std::less<>>> esco_;
};

// Full path of the running executable (GetModuleFileNameW).
// Used by: Standards::discover and file_map.cpp (default-path discovery).
std::filesystem::path executable_path();

}  // namespace si::core
