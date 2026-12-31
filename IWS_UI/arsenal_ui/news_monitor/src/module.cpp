#include <memory>

#include "iws_ui/arsenal/arsenal_module.h"

namespace iws::ui::arsenal::news_monitor {

std::unique_ptr<ArsenalModule> create() {
  return std::make_unique<GenericArsenalModule>(
      ArsenalDescriptor{"news_monitor", "News Monitor", "IWS_Aresenal/news_monitor",
                        "arsenal_news_monitor",
                        "Fixed NPR, BBC, and CNN sources · one-shot fetch", false},
      "Backend patterns A (capability) + B (loopback HTTP). Native views are planned in PLAN P6.2 (ARS §10).");
}

} // namespace iws::ui::arsenal::news_monitor
