#include <memory>

#include "iws_ui/arsenal/arsenal_module.h"

namespace iws::ui::arsenal::recursive_improvement {

std::unique_ptr<ArsenalModule> create() {
  return std::make_unique<GenericArsenalModule>(
      ArsenalDescriptor{"recursive_improvement", "Recursive Improvement",
                        "IWS_Aresenal/recursive_improvement", "arsenal_recursive_improvement",
                        "Bounded IPP revision evidence · human review required", false},
      "Backend patterns A + B. Native views are planned in PLAN P6.4 (ARS §12).");
}

} // namespace iws::ui::arsenal::recursive_improvement
