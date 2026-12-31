#include <memory>

#include "iws_ui/arsenal/arsenal_module.h"

namespace iws::ui::arsenal::chip_manufacture_arsenal {

std::unique_ptr<ArsenalModule> create() {
  return std::make_unique<GenericArsenalModule>(
      ArsenalDescriptor{"chip_manufacture_arsenal", "Chip Manufacture",
                        "IWS_Aresenal/chip_manufacture_arsenal", "",
                        "X-ray lithography research workbench · FreeCAD schematics", false},
      "Backend patterns D (bridge adapter, approval-gated G-2) + E (mesh JSON, PNG). "
      "Native views are planned in PLAN P6.7 (ARS §2).");
}

} // namespace iws::ui::arsenal::chip_manufacture_arsenal
