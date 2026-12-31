#pragma once
#include <span>
#include <string_view>

#include "iws_ui/compute/compute_worker.h"

// Generated registry (cmake/IwsCompute.cmake writes build/<preset>/generated/compute_registry.cpp):
// every target registered with iws_add_compute_worker() appears here. No static initialisers are
// used (the linker drops them for static libraries), so the compute host asks the registry how.
namespace iws::ui::compute {

std::span<const WorkerRegistration> registered_workers();

inline const WorkerRegistration* find_worker(std::string_view id) {
  for (const auto& registration : registered_workers()) {
    if (registration.id == id && registration.factory) return &registration;
  }
  return nullptr;
}

} // namespace iws::ui::compute
