#include "iws_ui/markdown/markdown.h"

#include <algorithm>
#include <cctype>

#include "iws_ui/core/strings.h"

namespace iws::markdown {
namespace {

std::vector<std::string> split_lines(std::string_view source) {
  std::vector<std::string> lines;
  size_t start = 0;
  while (start <= source.size()) {
    size_t end = source.find('\n', start);
    if (end == std::string_view::npos) end = source.size();
    std::string line(source.substr(start, end - start));
    if (!line.empty() && line.back() == '\r') line.pop_back();
    lines.push_back(std::move(line));
    if (end == source.size()) break;
    start = end + 1;
  }
  return lines;
}

bool is_blank(const std::string& line) { return core::trim(line).empty(); }

int heading_level(const std::string& line) {
  size_t i = 0;
  while (i < line.size() && line[i] == '#') ++i;
  if (i == 0 || i > 6) return 0;
  if (i < line.size() && line[i] != ' ') return 0;
  return static_cast<int>(i);
}

bool is_thematic(const std::string& line) {
  const std::string t = core::trim(line);
  if (t.size() < 3) return false;
  const char c = t[0];
  if (c != '-' && c != '*' && c != '_') return false;
  for (const char ch : t) {
    if (ch != c && ch != ' ') return false;
  }
  return true;
}

bool list_marker(const std::string& line, bool& ordered, size_t& content_offset) {
  const size_t indent = line.find_first_not_of(' ');
  if (indent == std::string::npos) return false;
  const std::string_view rest(line.data() + indent, line.size() - indent);
  if (rest.size() >= 2 && (rest[0] == '-' || rest[0] == '*' || rest[0] == '+') && rest[1] == ' ') {
    ordered = false;
    content_offset = indent + 2;
    return true;
  }
  size_t digits = 0;
  while (digits < rest.size() && rest[digits] >= '0' && rest[digits] <= '9') ++digits;
  if (digits > 0 && digits + 1 < rest.size() && (rest[digits] == '.' || rest[digits] == ')') &&
      rest[digits + 1] == ' ') {
    ordered = true;
    content_offset = indent + digits + 2;
    return true;
  }
  return false;
}

bool is_table_separator(const std::string& line) {
  const std::string t = core::trim(line);
  if (t.find('|') == std::string::npos || t.find('-') == std::string::npos) return false;
  for (const char c : t) {
    if (c != '|' && c != '-' && c != ':' && c != ' ') return false;
  }
  return true;
}

std::vector<std::string> split_table_row(const std::string& line) {
  std::string t = core::trim(line);
  if (!t.empty() && t.front() == '|') t.erase(0, 1);
  if (!t.empty() && t.back() == '|') t.pop_back();
  std::vector<std::string> cells;
  std::string current;
  for (const char c : t) {
    if (c == '|') {
      cells.push_back(core::trim(current));
      current.clear();
    } else {
      current.push_back(c);
    }
  }
  cells.push_back(core::trim(current));
  return cells;
}

} // namespace

std::vector<Inline> parse_inlines(std::string_view text) {
  std::vector<Inline> out;
  Inline current;
  current.kind = Inline::Kind::Text;
  bool bold = false;
  bool italic = false;
  bool strike = false;

  auto flush = [&]() {
    if (!current.text.empty()) {
      current.bold = bold;
      current.italic = italic;
      current.strike = strike;
      out.push_back(current);
      current.text.clear();
    }
  };

  size_t i = 0;
  while (i < text.size()) {
    const char c = text[i];
    if (c == '\\' && i + 1 < text.size()) {
      current.text.push_back(text[i + 1]);
      i += 2;
      continue;
    }
    if (c == '`') {
      const size_t end = text.find('`', i + 1);
      if (end != std::string_view::npos) {
        flush();
        Inline code;
        code.kind = Inline::Kind::Code;
        code.text = std::string(text.substr(i + 1, end - i - 1));
        code.is_code = true;
        code.bold = bold;
        code.italic = italic;
        out.push_back(std::move(code));
        i = end + 1;
        continue;
      }
    }
    if (c == '*' && i + 1 < text.size() && text[i + 1] == '*') {
      flush();
      bold = !bold;
      i += 2;
      continue;
    }
    if (c == '~' && i + 1 < text.size() && text[i + 1] == '~') {
      flush();
      strike = !strike;
      i += 2;
      continue;
    }
    if (c == '*') {
      flush();
      italic = !italic;
      ++i;
      continue;
    }
    if ((c == '!' || c == '[')) {
      const bool is_image = c == '!';
      const size_t open = is_image ? i + 1 : i;
      if (open < text.size() && text[open] == '[') {
        const size_t close = text.find(']', open + 1);
        if (close != std::string_view::npos && close + 1 < text.size() && text[close + 1] == '(') {
          const size_t paren = text.find(')', close + 2);
          if (paren != std::string_view::npos) {
            flush();
            const std::string label(text.substr(open + 1, close - open - 1));
            const std::string href(text.substr(close + 2, paren - close - 2));
            if (is_image) {
              // INV 6: images render alt text only.
              Inline alt;
              alt.kind = Inline::Kind::Text;
              alt.text = label;
              out.push_back(std::move(alt));
            } else {
              Inline link;
              link.kind = Inline::Kind::Link;
              link.text = label;
              link.href = href;
              link.bold = bold;
              link.italic = italic;
              out.push_back(std::move(link));
            }
            i = paren + 1;
            continue;
          }
        }
      }
    }
    if (c == '<') {
      const size_t close = text.find('>', i + 1);
      if (close != std::string_view::npos) {
        const std::string inside(text.substr(i + 1, close - i - 1));
        if (core::starts_with(inside, "http://") || core::starts_with(inside, "https://")) {
          flush();
          Inline link;
          link.kind = Inline::Kind::Link;
          link.text = inside;
          link.href = inside;
          out.push_back(std::move(link));
          i = close + 1;
          continue;
        }
        // Raw HTML or other angle content: dropped (INV 6).
        if (inside.empty() || inside[0] == '/' || std::isalpha(static_cast<unsigned char>(inside[0]))) {
          flush();
          i = close + 1;
          continue;
        }
      }
    }
    current.text.push_back(c);
    ++i;
  }
  flush();

  // Merge adjacent text spans with identical flags.
  std::vector<Inline> merged;
  for (auto& span : out) {
    if (!merged.empty() && merged.back().kind == Inline::Kind::Text &&
        span.kind == Inline::Kind::Text && merged.back().bold == span.bold &&
        merged.back().italic == span.italic && merged.back().strike == span.strike) {
      merged.back().text += span.text;
    } else {
      merged.push_back(std::move(span));
    }
  }
  return merged;
}

std::vector<Block> parse(std::string_view source) {
  const std::vector<std::string> lines = split_lines(source);
  std::vector<Block> blocks;
  size_t i = 0;

  while (i < lines.size()) {
    const std::string& line = lines[i];
    if (is_blank(line)) {
      ++i;
      continue;
    }

    // Fenced code block
    const std::string trimmed = core::trim(line);
    if (core::starts_with(trimmed, "```")) {
      Block block;
      block.kind = Block::Kind::CodeBlock;
      block.lang = core::trim(trimmed.substr(3));
      ++i;
      while (i < lines.size() && !core::starts_with(core::trim(lines[i]), "```")) {
        block.text += lines[i];
        block.text.push_back('\n');
        ++i;
      }
      if (i < lines.size()) ++i;
      blocks.push_back(std::move(block));
      continue;
    }

    // Heading
    if (const int level = heading_level(line); level > 0) {
      Block block;
      block.kind = Block::Kind::Heading;
      block.level = level;
      block.text = core::trim(line.substr(static_cast<size_t>(level)));
      block.inlines = parse_inlines(block.text);
      blocks.push_back(std::move(block));
      ++i;
      continue;
    }

    // Thematic break
    if (is_thematic(line)) {
      Block block;
      block.kind = Block::Kind::ThematicBreak;
      blocks.push_back(std::move(block));
      ++i;
      continue;
    }

    // Block quote
    if (core::starts_with(core::trim(line), ">")) {
      std::string content;
      while (i < lines.size() && core::starts_with(core::trim(lines[i]), ">")) {
        std::string inner = core::trim(lines[i]).substr(1);
        if (!inner.empty() && inner.front() == ' ') inner.erase(0, 1);
        content += inner;
        content.push_back('\n');
        ++i;
      }
      Block block;
      block.kind = Block::Kind::Quote;
      block.text = content;
      block.inlines = parse_inlines(content);
      blocks.push_back(std::move(block));
      continue;
    }

    // List
    {
      bool ordered = false;
      size_t offset = 0;
      if (list_marker(line, ordered, offset)) {
        Block block;
        block.kind = Block::Kind::List;
        block.ordered = ordered;
        while (i < lines.size()) {
          bool item_ordered = false;
          size_t item_offset = 0;
          if (!list_marker(lines[i], item_ordered, item_offset)) break;
          std::string item = core::trim(lines[i].substr(item_offset));
          ++i;
          while (i < lines.size() && !is_blank(lines[i]) && lines[i].rfind("  ", 0) == 0) {
            item += " " + core::trim(lines[i]);
            ++i;
          }
          block.items.push_back(item);
          if (i < lines.size() && is_blank(lines[i])) {
            // A blank line ends the list unless the next line is another item.
            bool next_item_ordered = false;
            size_t next_offset = 0;
            if (i + 1 < lines.size() && list_marker(lines[i + 1], next_item_ordered, next_offset)) {
              ++i;
              continue;
            }
            break;
          }
        }
        blocks.push_back(std::move(block));
        continue;
      }
    }

    // Table (GFM)
    if (line.find('|') != std::string::npos && i + 1 < lines.size() && is_table_separator(lines[i + 1])) {
      Block block;
      block.kind = Block::Kind::Table;
      block.headers = split_table_row(line);
      const auto sep = split_table_row(lines[i + 1]);
      for (size_t c = 0; c < block.headers.size(); ++c) {
        int align = 0;
        if (c < sep.size()) {
          const std::string& cell = sep[c];
          const bool left = !cell.empty() && cell.front() == ':';
          const bool right = !cell.empty() && cell.back() == ':';
          if (left && right) align = 1;
          else if (right) align = 2;
        }
        block.align.push_back(align);
      }
      i += 2;
      while (i < lines.size() && !is_blank(lines[i]) && lines[i].find('|') != std::string::npos) {
        block.rows.push_back(split_table_row(lines[i]));
        ++i;
      }
      blocks.push_back(std::move(block));
      continue;
    }

    // Paragraph
    {
      Block block;
      block.kind = Block::Kind::Paragraph;
      std::string content;
      while (i < lines.size() && !is_blank(lines[i]) && !core::starts_with(core::trim(lines[i]), "```") &&
             heading_level(lines[i]) == 0 && !is_thematic(lines[i]) &&
             !core::starts_with(core::trim(lines[i]), ">")) {
        bool item_ordered = false;
        size_t item_offset = 0;
        if (list_marker(lines[i], item_ordered, item_offset)) break;
        if (!content.empty()) content.push_back('\n');
        content += lines[i];
        ++i;
      }
      block.text = content;
      block.inlines = parse_inlines(content);
      blocks.push_back(std::move(block));
    }
  }

  return blocks;
}

} // namespace iws::markdown
