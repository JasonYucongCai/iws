# `ui_compute` — compute host and workers

Compute-process framework of the IWS UI: workers doing CPU/IO work run inside
`iws_ui_compute` (or a program-specific host), supervised by the UI process through
[`../ui_management`](../ui_management/README.md). Design document:
[`../ui_documents/UI_PROCESS_ARCHITECTURE.md`](../ui_documents/UI_PROCESS_ARCHITECTURE.md).

```text
ui_compute/
├── include/iws_ui/compute/
│   ├── compute_worker.h     ComputeWorker interface + WorkerRegistration
│   ├── compute_registry.h   registered_workers() / find_worker(id)  (generated registry)
│   └── worker_host.h        WorkerHost: stdio JSON-lines serve loop + built-ins
├── src/
│   ├── worker_host.cpp      host implementation (thread pool, hello/ping/shutdown)
│   └── host_main.cpp        iws_ui_compute executable (--worker/--workers/--all/--list/--threads)
└── workers/
    └── markdown_worker.cpp  worker "markdown": method "parse"
```

## Executable

```text
iws_ui_compute [--worker <id>]... [--workers a,b] [--all] [--threads <n>] [--list] [-- <worker args>]
```

- Default: serve every worker registered at build time.
- `--list` prints worker ids and methods (`iws_api: call`, `markdown: parse`) and exits.
- stdin/stdout carry the compute protocol; diagnostics go to stderr. On Windows the streams are set
  to binary mode.

## Workers in this build

| Worker | Methods | Implementation |
|---|---|---|
| `markdown` | `parse` (`{"source": "..."}` → blocks + inline runs) | `workers/markdown_worker.cpp` |
| `iws_api` | `call` (HTTP method, path, base, timeout, optional JSON body) | `../iws_ui/src/compute/iws_api_worker.cpp` |

## Adding a worker

```cmake
iws_add_compute_worker(ID my_worker SOURCES workers/my_worker.cpp LIBS iws_ui_widgets_lib)
iws_generate_compute_registry()
iws_add_compute_host(TARGET iws_ui_compute_myprogram WORKERS my_worker)
```

`workers/my_worker.cpp` defines `iws::ui::compute::workers::my_worker::create()` returning a
`std::unique_ptr<ComputeWorker>`. See [`../cmake/IwsCompute.cmake`](../cmake/IwsCompute.cmake).
