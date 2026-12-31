#pragma once
#include <span>
#include <string_view>

#include "iws_ui/arsenal/arsenal_module.h"

// Generated registry (TECH 11.3): the top-level CMake writes arsenal_registry.cpp.
namespace iws::ui {

struct ArsenalRegistration {
  std::string_view id;
  ArsenalFactory factory;
};

std::span<const ArsenalRegistration> registered_arsenals();

inline const ArsenalRegistration* find_arsenal(std::string_view id) {
  for (const auto& reg : registered_arsenals()) {
    if (reg.id == id && reg.factory) return &reg;
  }
  return nullptr;
}

} // namespace iws::ui
