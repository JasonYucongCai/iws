#include <memory>

#include "iws_ui/arsenal/arsenal_module.h"

namespace iws::ui::arsenal::code_graph {

std::unique_ptr<ArsenalModule> create() {
  return std::make_unique<GenericArsenalModule>(
      ArsenalDescriptor{"code_graph", "Code Graph", "IWS_Aresenal/code_graph", "",
                        "TypeScript code-graph source · no UI yet", false},
      "No backend yet: the upstream TypeScript project is under `_source/`. No UI today (ARS §14).");
}

} // namespace iws::ui::arsenal::code_graph
