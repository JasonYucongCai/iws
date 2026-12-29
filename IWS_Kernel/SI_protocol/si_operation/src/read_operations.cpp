// si_operation/src/read_operations.cpp
// Read-only SI v4.0.0 operations: corpus info/listing, section reads, FTS search, Subsection 1.3 classification,
// 1.5/1.6 local maps, reader pages, graphs, SI_ID helpers (protocol Section 2.1), and Markdown/facsimile export.
// Linked to: register_all (operations.cpp); registers info, list, get, section, search, classification, local-map,
// reader-page, graph, parse-si-id, new-si-id, parse-markdown, export-markdown, extract-facsimiles.
#include <algorithm>
#include <initializer_list>
#include <map>
#include <optional>
#include <stdexcept>
#include <utility>
#include <vector>

#include "operation_common.hpp"
#include "si/core/classification.hpp"
#include "si/core/protocol.hpp"
#include "si/core/schema.hpp"
#include "si/core/text.hpp"
#include "si/core/zip.hpp"
#include "si/operation/document_store.hpp"
#include "si/operation/local_map.hpp"
#include "si/operation/markdown.hpp"

namespace si::operation::detail {

using si::core::arg_bool;
using si::core::arg_int;
using si::core::arg_optional_string;
using si::core::arg_string;
using si::core::Json;
using si::core::Operation;
using si::core::OperationContext;
using si::core::Registry;

namespace {

// Quotes each whitespace-separated term so user text cannot produce FTS5 syntax errors.
// Called by: `search` unless --raw true.
std::string fts_phrase_query(std::string_view text) {
    std::string query;
    std::string_view rest = text;
    while (!rest.empty()) {
        const auto start = rest.find_first_not_of(" \t\r\n");
        if (start == std::string_view::npos) break;
        rest.remove_prefix(start);
        const auto end = rest.find_first_of(" \t\r\n");
        const std::string_view term = rest.substr(0, end);
        rest = end == std::string_view::npos ? std::string_view() : rest.substr(end);
        if (!query.empty()) query += ' ';
        query += '"' + si::core::replace_all(std::string(term), "\"", "\"\"") + '"';
    }
    if (query.empty()) throw std::invalid_argument("query is empty");
    return query;
}

// JSON for one MapLink, with `exists` when its target SI_ID is in the corpus. Called by: links_json.
Json link_json(si::core::Database& db, const MapLink& link) {
    Json item = Json::object({{"kind", std::string(kind_name(link.kind))},
                              {"label", link.label},
                              {"href", link.href},
                              {"target", link.target.empty() ? Json() : Json(link.target)}});
    if (!link.note.empty()) item["note"] = link.note;
    if (!link.target.empty()) item["exists"] = find_si_id(db, link.target).has_value();
    return item;
}

// Parses a local-map section into a JSON link array. Called by: the `local-map` operation.
Json links_json(si::core::Database& db, std::string_view text) {
    Json items = Json::array();
    for (const auto& link : parse_local_map(text)) items.push_back(link_json(db, link));
    return items;
}

// reader-page safety limits: maximum rendered Markdown size and links followed per document / book index.
constexpr std::size_t kReaderMarkdownLimit = 512 * 1024;
constexpr std::size_t kReaderLinkLimit = 2048;

// Document id and title used for reader-page navigation and link targets.
struct ReaderEntry {
    std::string id;
    std::string title;
};

// JSON for an optional ReaderEntry (null when absent). Called by: reader_page.
Json entry_json(const std::optional<ReaderEntry>& entry) {
    if (!entry) return Json();
    return Json::object({{"id", entry->id}, {"title", entry->title}});
}

// Runs a (SI_ID, SI_Section_1_1) query with bound params and wraps the first row. Called by: resolve_reader_link, reader_page.
std::optional<ReaderEntry> entry_for(si::core::Database& db, std::string_view sql, std::initializer_list<std::string_view> params) {
    auto stmt = db.prepare(sql);
    int position = 0;
    for (const auto param : params) stmt.bind(++position, param);
    if (!stmt.step()) return std::nullopt;
    return ReaderEntry{stmt.column_text(0), si::core::first_line(stmt.column_text(1))};
}

// True when a '/'-separated path contains a `..` segment. Called by: resolve_reader_link.
bool has_parent_segment(std::string_view path) {
    while (!path.empty()) {
        const auto slash = path.find('/');
        if (path.substr(0, slash) == "..") return true;
        if (slash == std::string_view::npos) break;
        path.remove_prefix(slash + 1);
    }
    return false;
}

// Resolves a local-map link to a document of the same corpus: by SI_ID, then by source path relative to the
// linking document. Absolute, external, and parent-relative links never resolve.
// Called by: reader_page.
std::optional<ReaderEntry> resolve_reader_link(si::core::Database& db, std::string_view source_path, const MapLink& link) {
    std::string href = link.href;
    if (const auto cut = href.find_first_of("#?"); cut != std::string::npos) href.resize(cut);
    while (si::core::starts_with(href, "./")) href.erase(0, 2);
    if (href.empty() || href.find_first_of(":\\") != std::string::npos || href.front() == '/' || has_parent_segment(href)) {
        return std::nullopt;
    }
    if (!link.target.empty() && link.target.find('/') == std::string::npos) {
        if (const auto id = find_si_id(db, link.target)) {
            return entry_for(db, "SELECT SI_ID, SI_Section_1_1 FROM documents WHERE SI_ID = ?1", {*id});
        }
    }
    const auto slash = source_path.rfind('/');
    const std::string relative =
        slash == std::string_view::npos ? href : std::string(source_path.substr(0, slash + 1)) + href;
    return entry_for(db, "SELECT SI_ID, SI_Section_1_1 FROM documents WHERE source_path = ?1 OR source_path = ?2 LIMIT 1",
                     {relative, href});
}

// Builds the `reader-page` response: rendered Markdown, previous/next in book-index 1.5 order (title order when the
// document is not in the index), and resolvable 1.5/1.6 links. Called by: reader-page (IWS_System SI workbench reader).
Json reader_page(si::core::Database& db, const std::optional<std::string>& selector) {
    std::optional<std::string> index;
    {
        auto stmt = db.prepare("SELECT SI_ID FROM documents WHERE is_book_index <> 0 ORDER BY id_i LIMIT 1");
        if (stmt.step()) index = stmt.column_text(0);
    }
    std::string id;
    if (selector) {
        id = resolve_si_id(db, *selector);
    } else if (index) {
        id = *index;
    } else {
        auto stmt = db.prepare("SELECT SI_ID FROM documents ORDER BY SI_Section_1_1 COLLATE NOCASE, SI_ID LIMIT 1");
        if (!stmt.step()) throw std::runtime_error("Corpus has no documents");
        id = stmt.column_text(0);
    }
    const Document doc = load_document(db, id, false, false);
    const std::string markdown = render_markdown(doc, RenderOptions{});
    if (markdown.size() > kReaderMarkdownLimit) throw std::runtime_error("Document is too large for the reader: " + id);

    Json links = Json::array();
    std::size_t link_count = 0;
    for (const auto& [column, direction] : {std::pair{"SI_Section_1_5", "outgoing"}, std::pair{"SI_Section_1_6", "incoming"}}) {
        for (const auto& link : parse_local_map(doc.section(column))) {
            if (++link_count > kReaderLinkLimit) break;
            if (const auto target = resolve_reader_link(db, doc.source_path, link)) {
                links.push_back(Json::object({{"href", link.href},
                                              {"label", link.label},
                                              {"direction", std::string(direction)},
                                              {"target", entry_json(target)}}));
            }
        }
    }

    std::vector<ReaderEntry> contents;
    if (index) {
        const Document index_doc = load_document(db, *index, false, false);
        std::vector<std::string> seen{*index};
        for (const auto& link : parse_local_map(index_doc.section("SI_Section_1_5"))) {
            if (contents.size() >= kReaderLinkLimit) break;
            const auto target = resolve_reader_link(db, index_doc.source_path, link);
            if (!target || std::find(seen.begin(), seen.end(), target->id) != seen.end()) continue;
            seen.push_back(target->id);
            contents.push_back(*target);
        }
    }

    std::optional<ReaderEntry> previous;
    std::optional<ReaderEntry> next;
    const auto position = std::find_if(contents.begin(), contents.end(), [&](const ReaderEntry& e) { return e.id == doc.si_id; });
    if (index && *index == doc.si_id && !contents.empty()) {
        next = contents.front();
    } else if (position != contents.end()) {
        if (position == contents.begin()) {
            previous = ReaderEntry{*index, "Book index"};
        } else {
            previous = *(position - 1);
        }
        if (position + 1 != contents.end()) next = *(position + 1);
    } else {
        const std::string& title = doc.section("SI_Section_1_1");
        previous = entry_for(db,
                             "SELECT SI_ID, SI_Section_1_1 FROM documents WHERE (SI_Section_1_1 COLLATE NOCASE, SI_ID) < (?1, ?2) "
                             "ORDER BY SI_Section_1_1 COLLATE NOCASE DESC, SI_ID DESC LIMIT 1",
                             {title, doc.si_id});
        next = entry_for(db,
                         "SELECT SI_ID, SI_Section_1_1 FROM documents WHERE (SI_Section_1_1 COLLATE NOCASE, SI_ID) > (?1, ?2) "
                         "ORDER BY SI_Section_1_1 COLLATE NOCASE, SI_ID LIMIT 1",
                         {title, doc.si_id});
    }
    return Json::object({{"id", doc.si_id},
                         {"title", doc.title()},
                         {"markdown", markdown},
                         {"index", index ? Json(*index) : Json()},
                         {"previous", entry_json(previous)},
                         {"next", entry_json(next)},
                         {"links", std::move(links)}});
}

// Counts pending/classified/invalid Subsection 1.3 values and groups valid ones by ISCED-F code.
// Called by: `classification` without --si-id. Uses si::core::validate_classification against the Standards.
Json corpus_classification_summary(OperationContext& ctx, std::int64_t limit) {
    auto& db = database(ctx);
    const std::string pending_text = si::core::pending_classification_text();
    auto stmt = db.prepare("SELECT SI_ID, SI_Section_1_3 FROM documents ORDER BY id_i");
    std::int64_t total = 0, pending = 0, valid = 0, invalid = 0;
    std::map<std::string, std::int64_t> by_isced;
    Json invalid_items = Json::array();
    const si::core::Standards* standards = nullptr;
    while (stmt.step()) {
        ++total;
        const std::string text = stmt.column_text(1);
        if (si::core::trim(text) == si::core::trim(pending_text)) {
            ++pending;
            continue;
        }
        if (!standards) standards = &ctx.standards->get();
        const auto check = si::core::validate_classification(text, *standards);
        if (check.pending) ++pending;
        if (check.ok && !check.pending) {
            ++valid;
            ++by_isced[si::core::parse_classification(text).value.isced_f];
        } else if (!check.ok) {
            ++invalid;
            if (static_cast<std::int64_t>(invalid_items.size()) < limit) {
                invalid_items.push_back(Json::object({{"SI_ID", stmt.column_text(0)}, {"check", check.to_json()}}));
            }
        }
    }
    Json isced = Json::object();
    for (const auto& [code, count] : by_isced) isced[code] = count;
    return Json::object({{"documents", total},
                         {"pending", pending},
                         {"classified", valid},
                         {"invalid", invalid},
                         {"by_isced_f", std::move(isced)},
                         {"invalid_documents", std::move(invalid_items)}});
}

}  // namespace

// Registers the read-only operations below. Called by: register_all (operations.cpp).
void register_read_operations(Registry& registry) {
    // CLI `info` (no arguments): corpus path, metadata table, and counts of documents, book indexes, facsimiles,
    // pending 1.3 classifications, assets, preserved files, and processing runs.
    registry.add({"info", "Corpus metadata and document counts.", "", true, false, [](OperationContext& ctx, const Json&) {
                      auto& db = database(ctx);
                      Json metadata = Json::object();
                      for (const auto& [key, value] : si::core::all_metadata(db)) metadata[key] = value;
                      const std::string pending = si::core::pending_classification_text();
                      auto pending_stmt = db.prepare("SELECT count(*) FROM documents WHERE trim(SI_Section_1_3) = ?1");
                      pending_stmt.bind(1, si::core::trim(pending));
                      pending_stmt.step();
                      return Json::object(
                          {{"corpus_path", si::core::path_to_utf8(ctx.corpus_path)},
                           {"metadata", std::move(metadata)},
                           {"documents", db.scalar_int("SELECT count(*) FROM documents")},
                           {"book_index_documents", db.scalar_int("SELECT count(*) FROM documents WHERE is_book_index <> 0")},
                           {"documents_with_facsimiles",
                            db.scalar_int("SELECT count(*) FROM documents WHERE SI_Section_5_2 IS NOT NULL")},
                           {"pending_classification", pending_stmt.column_int(0)},
                           {"assets", db.scalar_int("SELECT count(*) FROM assets")},
                           {"preserved_files", db.scalar_int("SELECT count(*) FROM preserved_files")},
                           {"processing_runs", db.scalar_int("SELECT count(*) FROM processing_runs")}});
                  }});

    // CLI `list [--limit] [--offset] [--book-index]`: paged SI_ID/title/flags in id_i order.
    registry.add({"list", "List documents (SI_ID, title, flags).", "[--limit N] [--offset N] [--book-index true|false]",
                  true, false, [](OperationContext& ctx, const Json& args) {
                      auto& db = database(ctx);
                      const auto limit = std::clamp<std::int64_t>(arg_int(args, "limit", 50), 1, 10000);
                      const auto offset = std::max<std::int64_t>(arg_int(args, "offset", 0), 0);
                      std::string sql = "SELECT SI_ID, SI_Section_1_1, is_book_index, SI_Section_5_2 IS NOT NULL FROM documents";
                      const auto filter = arg_optional_string(args, "book_index");
                      if (filter) sql += arg_bool(args, "book_index", false) ? " WHERE is_book_index <> 0" : " WHERE is_book_index = 0";
                      sql += " ORDER BY id_i LIMIT ?1 OFFSET ?2";
                      auto stmt = db.prepare(sql);
                      stmt.bind(1, limit).bind(2, offset);
                      Json items = Json::array();
                      while (stmt.step()) {
                          items.push_back(Json::object({{"SI_ID", stmt.column_text(0)},
                                                        {"title", si::core::first_line(stmt.column_text(1))},
                                                        {"is_book_index", stmt.column_int(2) != 0},
                                                        {"has_facsimiles", stmt.column_int(3) != 0}}));
                      }
                      return Json::object({{"offset", offset}, {"limit", limit}, {"documents", std::move(items)}});
                  }});

    // CLI `get --si-id [--sections] [--include-original]`: selected sections via load_document + document_to_json.
    registry.add({"get", "Read a document's sections.", "--si-id ID [--sections 1.1,1.3,...] [--include-original true]",
                  true, false, [](OperationContext& ctx, const Json& args) {
                      auto& db = database(ctx);
                      const bool original = arg_bool(args, "include_original", false);
                      const Document doc = load_document(db, resolve_si_id(db, arg_string(args, "si_id")), false, original);
                      return document_to_json(doc, section_list(args, "sections"), original);
                  }});

    // CLI `section --si-id --section`: one text section (the 5.2 BLOB is rejected; use extract-facsimiles).
    registry.add({"section", "Read one section's text.", "--si-id ID --section 1.4", true, false,
                  [](OperationContext& ctx, const Json& args) {
                      auto& db = database(ctx);
                      const auto column = si::core::normalize_section_column(arg_string(args, "section"));
                      if (!column) throw std::invalid_argument("Unknown section: " + arg_string(args, "section"));
                      const auto* spec = si::core::find_section(*column);
                      if (spec->blob) throw std::invalid_argument("Section 5.2 is a BLOB; use extract-facsimiles");
                      const Document doc = load_document(db, resolve_si_id(db, arg_string(args, "si_id")), false, false);
                      return Json::object({{"SI_ID", doc.si_id},
                                           {"column", *column},
                                           {"number", std::string(spec->number)},
                                           {"heading", std::string(spec->heading)},
                                           {"value", doc.section(*column)}});
                  }});

    // CLI `search --query [--limit] [--raw]`: FTS5 query over documents_fts, bm25-ranked, with snippets.
    registry.add({"search", "Full-text search over titles, summaries, abstracts, and content.",
                  "--query TEXT [--limit N] [--raw true]", true, false, [](OperationContext& ctx, const Json& args) {
                      auto& db = database(ctx);
                      const std::string text = arg_string(args, "query");
                      const std::string query = arg_bool(args, "raw", false) ? text : fts_phrase_query(text);
                      const auto limit = std::clamp<std::int64_t>(arg_int(args, "limit", 20), 1, 500);
                      auto stmt = db.prepare(
                          "SELECT SI_ID, title, snippet(documents_fts, 2, '[', ']', '...', 24), bm25(documents_fts) "
                          "FROM documents_fts WHERE documents_fts MATCH ?1 ORDER BY bm25(documents_fts) LIMIT ?2");
                      stmt.bind(1, query).bind(2, limit);
                      Json hits = Json::array();
                      while (stmt.step()) {
                          hits.push_back(Json::object({{"SI_ID", stmt.column_text(0)},
                                                       {"title", si::core::first_line(stmt.column_text(1))},
                                                       {"snippet", stmt.column_text(2)}}));
                      }
                      return Json::object({{"query", query}, {"hits", std::move(hits)}});
                  }});

    // CLI `classification [--si-id] [--limit]`: one document's parsed and validated Subsection 1.3,
    // or corpus_classification_summary when --si-id is omitted.
    registry.add({"classification", "Subsection 1.3 of one document, or a corpus classification summary.",
                  "[--si-id ID] [--limit N]", true, false, [](OperationContext& ctx, const Json& args) {
                      auto& db = database(ctx);
                      const auto id = arg_optional_string(args, "si_id");
                      if (!id) return corpus_classification_summary(ctx, arg_int(args, "limit", 50));
                      const Document doc = load_document(db, resolve_si_id(db, *id), false, false);
                      const std::string& text = doc.section("SI_Section_1_3");
                      const auto parsed = si::core::parse_classification(text);
                      const auto check = si::core::validate_classification(text, ctx.standards->get());
                      return Json::object({{"SI_ID", doc.si_id},
                                           {"title", doc.title()},
                                           {"text", text},
                                           {"fields", si::core::classification_to_json(parsed.value)},
                                           {"check", check.to_json()}});
                  }});

    // CLI `local-map --si-id`: parsed outgoing (1.5) and incoming (1.6) links with target existence flags.
    registry.add({"local-map", "Outgoing (1.5) and incoming (1.6) local-map links of a document.", "--si-id ID", true,
                  false, [](OperationContext& ctx, const Json& args) {
                      auto& db = database(ctx);
                      const Document doc = load_document(db, resolve_si_id(db, arg_string(args, "si_id")), false, false);
                      return Json::object({{"SI_ID", doc.si_id},
                                           {"title", doc.title()},
                                           {"outgoing", links_json(db, doc.section("SI_Section_1_5"))},
                                           {"incoming", links_json(db, doc.section("SI_Section_1_6"))}});
                  }});

    // CLI `reader-page [--si-id]`: reader_page view used by the IWS_System SI workbench reader.
    registry.add({"reader-page", "Reader view of one document: v4 Markdown, book-index navigation, and resolved local-map links.",
                  "[--si-id ID]  (defaults to the book index, else the first document by title)", true, false,
                  [](OperationContext& ctx, const Json& args) {
                      return reader_page(database(ctx), arg_optional_string(args, "si_id"));
                  }});

    // CLI `graph --si-id [--depth] [--direction] [--kind]`: local-map graph via build_graph.
    registry.add({"graph", "Local-map graph around a document (depth 1-3).",
                  "--si-id ID [--depth 1-3] [--direction outgoing|incoming|both] [--kind source|content|all]", true, false,
                  [](OperationContext& ctx, const Json& args) {
                      GraphOptions options;
                      options.root = arg_string(args, "si_id");
                      options.depth = static_cast<int>(arg_int(args, "depth", 1));
                      options.direction = arg_optional_string(args, "direction").value_or("both");
                      options.kind = arg_optional_string(args, "kind").value_or("all");
                      return build_graph(database(ctx), options);
                  }});

    // CLI `parse-si-id --si-id` (no corpus): splits an SI_ID into its Section 2.1 parts via si::core::parse_si_id.
    registry.add({"parse-si-id", "Split an SI_ID into its Section 2.1 parts.", "--si-id ID", false, false,
                  [](OperationContext&, const Json& args) {
                      const auto parts = si::core::parse_si_id(si::core::strip_md_extension(arg_string(args, "si_id")));
                      return Json::object({{"valid", parts.valid},
                                           {"error", parts.error},
                                           {"hash32", parts.hash32},
                                           {"unique_sku", parts.unique_sku},
                                           {"date_stamp", parts.date_stamp},
                                           {"descriptor", parts.descriptor},
                                           {"random_number", parts.random_number},
                                           {"tree_index", parts.tree_index},
                                           {"warnings", string_array(parts.warnings)}});
                  }});

    // CLI `new-si-id --sku --category --sub-index` (no corpus): generates an SI_ID via si::core::new_si_id.
    registry.add({"new-si-id", "Generate a new SI_ID.", "--sku SKU --category NAME --sub-index NAME", false, false,
                  [](OperationContext&, const Json& args) {
                      return Json::object({{"SI_ID", si::core::new_si_id(arg_string(args, "sku"), arg_string(args, "category"),
                                                                         arg_string(args, "sub_index"))}});
                  }});

    // CLI `parse-markdown --path` (no corpus): parse_markdown on a file; returns columns, facsimile text, warnings.
    registry.add({"parse-markdown", "Parse an SI v4.0.0 Markdown file into section columns.", "--path FILE", false, false,
                  [](OperationContext&, const Json& args) {
                      const auto parsed = parse_markdown(si::core::read_text_file(si::core::utf8_to_path(arg_string(args, "path"))));
                      Json sections = Json::object();
                      for (const auto& [column, value] : parsed.sections) sections[column] = value;
                      return Json::object({{"filename", parsed.filename},
                                           {"sections", std::move(sections)},
                                           {"facsimile_text", parsed.facsimile_text},
                                           {"warnings", string_array(parsed.warnings)}});
                  }});

    // CLI `export-markdown --si-id [--output] [--inline-facsimiles]`: render_markdown, returned inline or written to a new file.
    registry.add({"export-markdown", "Render a document as SI v4.0.0 Markdown.",
                  "--si-id ID [--output FILE] [--inline-facsimiles true]", true, false,
                  [](OperationContext& ctx, const Json& args) {
                      auto& db = database(ctx);
                      RenderOptions options;
                      options.inline_facsimiles = arg_bool(args, "inline_facsimiles", false);
                      const Document doc =
                          load_document(db, resolve_si_id(db, arg_string(args, "si_id")), options.inline_facsimiles, false);
                      const std::string markdown = render_markdown(doc, options);
                      if (const auto output = arg_optional_string(args, "output")) {
                          si::core::write_new_file(si::core::utf8_to_path(*output), markdown);
                          return Json::object({{"SI_ID", doc.si_id}, {"output", *output},
                                               {"bytes", static_cast<std::int64_t>(markdown.size())}});
                      }
                      return Json::object({{"SI_ID", doc.si_id}, {"markdown", markdown}});
                  }});

    // CLI `extract-facsimiles --si-id --output`: unpacks the 5.2 stored-zip BLOB into a new or empty directory.
    registry.add({"extract-facsimiles", "Unpack the Subsection 5.2 BLOB into a new or empty directory.",
                  "--si-id ID --output DIR", true, false, [](OperationContext& ctx, const Json& args) {
                      auto& db = database(ctx);
                      const Document doc = load_document(db, resolve_si_id(db, arg_string(args, "si_id")), true, false);
                      if (!doc.facsimiles) throw std::runtime_error("Document has no Subsection 5.2 BLOB: " + doc.si_id);
                      const auto files = si::core::zip_extract(si::core::zip_read(*doc.facsimiles),
                                                               si::core::utf8_to_path(arg_string(args, "output")));
                      return Json::object({{"SI_ID", doc.si_id}, {"files", string_array(files)}});
                  }});
}

}  // namespace si::operation::detail
