#include <string>

#include "imgui.h"
#include "iws_ui/markdown/markdown.h"
#include "iws_ui/markdown/markdown_view.h"
#include "ui_driver.h"
#include "iws_test.h"

using namespace iws::markdown;

IWS_TEST(markdown, parses_headings_and_paragraphs) {
  const auto blocks = parse("# Title\n\nHello **world** and `code`.\n");
  IWS_REQUIRE(blocks.size() >= 2);
  IWS_CHECK(blocks[0].kind == Block::Kind::Heading);
  IWS_CHECK_EQ(blocks[0].level, 1);
  IWS_CHECK_EQ(blocks[0].text, std::string("Title"));
  const auto inlines = parse_inlines("Hello **world** and `code`.");
  bool saw_bold = false;
  bool saw_code = false;
  for (const auto& inl : inlines) {
    if (inl.kind == Inline::Kind::Text && inl.bold) saw_bold = true;
    if (inl.kind == Inline::Kind::Code) saw_code = true;
  }
  IWS_CHECK(saw_bold);
  IWS_CHECK(saw_code);
}

IWS_TEST(markdown, parses_fenced_code_and_quote_and_rule) {
  const auto blocks = parse("```cpp\nint x = 1;\n```\n\n> quoted line\n\n---\n");
  IWS_REQUIRE(blocks.size() >= 3);
  IWS_CHECK(blocks[0].kind == Block::Kind::CodeBlock);
  IWS_CHECK_EQ(blocks[0].lang, std::string("cpp"));
  IWS_CHECK(blocks[0].text.find("int x = 1;") != std::string::npos);
  IWS_CHECK(blocks[1].kind == Block::Kind::Quote);
  IWS_CHECK(blocks[1].text.find("quoted line") != std::string::npos);
  IWS_CHECK(blocks[2].kind == Block::Kind::ThematicBreak);
}

IWS_TEST(markdown, parses_ordered_and_unordered_lists) {
  const auto unordered = parse("- first\n- second\n");
  IWS_REQUIRE(!unordered.empty());
  IWS_CHECK(unordered[0].kind == Block::Kind::List);
  IWS_CHECK(!unordered[0].ordered);
  IWS_CHECK_EQ(unordered[0].items.size(), static_cast<size_t>(2));

  const auto ordered = parse("1. one\n2. two\n");
  IWS_REQUIRE(!ordered.empty());
  IWS_CHECK(ordered[0].kind == Block::Kind::List);
  IWS_CHECK(ordered[0].ordered);
  IWS_CHECK_EQ(ordered[0].items.size(), static_cast<size_t>(2));
}

IWS_TEST(markdown, gfm_table_is_parsed) {
  const auto blocks = parse("| A | B |\n|---|:--:|\n| 1 | 2 |\n");
  IWS_REQUIRE(!blocks.empty());
  IWS_CHECK(blocks[0].kind == Block::Kind::Table);
  IWS_CHECK_EQ(blocks[0].headers.size(), static_cast<size_t>(2));
  IWS_CHECK_EQ(blocks[0].rows.size(), static_cast<size_t>(1));
  IWS_CHECK_EQ(blocks[0].align[1], 1);
}

IWS_TEST(markdown, drops_raw_html_and_renders_alt_text) {
  const auto inlines = parse_inlines("a <b>x</b> ![alt text](image.png)");
  std::string text;
  for (const auto& inl : inlines) text += inl.text;
  IWS_CHECK(text.find("<b>") == std::string::npos);
  IWS_CHECK(text.find("alt text") != std::string::npos);
  IWS_CHECK(text.find("image.png") == std::string::npos);
}

IWS_TEST(markdown, link_spans_are_marked) {
  const auto inlines = parse_inlines("see [docs](https://example.test)");
  bool found = false;
  for (const auto& inl : inlines) {
    if (inl.kind == Inline::Kind::Link) {
      found = inl.text == "docs" && inl.href == "https://example.test";
    }
  }
  IWS_CHECK(found);
}

IWS_TEST(markdown, strike_and_emphasis_marks) {
  const auto inlines = parse_inlines("~~gone~~ *soft*");
  bool saw_strike = false;
  bool saw_italic = false;
  for (const auto& inl : inlines) {
    if (inl.text == "gone" && inl.strike) saw_strike = true;
    if (inl.text == "soft" && inl.italic) saw_italic = true;
  }
  IWS_CHECK(saw_strike);
  IWS_CHECK(saw_italic);
}

// ---------------------------------------------------------------------------
// MarkdownView renders every block kind headless and reports local links
// ---------------------------------------------------------------------------
IWS_TEST(markdown, markdown_view_renders_all_blocks) {
  iws_test::UiDriver driver;
  iws::ui::MarkdownView view;
  int local_link_calls = 0;
  view.set_link_policy(iws::ui::LinkPolicy{
      [&](std::string_view href) {
        (void)href;
        ++local_link_calls;
        return false;
      },
      [](std::string_view) {},
      true,
  });
  view.set_source("# Heading\n\nA paragraph with **bold**, *italic*, `code` and ~~strike~~.\n\n"
                  "- item one\n- item two\n\n1. first\n2. second\n\n> quote\n\n"
                  "```\ncode block\n```\n\n| A | B |\n|---|---:|\n| 1 | 2 |\n\n---\n\n"
                  "[docs](https://example.test)\n");
  driver.frames(3, [&]() {
    ImGui::Begin("markdown");
    view.draw(600.0f);
    ImGui::End();
  });
  IWS_CHECK_EQ(local_link_calls, 0); // no link clicked
  IWS_CHECK(view.source().find("# Heading") != std::string::npos);
}
