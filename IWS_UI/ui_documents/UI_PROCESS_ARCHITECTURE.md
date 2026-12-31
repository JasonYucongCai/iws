# IWS UI — process architecture (UI process + compute processes)

| Field | Value |
|---|---|
| Date | 2026-12-30 |
| Code | `IWS_UI/ui_core/ui_management` (supervision, IPC, routing), `IWS_UI/ui_core/ui_compute` (worker framework, workers, `iws_ui_compute`), `IWS_UI/cmake/IwsCompute.cmake` |
| Executables | `iws_ui_core` (UI process, `IWS_UI/iws_ui/src/app/main.cpp`), `iws_ui_compute` (compute host, `IWS_UI/ui_core/ui_compute/src/host_main.cpp`) |
| Folder split (2026-12-30) | `ui_core/` holds the essential, reusable core (`ui_management`, `ui_compute`, generic `markdown` worker, the shared library); `iws_ui/` holds the IWS customization (shell, UI process executable, `iws_api` worker) |
| Related | [IWS_UI_TECHNICAL_SPECIFICATION.md](./IWS_UI_TECHNICAL_SPECIFICATION.md) §5.7–§5.8, §6.1–§6.3, §13, §15; [IWS_UI_RESTRUCTURE_PLAN.md](./IWS_UI_RESTRUCTURE_PLAN.md) Phase 10; [../ui_size/UI_SIZE_SCALING.md](../ui_size/UI_SIZE_SCALING.md) |

## 1. Why

The first working shell ran everything in one process and one thread: HTTP calls, JSON parsing,
markdown parsing, cookie handling, gadget/asset work and drawing. On a busy session that showed up
as an unresponsive window — a long HTTP wait or a large markdown document blocked the frame loop,
so scrolling and typing stuttered even though the work was not visual.

The rule now is:

> **The UI process only does what must happen on the UI thread** — window, input, layout, ImGui
> state and drawing. Everything else (HTTP to the IWS service, parsing, file and CPU work) runs in
> **compute processes** that the UI process supervises and can restart.

This is a general facility, not an IWS-only one: any program that links `ui_management` +
`ui_compute` (another front end, an arsenal host, a tool) configures its own process specs and
workers.

## 2. Processes

| Executable | Role | Owns |
|---|---|---|
| `iws_ui_core` (`iws_ui_core_<program>` for other programs) | **UI process** — window, input, layout, ImGui, drawing. Never blocks on I/O or parsing. | SDL window + GL context, ImGui context, `theme`, `Shell`, the `ComputePool`, render state |
| `iws_ui_compute` (`iws_ui_compute_<program>`) | **Compute host** — hosts one or more workers, speaks the compute protocol v1 on stdin/stdout. | HTTP client + session cookie (`iws_api`), markdown parser (`markdown`), future heavy workers |

```text
                     ┌──────────────────────────────────────────────┐
                     │ iws_ui_core  (UI process, UI thread)         │
  SDL events ──────► │  event loop → Shell::draw() → ImGui → GL     │
                     │      │                                        │
                     │      ├─ JobQueue completions (UI thread)      │
                     │      └─ ComputePool (ui_management)           │
                     │             │  JSON lines on stdio pipes      │
                     └─────────────┼─────────────────────────────────┘
                                   │
                     ┌─────────────▼──────────────┐   ┌─────────────────────────┐
                     │ iws_ui_compute  (host)      │   │ iws_ui_compute_<program>│
                     │  worker "iws_api"           │   │  program-specific       │
                     │  worker "markdown"          │   │  workers                │
                     └─────────────────────────────┘   └─────────────────────────┘
```

Multiple compute processes can be configured at once (one per worker group). The default IWS
configuration spawns one `iws_ui_compute --worker iws_api` process; the pool is created in
`iws_ui/src/app/main.cpp` and started before the shell:

```text
iws_ui_core --api http://127.0.0.1:8787 --launch-url <link>
  └─ ComputePool
       └─ spec "iws_api": iws_ui_compute.exe --worker iws_api   (worker id "iws_api")
```

## 3. The three modules

### 3.1 `ui_management` — supervision and IPC (UI-process side, library `iws_ui_management_lib`)

