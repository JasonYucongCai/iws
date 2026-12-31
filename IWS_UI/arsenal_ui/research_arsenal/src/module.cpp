#include <memory>

#include "iws_ui/arsenal/arsenal_module.h"

namespace iws::ui::arsenal::research_arsenal {

std::unique_ptr<ArsenalModule> create() {
  return std::make_unique<GenericArsenalModule>(
      ArsenalDescriptor{"research_arsenal", "Research Workspace", "IWS_Aresenal/research_arsenal", "",
                        "Exploration and asset graphs · arXiv recommender · research log", false},
      "Backend pattern D (bridge adapter, G-6) + read-only SQLite (research_log.db). "
      "Native views are planned in PLAN P6.11 (ARS §8).");
}

} // namespace iws::ui::arsenal::research_arsenal
