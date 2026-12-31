#include <memory>

#include "iws_ui/arsenal/arsenal_module.h"

namespace iws::ui::arsenal::audio_to_text_arsenal {

std::unique_ptr<ArsenalModule> create() {
  return std::make_unique<GenericArsenalModule>(
      ArsenalDescriptor{"audio_to_text_arsenal", "Audio to Text", "IWS_Aresenal/audio_to_text_arsenal", "",
                        "Whisper model checkpoints · transcription tool not written yet", false},
      "No backend yet: the arsenal only stores Whisper checkpoints under `_source/`. No UI today (ARS §14); the module is the placeholder for the future transcription view.");
}

} // namespace iws::ui::arsenal::audio_to_text_arsenal
