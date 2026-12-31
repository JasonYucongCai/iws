#include <memory>

#include "iws_ui/arsenal/arsenal_module.h"

namespace iws::ui::arsenal::zdr_arsenal {

std::unique_ptr<ArsenalModule> create() {
  return std::make_unique<GenericArsenalModule>(
      ArsenalDescriptor{"zdr_arsenal", "ZDR", "IWS_Aresenal/ZDR_arsenal", "",
                        "Static status content", false},
      "Backend pattern E (static status files). Native views are planned in PLAN P6.14 (ARS §13).");
}

} // namespace iws::ui::arsenal::zdr_arsenal
