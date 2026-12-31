#include "iws_ui/markdown/markdown_view.h"

#include <cstddef>
#include <list>
#include <unordered_map>
#include <vector>

#include "iws_ui/core/strings.h"
#include "iws_ui/markdown/markdown.h"
#include "iws_ui/theme/fonts.h"
#include "iws_ui/theme/theme.h"
#include "iws_ui/theme/tokens.h"
#include "iws_ui/widgets/rich_text.h"

namespace iws::ui {
namespace {

std::vector<widgets::RichSpan> to_spans(const std::vector<markdown::Inline>& inlines, int heading,
                                        ImU32 base_color) {
  std::vector<widgets::RichSpan> spans;
  for (const auto& inl : inlines) {
    widgets::RichSpan span;
    span.text = inl.text;
    span.color = base_color;
    span.bold = inl.bold || inl.kind == markdown::Inline::Kind::Strong;
    span.italic = inl.italic;
    span.strikethrough = inl.strike || inl.kind == markdown::Inline::Kind::Strike;
    span.code = inl.kind == markdown::Inline::Kind::Code;
    span.link = inl.kind == markdown::Inline::Kind::Link;
    span.heading = heading;
    if (span.code) span.color = theme::colors::green_deep;
    spans.push_back(std::move(span));
  }
  return spans;
}

// Parse cache: chat transcripts redraw the same messages every frame and re-parsing them on the UI
// thread was a measurable cost (TECH §6.2 single-threaded UI loop). Entries are keyed by a hash of
// the source and verified by content; std::list keeps block addresses stable while evicting.
class ParseCache {
 public:
  const std::vector<markdown::Block>& blocks(std::string_view source) {
    const std::size_t key = hash_source(source);
    auto found = index_.find(key);
    if (found != index_.end()) {
      auto entry = found->second;
      if (entry->source.size() == source.size() &&
          entry->source.compare(0, entry->source.size(), source.data(), source.size()) == 0) {
        entries_.splice(entries_.begin(), entries_, entry); // touch: most recent first
        return entry->blocks;
      }
    }

    Entry entry;
    entry.source.assign(source);
    entry.blocks = markdown::parse(source);
    entries_.push_front(std::move(entry));
    index_[key] = entries_.begin();
    while (entries_.size() > kMaxEntries) {
      const Entry& oldest = entries_.back();
      index_.erase(hash_source(oldest.source));
      entries_.pop_back();
    }
    return entries_.front().blocks;
  }

 private:
  struct Entry {
    std::string source;
    std::vector<markdown::Block> blocks;
  };
  static constexpr std::size_t kMaxEntries = 64;

  static std::size_t hash_source(std::string_view text) {
    std::size_t hash = 1469598103934665603ull;
    for (const unsigned char byte : text) {
      hash ^= static_cast<std::size_t>(byte);
      hash *= 1099511628211ull;
    }
    return hash;
  }

  std::list<Entry> entries_;
  std::unordered_map<std::size_t, std::list<Entry>::iterator> index_;
};

ParseCache& parse_cache() {
  static ParseCache cache; // UI thread only, like the rest of the drawing code
  return cache;
}

} // namespace

void MarkdownView::set_source(std::string source) { source_ = std::move(source); }

void MarkdownView::draw(float wrap_width) { draw_text(source_, wrap_width); }

void MarkdownView::draw_text(std::string_view source, float wrap_width) {
  const std::vector<markdown::Block>& blocks = parse_cache().blocks(source);
  const float width = wrap_width > 0.0f ? wrap_width : ImGui::GetContentRegionAvail().x;

  auto handle_link = [&](const std::vector<markdown::Inline>& inlines, int clicked) {
    if (clicked < 0 || clicked >= static_cast<int>(inlines.size())) return;
    const auto& inl = inlines[static_cast<std::size_t>(clicked)];
    if (inl.kind != markdown::Inline::Kind::Link) return;
    const std::string href = inl.href;
    if (policy_.local_links && policy_.local_links(href)) return;
    if (policy_.allow_external &&
        (core::starts_with(href, "http://") || core::starts_with(href, "https://")) &&
        policy_.open_external) {
      policy_.open_external(href);
    }
  };

  for (const auto& block : blocks) {
    switch (block.kind) {
      case markdown::Block::Kind::Heading: {
        const auto spans = to_spans(block.inlines, block.level, theme::colors::ink);
        widgets::RichText(spans, width);
        break;
      }
      case markdown::Block::Kind::Paragraph: {
        const auto spans = to_spans(block.inlines, 0, theme::colors::ink);
        const int clicked = widgets::RichText(spans, width);
        handle_link(block.inlines, clicked);
        break;
      }
      case markdown::Block::Kind::CodeBlock: {
        ImGui::PushStyleColor(ImGuiCol_ChildBg, ImGui::ColorConvertU32ToFloat4(theme::colors::pre_bg));
        if (ImGui::BeginChild(("##code" + std::to_string(block.text.size())).c_str(), ImVec2(width, 0),
                              ImGuiChildFlags_Borders | ImGuiChildFlags_AutoResizeY)) {
          ImGui::PushFont(theme::fonts().mono, theme::kMonoSize);
          ImGui::TextUnformatted(block.text.c_str());
          ImGui::PopFont();
        }
        ImGui::EndChild();
        ImGui::PopStyleColor();
        break;
      }
      case markdown::Block::Kind::Quote: {
        ImGui::Indent(theme::dp(10));
        ImGui::PushStyleColor(ImGuiCol_Text, ImGui::ColorConvertU32ToFloat4(theme::colors::muted));
        ImGui::TextUnformatted(block.text.c_str());
        ImGui::PopStyleColor();
        ImGui::Unindent(theme::dp(10));
        break;
      }
      case markdown::Block::Kind::List: {
        int index = 0;
        for (const auto& item : block.items) {
          ++index;
          const std::string prefix = block.ordered ? std::to_string(index) + ". " : "\xE2\x80\xA2 ";
          ImGui::TextUnformatted(prefix.c_str());
          ImGui::SameLine();
          const auto inlines = markdown::parse_inlines(item);
          const auto spans = to_spans(inlines, 0, theme::colors::ink);
          const int clicked = widgets::RichText(spans, width - theme::dp(24));
          handle_link(inlines, clicked);
        }
        break;
      }
      case markdown::Block::Kind::Table: {
        const int columns = static_cast<int>(block.headers.size());
        if (columns <= 0) break;
        if (ImGui::BeginTable(("##mdtable" + std::to_string(block.rows.size()) + "_" +
                               std::to_string(block.headers.size())).c_str(),
                              columns,
                              ImGuiTableFlags_Borders | ImGuiTableFlags_RowBg |
                                  ImGuiTableFlags_SizingStretchProp | ImGuiTableFlags_ScrollX)) {
          for (const auto& header : block.headers) {
            ImGui::TableSetupColumn(header.c_str(), ImGuiTableColumnFlags_WidthStretch);
          }
          ImGui::TableHeadersRow();
          for (const auto& row : block.rows) {
            ImGui::TableNextRow();
            for (int c = 0; c < columns; ++c) {
              ImGui::TableNextColumn();
              if (c < static_cast<int>(row.size())) {
                ImGui::TextUnformatted(row[static_cast<std::size_t>(c)].c_str());
              }
            }
          }
          ImGui::EndTable();
        }
        break;
      }
      case markdown::Block::Kind::ThematicBreak:
        ImGui::Separator();
        break;
    }
    ImGui::Spacing();
  }
}

} // namespace iws::ui
