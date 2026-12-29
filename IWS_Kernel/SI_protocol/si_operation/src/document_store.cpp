// si_operation/src/document_store.cpp
// Implementation of document_store.hpp: SQL reads/writes of the corpus `documents` table, history logging in
// `section_history`, and SHA-256 tracking of the Subsection 5.2 facsimile BLOB.
// Linked to: si_core Database/protocol/crypto/text; called by read/write operations and local_map.cpp (build_graph).
#include "si/operation/document_store.hpp"

#include <stdexcept>

#include "si/core/crypto.hpp"
#include "si/core/protocol.hpp"
#include "si/core/text.hpp"

namespace si::operation {

using si::core::Database;
using si::core::Json;

// Returns the loaded column text or a shared empty string. Called by: render_markdown, document_to_json, handlers.
const std::string& Document::section(std::string_view column) const {
    static const std::string empty;
    auto it = sections.find(std::string(column));
    return it == sections.end() ? empty : it->second;
}

// First line of Subsection 1.1 via si::core::first_line. Called by: document_to_json, reader-page, local-map, etc.
std::string Document::title() const { return si::core::first_line(section("SI_Section_1_1")); }

// Exact SI_ID match first, then a unique prefix of >= 8 characters; throws on an ambiguous prefix.
// Called by: resolve_si_id, insert_document, read_operations.cpp (link_json, resolve_reader_link).
std::optional<std::string> find_si_id(Database& db, std::string_view reference) {
    const std::string id = si::core::strip_md_extension(reference);
    if (id.empty()) return std::nullopt;
    {
        auto stmt = db.prepare("SELECT SI_ID FROM documents WHERE SI_ID = ?1");
        stmt.bind(1, id);
        if (stmt.step()) return stmt.column_text(0);
    }
    if (id.size() < 8) return std::nullopt;
    auto stmt = db.prepare("SELECT SI_ID FROM documents WHERE substr(SI_ID, 1, length(?1)) = ?1 LIMIT 2");
    stmt.bind(1, id);
    if (!stmt.step()) return std::nullopt;
    std::string found = stmt.column_text(0);
    if (stmt.step()) throw std::invalid_argument("SI_ID prefix is ambiguous: " + id);
    return found;
}

// Throwing wrapper over find_si_id. Called by: --si-id operation handlers and build_graph.
std::string resolve_si_id(Database& db, std::string_view reference) {
    auto found = find_si_id(db, reference);
    if (!found) throw std::invalid_argument("Document not found: " + std::string(reference));
    return *found;
}

// One SELECT for metadata, optional original_markdown/BLOB, and every si::core::text_section_columns column.
// Called by: read/write operation handlers.
Document load_document(Database& db, std::string_view si_id, bool include_blob, bool include_original) {
    std::string sql = "SELECT id_i, SI_ID, source_path, source_sha256, is_book_index, facsimile_sha256, updated_at, "
                      "length(SI_Section_5_2), ";
    sql += include_original ? "original_markdown" : "''";
    sql += include_blob ? ", SI_Section_5_2" : ", NULL";
    const auto columns = si::core::text_section_columns();
    for (const auto& column : columns) sql += ", " + column;
    sql += " FROM documents WHERE SI_ID = ?1";
    auto stmt = db.prepare(sql);
    stmt.bind(1, si_id);
    if (!stmt.step()) throw std::invalid_argument("Document not found: " + std::string(si_id));
    Document doc;
    doc.id_i = stmt.column_int(0);
    doc.si_id = stmt.column_text(1);
    doc.source_path = stmt.column_text(2);
    doc.source_sha256 = stmt.column_text(3);
    doc.is_book_index = stmt.column_int(4) != 0;
    doc.facsimile_sha256 = stmt.column_text(5);
    doc.updated_at = stmt.column_text(6);
    doc.facsimile_bytes = stmt.column_is_null(7) ? 0 : stmt.column_int(7);
    doc.original_markdown = stmt.column_text(8);
    if (include_blob && !stmt.column_is_null(9)) doc.facsimiles = stmt.column_blob(9);
    for (std::size_t i = 0; i < columns.size(); ++i) doc.sections[columns[i]] = stmt.column_text(static_cast<int>(i) + 10);
    return doc;
}

// Builds the `get` response; the 5.2 BLOB section reports bytes/sha256 instead of a value. Uses si::core::find_section.
Json document_to_json(const Document& doc, const std::vector<std::string>& columns, bool include_original) {
    Json sections = Json::array();
    for (const auto& column : columns) {
        const auto* spec = si::core::find_section(column);
        if (!spec) throw std::invalid_argument("Unknown section: " + column);
        Json item = Json::object({{"column", column}, {"number", std::string(spec->number)}, {"heading", std::string(spec->heading)}});
        if (spec->blob) {
            item["bytes"] = doc.facsimile_bytes;
            item["sha256"] = doc.facsimile_sha256;
        } else {
            item["value"] = doc.section(column);
        }
        sections.push_back(std::move(item));
    }
    Json json = Json::object({{"id_i", doc.id_i},
                              {"SI_ID", doc.si_id},
                              {"title", doc.title()},
                              {"is_book_index", doc.is_book_index},
                              {"source_path", doc.source_path},
                              {"source_sha256", doc.source_sha256},
                              {"updated_at", doc.updated_at},
                              {"sections", std::move(sections)}});
    if (include_original) json["original_markdown"] = doc.original_markdown;
    return json;
}

// No-op when unchanged; otherwise logs the previous value to section_history and refreshes updated_at.
// Called by: set-section, set-classification, append-run, add-local-map-entry (inside their transactions).
void write_section(Database& db, const std::string& si_id, const std::string& column, const std::string& value) {
    const auto* spec = si::core::find_section(column);
    if (!spec || spec->blob) throw std::invalid_argument("Not a text section: " + column);
    auto read = db.prepare("SELECT " + column + " FROM documents WHERE SI_ID = ?1");
    read.bind(1, si_id);
    if (!read.step()) throw std::invalid_argument("Document not found: " + si_id);
    const std::string previous = read.column_text(0);
    if (previous == value) return;
    auto history = db.prepare("INSERT INTO section_history(SI_ID, section, previous_value) VALUES (?1, ?2, ?3)");
    history.bind(1, si_id).bind(2, column).bind(3, previous);
    history.step();
    auto update = db.prepare("UPDATE documents SET " + column + " = ?1, updated_at = ?2 WHERE SI_ID = ?3");
    update.bind(1, value).bind(2, si::core::utc_iso_timestamp()).bind(3, si_id);
    update.step();
}

// Logs the previous BLOB's sha256/size to section_history, then stores the new BLOB and its sha256.
// Called by: set-facsimiles.
void write_facsimiles(Database& db, const std::string& si_id, const std::vector<std::uint8_t>& blob) {
    auto read = db.prepare("SELECT facsimile_sha256, length(SI_Section_5_2) FROM documents WHERE SI_ID = ?1");
    read.bind(1, si_id);
    if (!read.step()) throw std::invalid_argument("Document not found: " + si_id);
    const std::string previous = "BLOB sha256=" + read.column_text(0) + " bytes=" + std::to_string(read.column_int(1));
    auto history = db.prepare("INSERT INTO section_history(SI_ID, section, previous_value) VALUES (?1, 'SI_Section_5_2', ?2)");
    history.bind(1, si_id).bind(2, previous);
    history.step();
    auto update = db.prepare(
        "UPDATE documents SET SI_Section_5_2 = ?1, facsimile_sha256 = ?2, updated_at = ?3 WHERE SI_ID = ?4");
    update.bind_blob(1, blob).bind(2, si::core::sha256_hex(blob)).bind(3, si::core::utc_iso_timestamp()).bind(4, si_id);
    update.step();
}

// INSERT over all text columns, the 5.2 BLOB, and provenance fields; facsimile_sha256 is computed from the BLOB.
// Called by: create-document, import-markdown.
std::int64_t insert_document(Database& db, const Document& doc) {
    if (find_si_id(db, doc.si_id) && *find_si_id(db, doc.si_id) == doc.si_id) {
        throw std::invalid_argument("Document already exists: " + doc.si_id);
    }
    const auto columns = si::core::text_section_columns();
    std::string sql = "INSERT INTO documents (SI_ID";
    for (const auto& column : columns) sql += ", " + column;
    sql += ", SI_Section_5_2, source_path, source_sha256, original_markdown, is_book_index, facsimile_sha256, updated_at) "
           "VALUES (?1";
    int index = 2;
    for (std::size_t i = 0; i < columns.size() + 7; ++i) sql += ", ?" + std::to_string(index++);
    sql += ")";
    auto stmt = db.prepare(sql);
    index = 1;
    stmt.bind(index++, doc.si_id);
    for (const auto& column : columns) stmt.bind(index++, doc.section(column));
    if (doc.facsimiles) {
        stmt.bind_blob(index++, *doc.facsimiles);
    } else {
        stmt.bind_null(index++);
    }
    stmt.bind(index++, doc.source_path);
    stmt.bind(index++, doc.source_sha256);
    stmt.bind(index++, doc.original_markdown);
    stmt.bind(index++, doc.is_book_index ? 1 : 0);
    stmt.bind(index++, doc.facsimiles ? si::core::sha256_hex(*doc.facsimiles) : std::string());
    stmt.bind(index++, si::core::utc_iso_timestamp());
    stmt.step();
    return db.last_insert_rowid();
}

}  // namespace si::operation
