#include <memory>

#include "iws_ui/arsenal/arsenal_module.h"

namespace iws::ui::arsenal::earth_visual {

std::unique_ptr<ArsenalModule> create() {
  return std::make_unique<GenericArsenalModule>(
      ArsenalDescriptor{"earth_visual", "Earth Visual", "IWS_Aresenal/earth_visual", "",
                        "Vite/JS globe visual source · no UI yet", false},
      "No backend yet: the upstream Vite/JavaScript visualisation is under `_source/`. No UI today (ARS §14).");
}

} // namespace iws::ui::arsenal::earth_visual
