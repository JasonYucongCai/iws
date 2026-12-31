# Per-arsenal native UI modules (TECH 11.2, 11.3).
# Each folder registers itself with iws_add_arsenal_ui(ID ... FOLDER ... SOURCES ...).
# Remove or turn off a module with -DIWS_UI_ARSENAL_<ID>=OFF (default ON).

add_subdirectory(OCR_module_arsenal)
add_subdirectory(news_monitor)
add_subdirectory(knowledge_graph)
add_subdirectory(recursive_improvement)
add_subdirectory(multi_agent_constract)
add_subdirectory(x301_arsenal)
add_subdirectory(chip_manufacture_arsenal)
add_subdirectory(FFR_arsenal)
add_subdirectory(cyber_security)
add_subdirectory(medical_arsenal)
add_subdirectory(research_arsenal)
add_subdirectory(chip_design)
add_subdirectory(financial_futures_arsenal)
add_subdirectory(ZDR_arsenal)

# Scaffolded modules for arsenals without a native UI today (generic placeholders, ARS §14).
add_subdirectory(audio_to_text_arsenal)
add_subdirectory(code_graph)
add_subdirectory(earth_visual)
add_subdirectory(humanoit_arsenal)
add_subdirectory(IWS_Agent_Advanced_Tools)
add_subdirectory(kali_arsenal)
add_subdirectory(Sherpa_TTS_STT)
add_subdirectory(SecondGen_AI_arsenal)
add_subdirectory(skill_arsenal)
