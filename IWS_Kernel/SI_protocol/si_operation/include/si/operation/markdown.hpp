// si_operation/include/si/operation/markdown.hpp
// SI v4.0.0 Markdown conversion (protocol Section 2.2 file layout): renders a Document as Markdown, parses Markdown
// back into SI_Section_* columns, and builds the default 1.9 table of contents and empty 1.5/1.6 local maps.
// Linked to: markdown.cpp; used by read_operations.cpp (reader-page, parse-markdown, export-markdown) and write_operations.cpp.
#pragma once

#include <map>
#include <string>
#include <string_view>
#include <vector>

#include "si/operation/document_store.hpp"

namespace si::operation {

// Options for render_markdown (set by export-markdown --inline-facsimiles).
struct RenderOptions {
    bool inline_facsimiles = false;  // embed source_facsimiles.md text from the BLOB in Subsection 5.2
};

// Renders an SI v4.0.0 Markdown document (Section 2.2): filename without hash on the first line, then Sections 1-5.
// Used by: export-markdown, reader-page.
std::string render_markdown(const Document& document, const RenderOptions& options = {});

// Result of parse_markdown: section columns plus warnings for missing or unexpected headings.
struct ParsedMarkdown {
    std::string filename;                         // first line, when it names a .md file
    std::map<std::string, std::string> sections;  // SI_Section_* text columns found in the document
    std::string facsimile_text;                   // Subsection 5.2 text (not stored; BLOBs come from a directory)
    std::vector<std::string> warnings;
};

// Splits v4 Markdown into section columns by its numbered headings (fenced code ignored).
// Used by: parse-markdown and import-markdown.
ParsedMarkdown parse_markdown(std::string_view markdown);

// Section 1 table of contents for a new v4 document.
// Used by: create-document to fill Subsection 1.9.
std::string default_table_of_contents(bool book_index, bool facsimiles);
// Empty v4 local map: `### <number>.1. Source Map` and `### <number>.2. Content Map` sub-headings only.
// Used by: create-document for Subsections 1.5 and 1.6.
std::string empty_local_map(std::string_view number);

}  // namespace si::operation
