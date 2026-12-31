#include <memory>

#include "iws_ui/arsenal/arsenal_module.h"

namespace iws::ui::arsenal::multi_agent_constract {

std::unique_ptr<ArsenalModule> create() {
  return std::make_unique<GenericArsenalModule>(
      ArsenalDescriptor{"multi_agent_constract", "Multi-Agent Construct",
                        "IWS_Aresenal/multi_agent_constract", "arsenal_multi_agent_construct",
                        "Validation only · no agents are activated", false},
      "Backend patterns A + B. Native views are planned in PLAN P6.5 (ARS §11).");
}

} // namespace iws::ui::arsenal::multi_agent_constract
