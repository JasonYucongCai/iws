// si_operation/src/write_operations.cpp
// Mutating SI v4.0.0 operations: corpus creation, document creation/import, section and Subsection 1.3 writes,
// append-only Section 4 runs, Subsection 5.2 facsimile BLOBs, and 1.5/1.6 local-map links (each in a transaction).
// Linked to: register_all (operations.cpp), document_store, markdown, local_map; registers create-corpus, create-document,
// set-section, set-classification, append-run, set-facsimiles, add-local-map-entry, import-markdown.
#include <filesystem>
#include <map>
#include <optional>
#include <stdexcept>

#include "operation_common.hpp"
#include "si/core/classification.hpp"
#include "si/core/crypto.hpp"
#include "si/core/file_map.hpp"
#include "si/core/protocol.hpp"
#include "si/core/schema.hpp"
#include "si/core/text.hpp"
#include "si/core/zip.hpp"
#include "si/operation/document_store.hpp"
#include "si/operation/local_map.hpp"
#include "si/operation/markdown.hpp"

namespace si::operation::detail {

using si::core::arg_bool;
using si::core::arg_optional_string;
using si::core::arg_string;
using si::core::Json;
using si::core::OperationContext;
using si::core::Registry;
using si::core::Transaction;

namespace {

// Initial Subsection 1.10.2 version-log table with one row dated today. Called by: create-document.
std::string first_version_log(std::string_view change) {
    return "| Version | Date | Changes |\n| --- | --- | --- |\n| 1 | " + si::core::si_date_stamp() + " | " + std::string(change) + " |";
}

// Throws unless the Subsection 1.3 text validates against the Standards. Called by: check_sections, set-section (1.3).
void require_valid_classification(OperationContext& ctx, const std::string& text) {
    const auto check = si::core::validate_classification(text, ctx.standards->get());
    if (!check.ok) {
        throw std::invalid_argument("Subsection 1.3 is invalid: " + si::core::join(check.errors, "; "));
    }
}

// Maps the --kind argument to MapKind. Called by: add-local-map-entry.
MapKind parse_kind(const std::string& value) {
    if (value == "source") return MapKind::Source;
    if (value == "content") return MapKind::Content;
    throw std::invalid_argument("kind must be source or content");
}

// Formats a local-map bullet `- [label](target.md) -- note`. Called by: add-local-map-entry.
std::string map_line(const std::string& label, const std::string& target, const std::optional<std::string>& note) {
    std::string line = "- [" + label + "](" + target + ".md)";
    if (note && !si::core::trim(*note).empty()) line += " \xE2\x80\x94 " + si::core::trim_copy(*note);
    return line;
}

// True when a local map already links to target with the same (or unspecified) kind. Called by: add-local-map-entry.
bool has_link(std::string_view text, const std::string& target, MapKind kind) {
    for (const auto& link : parse_local_map(text)) {
        if (link.target == target && (link.kind == kind || link.kind == MapKind::Unspecified)) return true;
    }
    return false;
}

// Validates a whole-document section map before storing it (shared by create-document and import-markdown).
// Defaults 1.3 to the pending classification and 1.10.1 to SL_V4.0.0, then enforces both.
void check_sections(OperationContext& ctx, std::map<std::string, std::string>& sections) {
    auto& classification = sections["SI_Section_1_3"];
    if (si::core::trim(classification).empty()) classification = si::core::pending_classification_text();
    require_valid_classification(ctx, classification);
    if (si::core::trim(sections["SI_Section_1_10_1"]).empty()) sections["SI_Section_1_10_1"] = std::string(si::core::kProtocolVersion);
    if (si::core::trim(sections["SI_Section_1_10_1"]) != si::core::kProtocolVersion) {
        throw std::invalid_argument("Subsection 1.10.1 must be " + std::string(si::core::kProtocolVersion));
    }
}

}  // namespace

// Registers the write operations below. Called by: register_all (operations.cpp).
void register_write_operations(Registry& registry) {
    // CLI `create-corpus --path --corpus-key --title [--register]` (no open corpus): si::core::create_corpus,
    // then optionally registers the corpus in the file map (si::core::FileMap).
    registry.add({"create-corpus", "Create an empty SI v4.0.0 corpus.sqlite and register it in the file map.",
                  "--path FILE --corpus-key KEY --title TEXT [--register true]", false, true,
                  [](OperationContext& ctx, const Json& args) {
                      const auto path = si::core::utf8_to_path(arg_string(args, "path"));
                      const std::string key = arg_string(args, "corpus_key");
                      const std::string title = arg_string(args, "title");
                      std::filesystem::create_directories(path.parent_path());
                      si::core::Database db = si::core::create_corpus(path, key, title);
                      db.close();
                      Json result = Json::object({{"path", si::core::path_to_utf8(path)}, {"corpus_key", key}});
                      if (arg_bool(args, "register", true)) {
                          si::core::FileMap map(si::core::FileMap::discover(ctx.map_path), true);
                          map.register_corpus(key, path, title, 0);
                          result["file_map"] = si::core::path_to_utf8(map.path());
                      }
                      return result;
                  }});

    // CLI `create-document --sku --category --sub-index --title [...]`: new SI_ID with pending 1.3, empty 1.5/1.6 maps,
    // default 1.9 table of contents, and first 1.10.2 log row; stored via insert_document.
    registry.add({"create-document", "Create a new document with pending classification and empty local maps.",
                  "--sku SKU --category NAME --sub-index NAME --title TEXT [--summary TEXT] [--abstract TEXT] "
                  "[--book-index true] [--source-path PATH]",
                  true, true, [](OperationContext& ctx, const Json& args) {
                      auto& db = database(ctx);
                      Document doc;
                      doc.si_id = si::core::new_si_id(arg_string(args, "sku"), arg_string(args, "category"),
                                                       arg_string(args, "sub_index"));
                      doc.is_book_index = arg_bool(args, "book_index", false);
                      doc.source_path = arg_optional_string(args, "source_path").value_or("");
                      doc.sections["SI_Section_1_1"] = arg_string(args, "title");
                      doc.sections["SI_Section_1_2"] = arg_optional_string(args, "summary").value_or("");
                      doc.sections["SI_Section_1_4"] = arg_optional_string(args, "abstract").value_or("");
                      doc.sections["SI_Section_1_5"] = empty_local_map("1.5");
                      doc.sections["SI_Section_1_6"] = empty_local_map("1.6");
                      doc.sections["SI_Section_1_9"] = default_table_of_contents(doc.is_book_index, false);
                      doc.sections["SI_Section_1_10_2"] = first_version_log("Created under SI v4.0.0.");
                      check_sections(ctx, doc.sections);
                      Transaction tx(db);
                      insert_document(db, doc);
                      tx.commit();
                      return Json::object({{"SI_ID", doc.si_id}, {"filename", doc.si_id + ".md"}});
                  }});

    // CLI `set-section --si-id --section (--value | --file)`: replaces one text section via write_section;
    // refuses Section 4 and 5.2, validates 1.3 against the Standards and 1.10.1 against SL_V4.0.0.
    registry.add({"set-section", "Replace one text section (not Section 4 or 5.2); 1.3 is validated against Standards.",
                  "--si-id ID --section 1.4 (--value TEXT | --file PATH)", true, true,
                  [](OperationContext& ctx, const Json& args) {
                      auto& db = database(ctx);
                      const auto column = si::core::normalize_section_column(arg_string(args, "section"));
                      if (!column) throw std::invalid_argument("Unknown section: " + arg_string(args, "section"));
                      if (*column == "SI_Section_4") throw std::invalid_argument("Section 4 is append-only; use append-run");
                      if (*column == "SI_Section_5_2") throw std::invalid_argument("Use set-facsimiles for Subsection 5.2");
                      std::string value;
                      if (const auto file = arg_optional_string(args, "file")) {
                          value = si::core::read_text_file(si::core::utf8_to_path(*file));
                      } else {
                          value = arg_string(args, "value");
                      }
                      value = si::core::trim_copy(value);
                      if (*column == "SI_Section_1_3") require_valid_classification(ctx, value);
                      if (*column == "SI_Section_1_10_1" && value != si::core::kProtocolVersion) {
                          throw std::invalid_argument("Subsection 1.10.1 must be " + std::string(si::core::kProtocolVersion));
                      }
                      const std::string id = resolve_si_id(db, arg_string(args, "si_id"));
                      Transaction tx(db);
                      write_section(db, id, *column, value);
                      tx.commit();
                      return Json::object({{"SI_ID", id}, {"column", *column}, {"bytes", static_cast<std::int64_t>(value.size())}});
                  }});

    // CLI `set-classification --si-id --isced-f-2013 ... --job-responsibility`: formats and validates Subsection 1.3,
    // then stores it via write_section.
    registry.add({"set-classification",
                  "Write Subsection 1.3 from structured fields after validating them against Standards.",
                  "--si-id ID --isced-f-2013 CODE --nces-cip-2020 CODE --knowledge-level N --cognitive-difficulty LEVEL "
                  "--competency TEXT --job-responsibility TEXT",
                  true, true, [](OperationContext& ctx, const Json& args) {
                      auto& db = database(ctx);
                      const auto value = si::core::classification_from_json(args);
                      const std::string text = si::core::format_classification(value);
                      const auto check = si::core::validate_classification(text, ctx.standards->get());
                      if (!check.ok) throw std::invalid_argument("Classification is invalid: " + si::core::join(check.errors, "; "));
                      const std::string id = resolve_si_id(db, arg_string(args, "si_id"));
                      Transaction tx(db);
                      write_section(db, id, "SI_Section_1_3", text);
                      tx.commit();
                      return Json::object({{"SI_ID", id}, {"text", text}, {"check", check.to_json()}});
                  }});

    // CLI `append-run --si-id --run-id --summary`: inserts into processing_runs and appends a bullet to append-only Section 4.
    registry.add({"append-run", "Append a processing run to Section 4 and processing_runs.",
                  "--si-id ID --run-id ID --summary TEXT", true, true, [](OperationContext& ctx, const Json& args) {
                      auto& db = database(ctx);
                      const std::string id = resolve_si_id(db, arg_string(args, "si_id"));
                      const std::string run_id = si::core::trim_copy(arg_string(args, "run_id"));
                      const std::string summary = si::core::trim_copy(arg_string(args, "summary"));
                      if (run_id.empty() || summary.empty()) throw std::invalid_argument("run_id and summary are required");
                      Transaction tx(db);
                      auto exists = db.prepare("SELECT 1 FROM processing_runs WHERE SI_ID = ?1 AND run_id = ?2");
                      exists.bind(1, id).bind(2, run_id);
                      if (exists.step()) throw std::invalid_argument("Run already recorded: " + run_id);
                      auto insert = db.prepare("INSERT INTO processing_runs(SI_ID, run_id, summary) VALUES (?1, ?2, ?3)");
                      insert.bind(1, id).bind(2, run_id).bind(3, summary);
                      insert.step();
                      const Document doc = load_document(db, id, false, false);
                      std::string section = si::core::trim_copy(doc.section("SI_Section_4"));
                      if (!section.empty()) section += "\n\n";
                      section += "- Run `" + run_id + "` (" + si::core::utc_iso_timestamp() + "): " + summary;
                      write_section(db, id, "SI_Section_4", section);
                      tx.commit();
                      return Json::object({{"SI_ID", id}, {"run_id", run_id}});
                  }});

    // CLI `set-facsimiles --si-id --directory`: packs the directory as a stored zip into the 5.2 BLOB via write_facsimiles.
    registry.add({"set-facsimiles", "Store a directory (source_facsimiles.md + pages) as the Subsection 5.2 BLOB.",
                  "--si-id ID --directory DIR", true, true, [](OperationContext& ctx, const Json& args) {
                      auto& db = database(ctx);
                      const std::string id = resolve_si_id(db, arg_string(args, "si_id"));
                      const auto entries = si::core::zip_entries_from_directory(si::core::utf8_to_path(arg_string(args, "directory")));
                      const auto blob = si::core::zip_store(entries);
                      Transaction tx(db);
                      write_facsimiles(db, id, blob);
                      tx.commit();
                      return Json::object({{"SI_ID", id},
                                           {"files", static_cast<std::int64_t>(entries.size())},
                                           {"bytes", static_cast<std::int64_t>(blob.size())},
                                           {"sha256", si::core::sha256_hex(blob)}});
                  }});

    // CLI `add-local-map-entry --si-id --target --direction --kind [--note] [--reciprocal]`: adds a 1.5 or 1.6 link
    // and, by default, the reciprocal link in the target document.
    registry.add({"add-local-map-entry",
                  "Add a link to Subsection 1.5 (outgoing) or 1.6 (incoming), optionally with the reciprocal link.",
                  "--si-id ID --target ID --direction outgoing|incoming --kind source|content [--note TEXT] "
                  "[--reciprocal true]",
                  true, true, [](OperationContext& ctx, const Json& args) {
                      auto& db = database(ctx);
                      const std::string id = resolve_si_id(db, arg_string(args, "si_id"));
                      const std::string target = resolve_si_id(db, arg_string(args, "target"));
                      if (id == target) throw std::invalid_argument("A document cannot link to itself");
                      const std::string direction = arg_optional_string(args, "direction").value_or("outgoing");
                      if (direction != "outgoing" && direction != "incoming") {
                          throw std::invalid_argument("direction must be outgoing or incoming");
                      }
                      const MapKind kind = parse_kind(arg_optional_string(args, "kind").value_or("content"));
                      const auto note = arg_optional_string(args, "note");
                      const bool reciprocal = arg_bool(args, "reciprocal", true);

                      Json changes = Json::array();
                      Transaction tx(db);
                      // Adds one link to owner's 1.5 (outgoing) or 1.6 (incoming) unless already present, recording the change.
                      const auto add = [&](const std::string& owner, const std::string& other, bool outgoing) {
                          const std::string column = outgoing ? "SI_Section_1_5" : "SI_Section_1_6";
                          const std::string number = outgoing ? "1.5" : "1.6";
                          const Document doc = load_document(db, owner, false, false);
                          const std::string& text = doc.section(column);
                          if (has_link(text, other, kind)) return;
                          const Document other_doc = load_document(db, other, false, false);
                          const std::string label = other_doc.title().empty() ? other : other_doc.title();
                          write_section(db, owner, column, add_map_link(text, number, kind, map_line(label, other, note)));
                          changes.push_back(Json::object({{"SI_ID", owner}, {"section", number}, {"target", other}}));
                      };
                      const bool outgoing = direction == "outgoing";
                      add(id, target, outgoing);
                      if (reciprocal) add(target, id, !outgoing);
                      if (changes.size() == 0) throw std::invalid_argument("Link already present");
                      tx.commit();
                      return Json::object({{"kind", std::string(kind_name(kind))}, {"changes", std::move(changes)}});
                  }});

    // CLI `import-markdown --path [--si-id] [--facsimiles-dir] [--book-index] [--source-path]`: parse_markdown and
    // check_sections, keeps the original Markdown and optional 5.2 BLOB; stored via insert_document.
    registry.add({"import-markdown", "Import an SI v4.0.0 Markdown file as a new document.",
                  "--path FILE [--si-id ID] [--facsimiles-dir DIR] [--book-index true] [--source-path PATH]", true, true,
                  [](OperationContext& ctx, const Json& args) {
                      auto& db = database(ctx);
                      const auto path = si::core::utf8_to_path(arg_string(args, "path"));
                      const std::string markdown = si::core::read_text_file(path);
                      auto parsed = parse_markdown(markdown);
                      Document doc;
                      if (const auto id = arg_optional_string(args, "si_id")) {
                          doc.si_id = si::core::strip_md_extension(*id);
                      } else {
                          doc.si_id = si::core::strip_md_extension(si::core::path_to_utf8(path.filename()));
                      }
                      const auto parts = si::core::parse_si_id(doc.si_id);
                      if (!parts.valid) throw std::invalid_argument("Invalid SI_ID '" + doc.si_id + "': " + parts.error);
                      doc.is_book_index = arg_bool(args, "book_index", parts.tree_index);
                      doc.source_path = arg_optional_string(args, "source_path").value_or(si::core::generic_utf8(path));
                      doc.source_sha256 = si::core::sha256_hex(std::vector<std::uint8_t>(markdown.begin(), markdown.end()));
                      doc.original_markdown = markdown;
                      doc.sections = parsed.sections;
                      check_sections(ctx, doc.sections);
                      if (const auto dir = arg_optional_string(args, "facsimiles_dir")) {
                          doc.facsimiles = si::core::zip_store(si::core::zip_entries_from_directory(si::core::utf8_to_path(*dir)));
                      }
                      Transaction tx(db);
                      insert_document(db, doc);
                      tx.commit();
                      return Json::object({{"SI_ID", doc.si_id}, {"warnings", string_array(parsed.warnings)}});
                  }});
}

}  // namespace si::operation::detail