| Header | Contents |
|---|---|
| `iws_ui/management/compute_protocol.h` | Header-only protocol v1: `encode_request/result/error/event`, `decode(line)`, `ComputeMessage`, `kComputeProtocolVersion = 1`, `kComputeMaxLineBytes = 32 MiB` |
| `iws_ui/management/compute_client.h` | Abstract `ComputeClient` (`available`, `has_worker`, `call`), `ComputeCallOptions{worker, method, params, timeout_ms}`, error codes `UI_COMPUTE_UNAVAILABLE`, `UI_COMPUTE_START`, `UI_COMPUTE_CLOSED`, `UI_COMPUTE_TIMEOUT`, `UI_REQUEST_CANCELLED` |
| `iws_ui/management/compute_pool.h` | `ComputePool`: `add_process(ComputeProcessSpec)`, `start_all()`, `call(...)`, `shutdown()`, `status()`, `stats()`, `set_event_callback(...)` |

Behaviour (src/compute_pool.cpp):

- **Spawn**: `SDL_CreateProcess(argv, pipe_stdio=true)` (SDL3 process API; stdin/stdout pipes, stderr
  inherited). `SDL_GetProcessInput/Output` provide the `SDL_IOStream`s.
- **Handshake**: after spawn the pool sends `hello` and requires `protocol == 1`; the answer carries
  `pid`, `version` and the worker list. A failed handshake stops the process and marks the spec as
  given up.
- **Routing**: every request is addressed as `"<worker>.<method>"`; the pool maps worker ids to the
  process that hosts them, so callers just name the worker.
- **Concurrency**: one reader thread per process splits lines and resolves pending calls by request
  id (mutex + condition variable per call); writes are serialised per process. Any number of UI
  threads may call `call()` concurrently.
- **Timeouts / cancellation**: `ComputeCallOptions::timeout_ms` (default 30 s) and an optional
  `core::StopToken`; a timed-out or cancelled call returns `UI_COMPUTE_TIMEOUT` /
  `UI_REQUEST_CANCELLED` and is forgotten.
- **Crash handling**: when a process exits unexpectedly, all pending calls fail with
  `UI_COMPUTE_CLOSED`, the pool restarts it up to `max_restarts` (default 3) on the next call, then
  gives up (`status().gave_up`). `stats()` counts requests, failures, timeouts and restarts.
- **Shutdown**: `shutdown()` sends `{"method":"shutdown"}`, waits up to 1.5 s, then
  `SDL_KillProcess(force)` + `SDL_WaitProcess` + `SDL_DestroyProcess`. Idempotent.
- **Events**: unsolicited `{"event":"...","data":...}` lines reach `set_event_callback` (progress,
  logs) without being tied to a request.

Diagnostics are logged with `IWS_LOG_*` (`compute 'iws_api' started (pid ...)`).

### 3.2 `ui_compute` — worker framework (compute-process side, library `iws_ui_compute_host_lib`)

| Header | Contents |
|---|---|
| `iws_ui/compute/compute_worker.h` | `ComputeWorker` interface: `id()`, `methods()`, `on_start(args)`, `handle(method, params)`, `on_stop()`; `WorkerRegistration{id, factory}` |
| `iws_ui/compute/compute_registry.h` | `registered_workers()`, `find_worker(id)` — implemented by the generated `generated/compute_registry.cpp` |
| `iws_ui/compute/worker_host.h` | `WorkerHost(workers, threads=4)`: `start(args)`, `run()` (stdin line loop), `handle_request(line)` (synchronous, used by tests), `request_stop()`, `worker_ids()`, `methods_for(worker)` |

`iws_ui_compute` (`src/host_main.cpp`) command line:

| Flag | Meaning |
|---|---|
| `--worker <id>` (repeatable) | host only this worker (default: every registered worker) |
| `--workers a,b` | same, comma separated |
| `--all` | all registered workers |
| `--threads <n>` | worker threads (default 4) |
| `--list` | print the available workers/methods and exit (used by tests and `--check`) |
| `--help` | usage |
| `-- <args>` | arguments passed to `ComputeWorker::on_start` |

