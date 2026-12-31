#pragma once
#include <string>
#include <utility>
#include <vector>

namespace iws::ui::widgets {

// Two-column facts table (INV 1 Runtime card). Rows are label/value pairs.
void KeyValueTable(const std::vector<std::pair<std::string, std::string>>& rows);

} // namespace iws::ui::widgets
