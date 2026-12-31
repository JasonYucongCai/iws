#include <memory>

#include "iws_ui/arsenal/arsenal_module.h"

namespace iws::ui::arsenal::x301_arsenal {

std::unique_ptr<ArsenalModule> create() {
  return std::make_unique<GenericArsenalModule>(
      ArsenalDescriptor{"x301_arsenal", "X301", "IWS_Aresenal/x301_arsenal", "",
                        "2-D aerodynamic simulation and FreeFOAM drag/lift sweeps", false},
      "Backend pattern E (results.json, histories.json, geometry.json) + process runner. "
      "Native views are planned in PLAN P6.6 (ARS §4).");
}

} // namespace iws::ui::arsenal::x301_arsenal