Built-in methods handled by the host itself: `hello` (protocol, pid, version, workers + methods),
`ping`, `shutdown`. Worker methods are `<worker>.<method>`. Requests run on a small thread pool so
one slow worker method does not block another. The host writes replies to stdout (mutex-protected
`fwrite`+`fflush`) and diagnostics to stderr only; on Windows it sets stdin/stdout to binary mode.

Workers shipped today:

| Worker id | Methods | Source | Notes |
|---|---|---|---|
| `markdown` | `parse` | `ui_core/ui_compute/workers/markdown_worker.cpp` | Markdown → JSON blocks/inlines (no ImGui); usable by any program |
| `iws_api` | `call` | `iws_ui/src/compute/iws_api_worker.cpp` | IWS local service HTTP client + session cookie; used by the shell through `ComputeApiTransport` |

### 3.3 `cmake/IwsCompute.cmake` — registration and hosts

```cmake
iws_add_compute_worker(
  ID      markdown                      # worker id == method prefix "markdown.parse"
  SOURCES workers/markdown_worker.cpp   # must define workers::<id>::create() unless FACTORY is given
  FACTORY other::factory                # optional fully qualified factory
  LIBS    iws_ui_widgets_lib            # optional extra libraries
  INCLUDES <dirs>)

iws_generate_compute_registry()         # after all workers; writes generated/compute_registry.cpp
iws_add_compute_host(TARGET iws_ui_compute [WORKERS markdown iws_api])
```

`iws_add_compute_host` builds an executable from `ui_compute/src/host_main.cpp` + the generated
registry + the selected worker libraries. Without `WORKERS` all registered workers are linked; with
`WORKERS` only the listed ones (smaller per-program host, e.g. `iws_ui_compute_iws`). Registration
is explicit (no static initialisers), because the linker drops static-library initialisers.

## 4. Wire protocol v1

One JSON object per line (`\n`), UTF-8, on the compute process's stdin/stdout.

```json
// request  (UI process -> compute)
{"v":1,"id":17,"method":"iws_api.call","params":{"method":"GET","path":"/api/v1/runtime","base":"http://127.0.0.1:8787","timeout":30}}

// result   (compute -> UI process)
{"v":1,"id":17,"ok":true,"result":{...}}

// error    (compute -> UI process)
{"v":1,"id":17,"ok":false,"error":{"code":"API_RESPONSE_INVALID","message":"...","http_status":503}}

// event    (compute -> UI process, unsolicited)
{"v":1,"event":"progress","data":{"percent":40}}
```

Rules:

- `id` is chosen by the client (`ComputePool` increments an atomic counter); replies echo it.
- `method` is `<worker>.<method>`; the built-ins are `hello`, `ping`, `shutdown`.
- Errors reuse the `iws::core::Error` shape (`code`, `message`, optional `http_status`), so an API
  error keeps its HTTP status across the process boundary.
- Limits: a line longer than `kComputeMaxLineBytes` (32 MiB) is dropped with a warning.
- The protocol is versioned; `hello` reports `protocol`, and a mismatch is fatal for that process
  (the UI falls back instead of mis-parsing).

## 5. How the IWS shell uses it

### 5.1 API transport without a dependency cycle

`iws_ui_core_lib` (HTTP, JSON, `IwsApi`) must not depend on `ui_management`, which in turn links
`iws_ui_core_lib`. The dependency is therefore inverted with a small interface in
`ui_core/include/iws_ui/api/iws_api.h`:

```cpp
class IwsApiTransport {
 public:
  virtual void set_base(const net::Url& base) = 0;
  virtual core::Result<json::Value> call(const std::string& method, const std::string& path,
                                         const json::Value* body, int timeout_seconds,
                                         const core::StopToken& token) = 0;
};
```

`IwsApi::set_transport(ptr)` installs it; `IwsApi::call()` / `call_void()` forward to it when set and
otherwise use the in-process `HttpClient`. The implementation lives in the shell:
`iws_ui/src/shell/compute_transport.{h,cpp}` (`ComputeApiTransport`) turns every API request into
`iws_api.call {method, path, base, timeout, body?}` on the pool. `Shell`'s constructor installs it
when the pool has an `iws_api` worker, so the whole application (auth, sessions, chat, runtime,
capabilities, SI) runs its HTTP traffic in the compute process without changing a single call site.

