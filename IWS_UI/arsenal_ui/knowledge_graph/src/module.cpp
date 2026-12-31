#include <memory>

#include "iws_ui/arsenal/arsenal_module.h"

namespace iws::ui::arsenal::knowledge_graph {

std::unique_ptr<ArsenalModule> create() {
  return std::make_unique<GenericArsenalModule>(
      ArsenalDescriptor{"knowledge_graph", "Knowledge Graph", "IWS_Aresenal/knowledge_graph",
                        "arsenal_knowledge_graph",
                        "Read-only SL v4.0.0 corpus search and traversal", false},
      "Backend pattern A (overview / search:q / graph:{json} / read:{id}). Native views are planned in "
      "PLAN P6.3 (ARS §9).");
}

} // namespace iws::ui::arsenal::knowledge_graph
