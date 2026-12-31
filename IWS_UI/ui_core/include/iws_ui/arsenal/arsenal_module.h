#pragma once
#include <filesystem>
#include <functional>
#include <memory>
#include <string>
#include <string_view>

#include "imgui.h"
#include "iws_ui/api/iws_api.h"
#include "iws_ui/core/job_queue.h"
#include "iws_ui/core/settings.h"
#include "iws_ui/theme/fonts.h"

// Arsenal module interface (TECH 11.1). One static library per arsenal (TECH 5.7, 11.3).
namespace iws::ui {

struct ArsenalDescriptor {
  std::string_view id;             // folder name, lower case: "x301_arsenal"
  std::string_view title;          // "X301"
  std::string_view arsenal_folder; // "IWS_Aresenal/x301_arsenal"
  std::string_view capability_id;  // IWS capability bound in INV 2.3, or ""
  std::string_view summary;        // one line for lists
  bool uses_docking = false;
};

struct ArsenalContext {
  core::JobQueue& jobs;
  core::Settings& settings;
  core::Timers& timers;
  theme::Fonts& fonts;
  api::IwsApi* iws_api = nullptr; // nullptr in standalone mode without a backend
  std::filesystem::path repo_root;
  std::function<void(std::string_view)> attach_to_chat; // shell only: "Open with agent"
  std::function<void()> request_redraw;
};

class ArsenalModule {
 public:
  virtual ~ArsenalModule() = default;
  virtual const ArsenalDescriptor& descriptor() const = 0;
  virtual void on_attach(ArsenalContext& ctx) = 0;
  virtual void draw(ImVec2 available) = 0;
  virtual void draw_menu() {}
  virtual void on_file_drop(const std::filesystem::path&) {}
  virtual bool can_close() { return true; }
  virtual void on_detach() {}
};

using ArsenalFactory = std::unique_ptr<ArsenalModule> (*)();

// Generic module skeleton used by arsenal folders that do not have their native views yet.
// Shows the arsenal scope and the backend pattern; never crashes when the backend is missing.
class GenericArsenalModule : public ArsenalModule {
 public:
  explicit GenericArsenalModule(ArsenalDescriptor descriptor, std::string backend_note = {})
      : descriptor_(descriptor), backend_note_(std::move(backend_note)) {}

  const ArsenalDescriptor& descriptor() const override { return descriptor_; }

  void on_attach(ArsenalContext& ctx) override { ctx_ = &ctx; }

  void draw(ImVec2 available) override;

 private:
  ArsenalDescriptor descriptor_;
  std::string backend_note_;
  ArsenalContext* ctx_ = nullptr;
};

} // namespace iws::ui
