#include <memory>

#include "iws_ui/arsenal/arsenal_module.h"

namespace iws::ui::arsenal::cyber_security {

std::unique_ptr<ArsenalModule> create() {
  return std::make_unique<GenericArsenalModule>(
      ArsenalDescriptor{"cyber_security", "Cyber Security", "IWS_Aresenal/cyber_security", "",
                        "Agent graphs, events and reports · native ui_core DLL", false},
      "Backend pattern C (ui_core.dll uc_* via SDL_LoadObject) + D (bridge, G-5). "
      "Native views are planned in PLAN P6.9 (ARS §5).");
}

} // namespace iws::ui::arsenal::cyber_security
