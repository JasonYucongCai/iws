#include <memory>

#include "iws_ui/arsenal/arsenal_module.h"

namespace iws::ui::arsenal::ffr_arsenal {

std::unique_ptr<ArsenalModule> create() {
  return std::make_unique<GenericArsenalModule>(
      ArsenalDescriptor{"ffr_arsenal", "FFR", "IWS_Aresenal/FFR_arsenal", "",
                        "Fission-fragment rocket concept viewer · FreeCAD meshes and callouts", false},
      "Backend pattern E (mesh JSON / PNG via FreeCAD processes) + D (bridge adapter, G-3). "
      "Native views are planned in PLAN P6.8 (ARS §3).");
}

} // namespace iws::ui::arsenal::ffr_arsenal
