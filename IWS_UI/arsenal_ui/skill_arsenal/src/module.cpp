#include <memory>

#include "iws_ui/arsenal/arsenal_module.h"

namespace iws::ui::arsenal::skill_arsenal {

std::unique_ptr<ArsenalModule> create() {
  return std::make_unique<GenericArsenalModule>(
      ArsenalDescriptor{"skill_arsenal", "Skill", "IWS_Aresenal/skill_arsenal", "arsenal_skill",
                        "Skill documents exposed through the arsenal_skill capability", false},
      "Capability `arsenal_skill` (INV §2.3) serves the documents; no UI today (ARS §14). The module is the placeholder entry.");
}

} // namespace iws::ui::arsenal::skill_arsenal
