#include <memory>

#include "iws_ui/arsenal/arsenal_module.h"

namespace iws::ui::arsenal::chip_design {

std::unique_ptr<ArsenalModule> create() {
  return std::make_unique<GenericArsenalModule>(
      ArsenalDescriptor{"chip_design", "EDA Core 2 Studio", "IWS_Aresenal/chip_design", "",
                        "GDS layout viewer and .eda netlist studio · DRC and NTQC", false},
      "Backend pattern C (iws_gds_qt gds_session_* + GDSR frames) + D (bridge adapter, G-1). "
      "Native views are planned in PLAN P6.12 (ARS §1).");
}

} // namespace iws::ui::arsenal::chip_design
