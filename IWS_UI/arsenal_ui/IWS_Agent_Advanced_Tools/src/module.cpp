#include <memory>

#include "iws_ui/arsenal/arsenal_module.h"

namespace iws::ui::arsenal::iws_agent_advanced_tools {

std::unique_ptr<ArsenalModule> create() {
  return std::make_unique<GenericArsenalModule>(
      ArsenalDescriptor{"iws_agent_advanced_tools", "Agent Advanced Tools", "IWS_Aresenal/IWS_Agent_Advanced_Tools", "",
                        "Rust agent tool catalogs for the four agent families", false},
      "Not an end-user UI: Rust crate `iws-agent-advanced-tools` composed into the System. The module is a placeholder entry so every arsenal folder has a module slot.");
}

} // namespace iws::ui::arsenal::iws_agent_advanced_tools
