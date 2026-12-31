#include <memory>

#include "iws_ui/arsenal/arsenal_module.h"

namespace iws::ui::arsenal::kali_arsenal {

std::unique_ptr<ArsenalModule> create() {
  return std::make_unique<GenericArsenalModule>(
      ArsenalDescriptor{"kali_arsenal", "Kali", "IWS_Aresenal/kali_arsenal", "",
                        "Kali notes · UI lives in cyber_security", false},
      "The Kali UI lives in `IWS_UI/arsenal_ui/cyber_security`; this arsenal holds notes only (ARS §14). The module is a placeholder entry.");
}

} // namespace iws::ui::arsenal::kali_arsenal
