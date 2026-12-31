#include <memory>

#include "iws_ui/arsenal/arsenal_module.h"

namespace iws::ui::arsenal::humanoit_arsenal {

std::unique_ptr<ArsenalModule> create() {
  return std::make_unique<GenericArsenalModule>(
      ArsenalDescriptor{"humanoit_arsenal", "Humanoit", "IWS_Aresenal/humanoit_arsenal", "",
                        "Humanoit browser character editor source snapshot", false},
      "No backend yet: `_source/humanoit/` is an upstream Node.js/Vite editor. No arsenal UI yet (not in ARS).");
}

} // namespace iws::ui::arsenal::humanoit_arsenal
