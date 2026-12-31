#pragma once

#include <string>
#include <string_view>

// Capability metadata of INV 2.3 (`capabilityInfo` table). Shared by the views and actions.
namespace iws::ui::shell {

struct CapabilityInfo {
  const char* view;
  const char* tool_id;
  const char* folder;
  const char* title;
  const char* name;
  const char* detail;
};

inline constexpr CapabilityInfo kCapabilityInfo[] = {
    {"arsenal", "arsenal_ocr", "IWS_Aresenal/OCR_module_arsenal", "Arsenal", "OCR",
     "RapidOCR \xC2\xB7 local image text extraction"},
    {"recursive_improvement", "arsenal_recursive_improvement", "IWS_Aresenal/recursive_improvement",
     "Recursive Improvement", "Candidate review",
     "Bounded IPP revision evidence \xC2\xB7 human review required"},
    {"medical_image", "arsenal_medical_image", "IWS_Aresenal/medical_image", "Medical Image",
     "Analysis graph", "Research-only graph \xC2\xB7 not a diagnosis"},
    {"multi_agent_construct", "arsenal_multi_agent_construct", "IWS_Aresenal/multi_agent_constract",
     "Multi-Agent Construct", "IPP and workflow validation",
     "Validation only \xC2\xB7 no agents are activated"},
    {"news_monitor", "arsenal_news_monitor", "IWS_Aresenal/news_monitor", "News Monitor",
     "Local news monitor", "Fixed NPR, BBC, and CNN sources \xC2\xB7 one-shot fetch"},
    {"knowledge_graph", "arsenal_knowledge_graph", "IWS_Aresenal/knowledge_graph", "Knowledge Graph",
     "SI corpus graph", "Read-only SL v4.0.0 corpus search and traversal"},
    {"spear", "spear_catalog", "IWS_Spear/Spear", "Spear", "Data source catalog",
     "Historical and global catalog \xC2\xB7 fixed public samples can be captured locally"},
};

inline const CapabilityInfo* capability_info_for(const char* view) {
  for (const auto& info : kCapabilityInfo) {
    if (info.view && view && std::string_view(info.view) == view) return &info;
  }
  return nullptr;
}

inline const CapabilityInfo* capability_info_for_tool(std::string_view tool_id) {
  for (const auto& info : kCapabilityInfo) {
    if (tool_id == info.tool_id) return &info;
  }
  return nullptr;
}

} // namespace iws::ui::shell
