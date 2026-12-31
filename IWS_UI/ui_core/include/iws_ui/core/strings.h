#pragma once
#include <cstddef>
#include <filesystem>
#include <string>
#include <string_view>

namespace iws::core {

// UTF-8 <-> std::filesystem::path (TECH 6.4). Never construct a path from narrow ANSI.
std::filesystem::path path_from_utf8(std::string_view utf8);
std::string path_to_utf8(const std::filesystem::path& path);

std::string to_lower(std::string_view s);
std::string to_upper(std::string_view s);
std::string trim(std::string_view s);
bool starts_with(std::string_view s, std::string_view prefix);
bool ends_with(std::string_view s, std::string_view suffix);
bool contains_ci(std::string_view haystack, std::string_view needle);
std::string replace_all(std::string_view s, std::string_view from, std::string_view to);
std::string ellipsize(std::string_view s, std::size_t max_chars);
std::string capitalize_first(std::string_view s);
// "chat_completions" -> "Chat completions"-like: first letter upper, underscores to spaces.
std::string humanize_token(std::string_view s);

std::string wide_to_utf8(const std::wstring& w);
std::wstring utf8_to_wide(std::string_view s);

} // namespace iws::core
