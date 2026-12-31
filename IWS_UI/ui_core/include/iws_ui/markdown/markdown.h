#pragma once
#include <string>
#include <string_view>
#include <vector>

// In-house CommonMark subset + GFM extensions required by INV 6 (TECH 10.5).
// Raw HTML is dropped, images become alt text, no network access.
namespace iws::markdown {

struct Inline {
  enum class Kind { Text, Code, Strong, Emphasis, Strike, Link };
  Kind kind = Kind::Text;
  std::string text; // literal text, code content or link label
  std::string href; // for Link
  bool bold = false;
  bool italic = false;
  bool strike = false;
  bool is_code = false;
};

struct Block {
  enum class Kind { Paragraph, Heading, CodeBlock, Quote, List, Table, ThematicBreak };
  Kind kind = Kind::Paragraph;
  int level = 0;          // heading level 1..6
  bool ordered = false;   // list
  std::string text;       // paragraph source, code block content
  std::string lang;       // code fence language
  std::vector<Inline> inlines;
  std::vector<std::string> items; // list item sources
  std::vector<std::string> headers;
  std::vector<std::vector<std::string>> rows;
  std::vector<int> align; // 0 left, 1 center, 2 right
};

std::vector<Block> parse(std::string_view source);
std::vector<Inline> parse_inlines(std::string_view text);

} // namespace iws::markdown
