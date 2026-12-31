#pragma once
#include <cstdint>
#include <filesystem>
#include <functional>
#include <memory>
#include <string>
#include <vector>

#include "iws_ui/management/compute_client.h"

// Supervised pool of compute processes (`iws_ui_compute`, `iws_ui_compute_<program>`, ...).
//
// Each process spec names an executable and its argv; the pool spawns it lazily on the first call
// for one of its worker ids, performs the `hello` handshake (protocol version, worker list), routes
// concurrent requests by id, restarts the process after a crash (bounded), and stops it cleanly on
// shutdown. Generic: a program configures its own process specs and worker ids.
namespace iws::ui::management {

struct ComputeProcessSpec {
  std::string name;                 // logical process name, e.g. "iws_api"
  std::filesystem::path executable; // compute host executable (e.g. .../iws_ui_compute.exe)
  std::vector<std::string> args;    // arguments after argv[0], e.g. {"--worker", "iws_api"}
  std::vector<std::string> worker_ids; // worker ids routed to this process; empty = {name}
  int max_restarts = 3;             // automatic restarts after a crash before giving up
  int startup_timeout_ms = 15000;   // spawn + hello handshake deadline
};

class ComputePool final : public ComputeClient {
 public:
  struct Stats {
    std::uint64_t requests = 0;
    std::uint64_t failures = 0;
    std::uint64_t timeouts = 0;
    std::uint64_t restarts = 0;
  };

  struct ProcessStatus {
    std::string name;
    bool running = false;
    bool gave_up = false;
    int restarts = 0;
    std::int64_t pid = 0;
    std::vector<std::string> worker_ids;
  };

  ComputePool();
  ~ComputePool() override;
  ComputePool(const ComputePool&) = delete;
  ComputePool& operator=(const ComputePool&) = delete;

  // Must be called before the first call()/start_all(). Thread-safe.
  void add_process(ComputeProcessSpec spec);

  // Starts every configured process now and performs its hello handshake.
  bool start_all();

  // Stops all processes (graceful shutdown message, then terminate/kill) and joins the reader
  // threads. Safe to call more than once. Call before the UI process exits.
  void shutdown();

  // ComputeClient
  bool available() const override;
  bool has_worker(std::string_view worker) const override;
  core::Result<core::json::Value> call(const ComputeCallOptions& options,
                                       const core::StopToken& stop = nullptr) override;

  std::vector<ProcessStatus> status() const;
  Stats stats() const;

  // Optional callback for unsolicited events (runs on the process reader thread).
  void set_event_callback(std::function<void(std::string_view, const core::json::Value&)> callback);

 private:
  struct Impl;
  std::unique_ptr<Impl> impl_;
};

} // namespace iws::ui::management
