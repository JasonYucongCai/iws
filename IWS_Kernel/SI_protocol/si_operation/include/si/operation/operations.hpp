// si_operation/include/si/operation/operations.hpp
// Public entry point of si_operation.lib: registers every SI v4.0.0 document operation with si::core::Registry.
// Linked to: operations.cpp (implementation); called by si_core/app/main.cpp (iws_si.exe).
#pragma once

#include "si/core/registry.hpp"

namespace si::operation {

// Registers the SI v4.0.0 document operations (read, write, local map, graph, verify) with the kernel registry.
// Used by: iws_si.exe main() before dispatching CLI operation names.
void register_all(si::core::Registry& registry);

}  // namespace si::operation
