#include <memory>

#include "iws_ui/arsenal/arsenal_module.h"

namespace iws::ui::arsenal::medical_arsenal {

std::unique_ptr<ArsenalModule> create() {
  return std::make_unique<GenericArsenalModule>(
      ArsenalDescriptor{"medical_arsenal", "Medical Arsenal", "IWS_Aresenal/medical_arsenal", "",
                        "Evidence graph and findings · research-only, not a diagnosis", false},
      "Backend pattern B (loopback 8765 / 8770) + optional C (medical_arsenal_async). "
      "Native views are planned in PLAN P6.10 (ARS §6).");
}

} // namespace iws::ui::arsenal::medical_arsenal
