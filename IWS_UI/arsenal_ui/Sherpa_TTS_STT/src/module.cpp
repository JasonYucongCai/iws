#include <memory>

#include "iws_ui/arsenal/arsenal_module.h"

namespace iws::ui::arsenal::sherpa_tts_stt {

std::unique_ptr<ArsenalModule> create() {
  return std::make_unique<GenericArsenalModule>(
      ArsenalDescriptor{"sherpa_tts_stt", "Sherpa TTS/STT", "IWS_Aresenal/Sherpa_TTS_STT", "",
                        "Offline WAV speech recognition and bilingual synthesis (sherpa-onnx)", false},
      "No backend yet: the CLI is `_source/sherpa_cli.py` with bundled wheels under `runtime/`. No UI today (ARS §14).");
}

} // namespace iws::ui::arsenal::sherpa_tts_stt
