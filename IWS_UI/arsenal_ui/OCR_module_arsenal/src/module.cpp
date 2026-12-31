#include <memory>

#include "iws_ui/arsenal/arsenal_module.h"

namespace iws::ui::arsenal::ocr_module_arsenal {

std::unique_ptr<ArsenalModule> create() {
  return std::make_unique<GenericArsenalModule>(
      ArsenalDescriptor{"ocr_module_arsenal", "OCR", "IWS_Aresenal/OCR_module_arsenal", "arsenal_ocr",
                        "RapidOCR local image text extraction", false},
      "Backend pattern A (IWS capability arsenal_ocr). Native OCR views are planned in PLAN P6.1.");
}

} // namespace iws::ui::arsenal::ocr_module_arsenal
