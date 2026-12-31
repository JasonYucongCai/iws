#include <memory>

#include "iws_ui/arsenal/arsenal_module.h"

namespace iws::ui::arsenal::financial_futures_arsenal {

std::unique_ptr<ArsenalModule> create() {
  return std::make_unique<GenericArsenalModule>(
      ArsenalDescriptor{"financial_futures_arsenal", "Meridian Research Terminal",
                        "IWS_Aresenal/financial_futures_arsenal", "",
                        "HK stocks, futures and option calculators", false},
      "Backend pattern B (FastAPI 8765) + read-only SQLite. Native views are planned in PLAN P6.13 "
      "(ARS §7).");
}

} // namespace iws::ui::arsenal::financial_futures_arsenal