The session cookie lives in the `iws_api` worker (`net::CookieJar` is now thread-safe for the
worker's concurrent requests). It is never logged and never written to disk (TECH §6.6, §16).

### 5.2 Fallback when no compute host is available

If the compute executable is missing, `--no-compute` is given, or the handshake fails, `main()`
logs `compute processes disabled: in-process mode` and the shell uses its in-process `HttpClient`.
The UI therefore still starts on a machine where only `iws_ui_core` was copied, and unit tests that
do not want a subprocess stay simple.

At exit the pool stats are logged (`compute pool: N requests, 0 failures, ...`), which makes it
easy to confirm that requests really crossed the process boundary.

### 5.3 What stays in the UI thread, and why

- **Drawing, layout, input, ImGui state** — mandatory (TECH §6.3 hard rule).
- **`MarkdownView`** parses markdown for the transcript every frame in the old code. It now keeps a
  64-entry parse cache keyed by source content (`src/markdown/markdown_view.cpp`), so redrawing an
  unchanged message costs nothing. The `markdown` worker (`markdown.parse`) offers the same parse
  out-of-process for programs that need large documents parsed ahead of time.
- **Small, bounded state machines** (timers, view switches) stay local; nothing that can block.

## 6. Adding a worker or a compute process (other programs)

1. Implement `iws::ui::compute::ComputeWorker` (id, methods, `handle`) in your program's sources.
   `handle` runs on a host thread: make it thread-safe.
2. In CMake: `iws_add_compute_worker(ID <id> SOURCES ... LIBS ...)`, then
   `iws_generate_compute_registry()` and `iws_add_compute_host(TARGET <your_host> WORKERS <id>)`
   (or link your worker into the existing `iws_ui_compute`).
3. In the UI process: create a `management::ComputePool`, `add_process({name, <your_host>, {"--worker", "<id>"}, {"<id>"}})`,
   `start_all()`, then call `pool.call({worker, "<id>.<method>", params, timeout})` — typically from
   a `JobQueue` job, with the completion handled on the UI thread as usual.
4. Call `pool.shutdown()` before `main()` returns.

Ship `<your_host>` next to your UI executable so the default lookup finds it; otherwise pass
`--compute <path>` or set `IWS_UI_COMPUTE`.

## 7. Tests

| Test | What it proves |
|---|---|
| `iws_ui_compute_tests` (`ui_tests/core/test_compute.cpp`, CTest label `core`) | Protocol encode/decode (request, result, error with `http_status`, event, invalid lines); `WorkerHost` built-ins and worker dispatch (`hello`, `ping`, `<worker>.<method>`, error code propagation, unknown worker/method, `shutdown`); `ComputePool` against the **real** `iws_ui_compute` executable: start, handshake, `markdown.parse` round trip, unknown worker error, stats, shutdown/idempotence |
| `IWS_System/system_tests/test_ui_binary.py` | `iws_ui_compute --list` lists `iws_api` and `markdown`; `iws_ui_core --help` documents `--compute`, `--no-compute`, `--compute-workers`, `--scale` |
| `IWS_System/system_tests/test_system_assets.py` | The three modules exist in the tree (`ui_management`, `ui_compute`, `IwsCompute.cmake`, `IWS_UI/ui_size`) |

Manual end-to-end check (recorded 2026-12-30): with `iws-system serve` running and the UI signed
in through a launch link, `iws_ui_core` logs
`compute 'iws_api' started (pid ...)` and at exit
`compute pool: 6 requests, 0 failures, 0 timeouts, 0 restarts`; the window shows the live runtime
panel and session list. With `--no-compute` the same run logs `in-process mode` and
`compute pool: 0 requests`.

## 8. Limits and future work

- The pool is request/reply and event based; there is no streaming/chunked push yet (a worker that
  streams would emit `event` messages with its own correlation field).
- Compute processes are not sandboxed or resource-capped beyond the per-call timeout and the restart
  limit (TECH §16: loopback only, no network exposure).
- Only the API transport and the markdown worker are remote today; moving more work (SI document
  rendering, graph layouts, image decoding) is a matter of writing a worker and calling it from a
  `JobQueue` job — the shell already expects results to arrive on the UI thread.
- The pool does not yet share one process between several programs launched together; per-program
  hosts (`iws_ui_compute_<program>`) are the intended unit.
