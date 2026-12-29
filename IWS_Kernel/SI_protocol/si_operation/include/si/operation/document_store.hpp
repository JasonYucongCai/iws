// si_operation/include/si/operation/document_store.hpp
// Document model and corpus.sqlite access for SI v4.0.0 documents (`documents` table: one text column per section,
// Subsection 5.2 facsimile BLOB, provenance fields); every section write is recorded in `section_history`.
// Linked to: document_store.cpp; si_core Database/protocol; used by read_operations.cpp, write_operations.cpp, local_map.cpp, markdown.hpp.
#pragma once

#include <cstdint>
#include <map>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

#include "si/core/json.hpp"
#include "si/core/sqlite.hpp"

namespace si::operation {

// One row of the `documents` table: SI_ID, SI_Section_* texts, facsimile BLOB metadata, and provenance.
// Used by: load_document/insert_document, render_markdown, and the document operations.
struct Document {
    std::int64_t id_i = 0;
    std::string si_id;
    std::map<std::string, std::string> sections;  // text columns keyed by SI_Section_* name
    std::optional<std::vector<std::uint8_t>> facsimiles;  // SI_Section_5_2, loaded on request
    std::int64_t facsimile_bytes = 0;
    std::string source_path;
    std::string source_sha256;
    std::string original_markdown;
    bool is_book_index = false;
    std::string facsimile_sha256;
    std::string updated_at;

    // Text of one SI_Section_* column, or an empty string when absent. Used by: renderers and operation handlers.
    const std::string& section(std::string_view column) const;
    // Display title. Used by: document_to_json, reader-page, local-map, classification, add-local-map-entry.
    std::string title() const;  // first line of Subsection 1.1
};

// Accepts an exact SI_ID, an SI_ID with ".md", or a unique prefix of at least 8 characters.
// Throws "Document not found" when nothing matches. Used by: --si-id/--target operation handlers and build_graph.
std::string resolve_si_id(si::core::Database& db, std::string_view reference);
// Non-throwing lookup with the same matching rules as resolve_si_id (throws only for an ambiguous prefix).
// Used by: resolve_si_id, insert_document, and link existence checks in read_operations.cpp.
std::optional<std::string> find_si_id(si::core::Database& db, std::string_view reference);
// Loads one document by exact SI_ID; include_blob reads the 5.2 BLOB, include_original reads original_markdown.
// Used by: get, section, classification, local-map, reader-page, export-markdown, extract-facsimiles, append-run, add-local-map-entry.
Document load_document(si::core::Database& db, std::string_view si_id, bool include_blob, bool include_original);
// Serialises a document and the requested section columns (5.2 BLOB as bytes + sha256) to JSON. Used by: `get`.
si::core::Json document_to_json(const Document& document, const std::vector<std::string>& columns, bool include_original);

// Updates one text section, records the previous value in section_history, and refreshes updated_at.
// Rejects the 5.2 BLOB column. Used by: set-section, set-classification, append-run, add-local-map-entry.
void write_section(si::core::Database& db, const std::string& si_id, const std::string& column, const std::string& value);
// Replaces the Subsection 5.2 stored-zip BLOB and facsimile_sha256, logging the previous hash/size to section_history.
// Used by: set-facsimiles.
void write_facsimiles(si::core::Database& db, const std::string& si_id, const std::vector<std::uint8_t>& blob);
// Inserts a new document row (an existing SI_ID is rejected) and returns its id_i; the caller owns the transaction.
// Used by: create-document, import-markdown.
std::int64_t insert_document(si::core::Database& db, const Document& document);

}  // namespace si::operation
