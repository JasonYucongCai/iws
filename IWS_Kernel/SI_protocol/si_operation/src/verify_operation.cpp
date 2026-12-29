// si_operation/src/verify_operation.cpp
// The `verify` operation: corpus-wide check of the SI v4.0.0 schema, SQLite/FTS integrity, SI_IDs, Subsection 1.10.1
// version, 1.3 classification, 1.5/1.6 local-map headings and links, and Subsection 5.2 facsimile BLOBs.
// Linked to: register_all (operations.cpp), si_core schema/classification/zip, local_map parse_local_map.
#include <set>
#include <stdexcept>

#include "operation_common.hpp"
#include "si/core/classification.hpp"
#include "si/core/crypto.hpp"
#include "si/core/protocol.hpp"
#include "si/core/schema.hpp"
#include "si/core/text.hpp"
#include "si/core/zip.hpp"
#include "si/operation/local_map.hpp"

namespace si::operation::detail {

using si::core::arg_bool;
using si::core::arg_int;
using si::core::Json;
using si::core::OperationContext;
using si::core::Registry;

namespace {

// Collects error/warning counts and up to `limit` issue records for the verify report.
class Issues {
public:
    // limit caps stored issue items; counts stay unbounded. Called by: verify.
    explicit Issues(std::int64_t limit) : limit_(limit) {}
    // Counts an issue by severity ("error" or warning) and stores it while under the limit. Called by: verify.
    void add(std::string_view severity, std::string_view si_id, std::string message) {
        auto& count = severity == "error" ? errors_ : warnings_;
        ++count;
        if (static_cast<std::int64_t>(items_.size()) >= limit_) return;
        items_.push_back(Json::object({{"severity", std::string(severity)},
                                       {"SI_ID", si_id.empty() ? Json() : Json(si_id)},
                                       {"message", std::move(message)}}));
    }
    // Total errors; `ok` in the verify result is errors() == 0.
    std::int64_t errors() const { return errors_; }
    // Total warnings for the verify result.
    std::int64_t warnings() const { return warnings_; }
    // Stored issue records for the verify result's `issues` array.
    Json items() const { return items_; }

private:
    std::int64_t limit_;
    std::int64_t errors_ = 0;
    std::int64_t warnings_ = 0;
    Json items_ = Json::array();
};

// True when a 1.5/1.6 entry contains both v4 Source Map and Content Map sub-headings. Called by: verify.
bool has_map_headings(std::string_view text, std::string_view number) {
    const std::string source = "### " + std::string(number) + ".1. Source Map";
    const std::string content = "### " + std::string(number) + ".2. Content Map";
    return text.find(source) != std::string_view::npos && text.find(content) != std::string_view::npos;
}

}  // namespace

// Registers `verify`. Called by: register_all (operations.cpp).
void register_verify_operation(Registry& registry) {
    registry.add(
        // CLI `verify [--blobs] [--full-integrity] [--limit]`: runs the checks listed in the file header and returns
        // ok, counts, and issues.
        {"verify",
         "Check schema, SQLite integrity, full-text index, SI_IDs, protocol version, classification, local maps, and "
         "facsimile BLOBs.",
         "[--blobs true|false] [--full-integrity false] [--limit N]", true, false,
         [](OperationContext& ctx, const Json& args) {
             auto& db = database(ctx);
             Issues issues(arg_int(args, "limit", 200));
             const bool check_blobs = arg_bool(args, "blobs", true);

             const auto actual = db.columns("documents");
             if (actual != si::core::document_columns()) issues.add("error", "", "documents columns differ from SI v4.0.0");
             // PRAGMA integrity_check also verifies the FTS5 index; quick_check does not.
             const std::string integrity =
                 db.scalar_text(arg_bool(args, "full_integrity", false) ? "PRAGMA integrity_check" : "PRAGMA quick_check");
             if (integrity != "ok") issues.add("error", "", "SQLite integrity: " + integrity);
             const auto fts_rows = db.scalar_int("SELECT count(*) FROM documents_fts");
             const auto documents = db.scalar_int("SELECT count(*) FROM documents");
             if (fts_rows != documents) {
                 issues.add("error", "", "documents_fts has " + std::to_string(fts_rows) + " rows for " +
                                             std::to_string(documents) + " documents");
             }

             std::set<std::string> ids;
             {
                 auto all = db.prepare("SELECT SI_ID FROM documents");
                 while (all.step()) ids.insert(all.column_text(0));
             }

             const std::string pending_text = si::core::trim_copy(si::core::pending_classification_text());
             const si::core::Standards* standards = nullptr;
             std::int64_t pending = 0, classified = 0, unresolved_links = 0, blobs = 0;
             auto stmt = db.prepare(
                 "SELECT SI_ID, SI_Section_1_1, SI_Section_1_3, SI_Section_1_5, SI_Section_1_6, SI_Section_1_10_1, "
                 "is_book_index, facsimile_sha256, SI_Section_5_2 IS NOT NULL FROM documents ORDER BY id_i");
             auto blob_stmt = db.prepare("SELECT SI_Section_5_2 FROM documents WHERE SI_ID = ?1");
             while (stmt.step()) {
                 const std::string id = stmt.column_text(0);
                 const auto parts = si::core::parse_si_id(id);
                 if (!parts.valid) issues.add("error", id, "Invalid SI_ID: " + parts.error);
                 if (parts.valid && parts.tree_index != (stmt.column_int(6) != 0)) {
                     issues.add("warning", id, "is_book_index does not match the SI_ID tree-index descriptor");
                 }
                 if (si::core::trim(stmt.column_text(1)).empty()) issues.add("error", id, "Subsection 1.1 Title is empty");
                 if (si::core::trim(stmt.column_text(5)) != si::core::kProtocolVersion) {
                     issues.add("error", id, "Subsection 1.10.1 is '" + stmt.column_text(5) + "'");
                 }

                 const std::string classification = si::core::trim_copy(stmt.column_text(2));
                 if (classification == pending_text) {
                     ++pending;
                 } else {
                     if (!standards) standards = &ctx.standards->get();
                     const auto check = si::core::validate_classification(classification, *standards);
                     if (check.pending) ++pending;
                     else if (check.ok) ++classified;
                     for (const auto& error : check.errors) issues.add("error", id, "Subsection 1.3: " + error);
                 }

                 for (int i = 0; i < 2; ++i) {
                     const std::string number = i == 0 ? "1.5" : "1.6";
                     const std::string text = stmt.column_text(3 + i);
                     if (!has_map_headings(text, number)) {
                         issues.add("error", id, "Subsection " + number + " lacks Source Map / Content Map headings");
                     }
                     for (const auto& link : parse_local_map(text)) {
                         if (!link.target.empty() && !ids.count(link.target)) {
                             ++unresolved_links;
                             issues.add("warning", id, "Subsection " + number + " link target not in corpus: " + link.target);
                         }
                     }
                 }

                 const std::string expected_sha = stmt.column_text(7);
                 if (stmt.column_int(8) == 0) {
                     if (!expected_sha.empty()) issues.add("error", id, "facsimile_sha256 is set but Subsection 5.2 is NULL");
                 } else if (check_blobs) {
                     ++blobs;
                     blob_stmt.reset();
                     blob_stmt.bind(1, id);
                     blob_stmt.step();
                     const auto blob = blob_stmt.column_blob(0);
                     if (si::core::sha256_hex(blob) != expected_sha) issues.add("error", id, "facsimile_sha256 mismatch");
                     try {
                         const auto entries = si::core::zip_read(blob);
                         if (entries.empty() || entries.front().name != "source_facsimiles.md") {
                             issues.add("error", id, "Subsection 5.2 BLOB does not start with source_facsimiles.md");
                         }
                     } catch (const std::exception& error) {
                         issues.add("error", id, std::string("Subsection 5.2 BLOB unreadable: ") + error.what());
                     }
                 }
             }
             const auto schema = si::core::get_metadata(db, "schema_version");
             return Json::object({{"ok", issues.errors() == 0},
                                  {"corpus_key", ctx.corpus_key},
                                  {"schema_version", schema},
                                  {"documents", documents},
                                  {"pending_classification", pending},
                                  {"classified", classified},
                                  {"unresolved_local_map_links", unresolved_links},
                                  {"blobs_checked", blobs},
                                  {"errors", issues.errors()},
                                  {"warnings", issues.warnings()},
                                  {"issues", issues.items()}});
         }});
}

}  // namespace si::operation::detail
