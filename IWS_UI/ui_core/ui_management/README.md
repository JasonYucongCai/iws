# `ui_management` — compute process supervision, IPC and routing

Program-independent library (`iws_ui_management_lib`) used by **UI processes** to run heavy or
blocking work in supervised **compute processes**. Design document:
[`../ui_documents/UI_PROCESS_ARCHITECTURE.md`](../ui_documents/UI_PROCESS_ARCHITECTURE.md).

| File | Purpose |
|---|---|
| `include/iws_ui/management/compute_protocol.h` | Compute protocol v1 (header-only): encode/decode requests, results, errors, events |
| `include/iws_ui/management/compute_client.h` | Abstract `ComputeClient`, `ComputeCallOptions`, error codes |
| `include/iws_ui/management/compute_pool.h` | `ComputePool`: spawn, `hello` handshake, routing, timeouts, restarts, shutdown, stats |
| `src/compute_pool.cpp` | SDL3 process API + pipe polling implementation |

Quick use:

```cpp
#include "iws_ui/management/compute_pool.h"

iws::ui::management::ComputePool pool;
iws::ui::management::ComputeProcessSpec spec;
spec.name = "iws_api";
spec.executable = iws::core::path_from_utf8(compute_exe_path); // iws_ui_compute(.exe)
spec.args = {"--worker", "iws_api"};
spec.worker_ids = {"iws_api"};
pool.add_process(std::move(spec));
pool.start_all();

iws::ui::management::ComputeCallOptions call;
call.worker = "iws_api";
call.method = "iws_api.call";
call.params = params;
auto result = pool.call(call);   // Result<core::json::Value>

pool.shutdown();                 // before main() returns
```

- Links `iws_ui_core_lib` (JSON, `Result`, logging) and `SDL3::SDL3-static` (processes, iostreams).
- No ImGui dependency: usable from any program, and unit-tested headless (`ui_tests/core/test_compute.cpp`).
- The wire format is documented in `../ui_documents/UI_PROCESS_ARCHITECTURE.md` §4.
