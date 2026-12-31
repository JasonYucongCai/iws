#pragma once

namespace iws::ui::widgets {

enum class BannerKind { Error, Info };

// Error/info banner (role=alert equivalent: also logged and probe kind "alert").
void Banner(const char* text, BannerKind kind = BannerKind::Error);

} // namespace iws::ui::widgets
