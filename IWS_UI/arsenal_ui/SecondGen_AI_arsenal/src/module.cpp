#include <memory>

#include "iws_ui/arsenal/arsenal_module.h"

namespace iws::ui::arsenal::secondgen_ai_arsenal {

std::unique_ptr<ArsenalModule> create() {
  return std::make_unique<GenericArsenalModule>(
      ArsenalDescriptor{"secondgen_ai_arsenal", "SecondGen AI", "IWS_Aresenal/SecondGen_AI_arsenal", "",
                        "LLM tooling experiments (training, interpretability, tokenizers)", false},
      "No backend yet: local Python scripts under `_tools/` and `_methodologies/`; `_data/` keeps an archived website. No current UI (ARS §14).");
}

} // namespace iws::ui::arsenal::secondgen_ai_arsenal
