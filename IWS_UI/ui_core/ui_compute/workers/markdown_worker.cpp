// Generic "markdown" compute worker: parses markdown into the block/inline AST as JSON.
//
// Methods:
//   markdown.parse { "source": "<markdown>" }
//     -> { "blocks": [ { "kind": "paragraph|heading|code|quote|list|table|rule",
//                        "level": <int>, "text": "...", "lang": "...",
//                        "inlines": [ { "kind": "text|code|strong|emphasis|strike|link",
//                                       "text": "...", "href": "...", "bold": <bool>, ... } ],
//                        "items": ["..."], "headers": ["..."], "rows": [["..."]], "align": [<int>] } ] }
//
// The worker is program-neutral (it only needs the in-house markdown parser), so any program using
// ui_core can offload markdown parsing through the compute pool.
#include <string>

#include "iws_ui/compute/compute_worker.h"
#include "iws_ui/markdown/markdown.h"

namespace iws::ui::compute::workers::markdown {

namespace {

using core::json::Value;

Value inlines_to_json(const std::vector<iws::markdown::Inline>& inlines) {
  Value list = Value::array();
  for (const auto& inline_item : inlines) {
    Value item = Value::object();
    switch (inline_item.kind) {
      case iws::markdown::Inline::Kind::Text: item.set("kind", "text"); break;
      case iws::markdown::Inline::Kind::Code: item.set("kind", "code"); break;
      case iws::markdown::Inline::Kind::Strong: item.set("kind", "strong"); break;
      case iws::markdown::Inline::Kind::Emphasis: item.set("kind", "emphasis"); break;
      case iws::markdown::Inline::Kind::Strike: item.set("kind", "strike"); break;
      case iws::markdown::Inline::Kind::Link: item.set("kind", "link"); break;
    }
    item.set("text", inline_item.text);
    if (!inline_item.href.empty()) item.set("href", inline_item.href);
    item.set("bold", inline_item.bold);
    item.set("italic", inline_item.italic);
    item.set("strike", inline_item.strike);
    item.set("is_code", inline_item.is_code);
    list.push_back(std::move(item));
  }
  return list;
}

Value block_to_json(const iws::markdown::Block& block) {
  Value item = Value::object();
  const char* kind = "paragraph";
  switch (block.kind) {
    case iws::markdown::Block::Kind::Paragraph: kind = "paragraph"; break;
    case iws::markdown::Block::Kind::Heading: kind = "heading"; break;
    case iws::markdown::Block::Kind::CodeBlock: kind = "code"; break;
    case iws::markdown::Block::Kind::Quote: kind = "quote"; break;
    case iws::markdown::Block::Kind::List: kind = "list"; break;
    case iws::markdown::Block::Kind::Table: kind = "table"; break;
    case iws::markdown::Block::Kind::ThematicBreak: kind = "rule"; break;
  }
  item.set("kind", kind);
  if (block.kind == iws::markdown::Block::Kind::Heading) {
    item.set("level", static_cast<std::int64_t>(block.level));
  }
  if (!block.text.empty()) item.set("text", block.text);
  if (!block.lang.empty()) item.set("lang", block.lang);
  if (!block.inlines.empty()) item.set("inlines", inlines_to_json(block.inlines));
  if (!block.items.empty()) {
    Value items = Value::array();
    for (const auto& entry : block.items) items.push_back(Value(entry));
    item.set("items", std::move(items));
    item.set("ordered", block.ordered);
  }
  if (!block.headers.empty()) {
    Value headers = Value::array();
    for (const auto& entry : block.headers) headers.push_back(Value(entry));
    item.set("headers", std::move(headers));
    Value rows = Value::array();
    for (const auto& row : block.rows) {
      Value cells = Value::array();
      for (const auto& cell : row) cells.push_back(Value(cell));
      rows.push_back(std::move(cells));
    }
    item.set("rows", std::move(rows));
    Value align = Value::array();
    for (const int value : block.align) align.push_back(Value(static_cast<std::int64_t>(value)));
    item.set("align", std::move(align));
  }
  return item;
}

class MarkdownWorker final : public ComputeWorker {
 public:
  std::string_view id() const override { return "markdown"; }

  std::vector<std::string> methods() const override { return {"parse"}; }

  core::Result<Value> handle(std::string_view method, const Value& params) override {
    if (method != "parse") {
      return core::Error{"UI_COMPUTE_UNKNOWN_METHOD",
                         "markdown has no method '" + std::string(method) + "'", 0};
    }
    const Value* source = params.find("source");
    const std::string text = (source && source->is_string()) ? source->as_string() : std::string();
    const auto blocks = iws::markdown::parse(text);
    Value result = Value::object();
    Value list = Value::array();
    for (const auto& block : blocks) list.push_back(block_to_json(block));
    result.set("blocks", std::move(list));
    result.set("block_count", static_cast<std::int64_t>(blocks.size()));
    return result;
  }
};

} // namespace

std::unique_ptr<ComputeWorker> create() { return std::make_unique<MarkdownWorker>(); }

} // namespace iws::ui::compute::workers::markdown
