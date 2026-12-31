#pragma once
#include <functional>
#include <string>
#include <string_view>

namespace iws::ui {

// Link policy of INV 6 (TECH 10.5).
struct LinkPolicy {
  // Return true when the href was handled locally (e.g. an SI document link).
  std::function<bool(std::string_view href)> local_links;
  // Called for http/https links when allow_external is true.
  std::function<void(std::string_view href)> open_external;
  bool allow_external = true;
};

// Stateful markdown view: set source, then draw every frame (TECH 10.5).
class MarkdownView {
 public:
  void set_source(std::string source);
  const std::string& source() const { return source_; }
  void set_link_policy(LinkPolicy policy) { policy_ = std::move(policy); }
  const LinkPolicy& link_policy() const { return policy_; }

  void draw(float wrap_width = 0.0f);
  // Draw markdown that is not stored in the view (chat messages, capability results).
  void draw_text(std::string_view source, float wrap_width = 0.0f);

 private:
  std::string source_;
  LinkPolicy policy_;
};

} // namespace iws::ui
