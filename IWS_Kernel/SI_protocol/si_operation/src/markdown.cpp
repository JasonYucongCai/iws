// si_operation/src/markdown.cpp
// Implementation of markdown.hpp: renders SI v4.0.0 Markdown (protocol Section 2.2 layout, Sections 1-5) and parses
// it back into SI_Section_* columns; builds the default 1.9 table of contents and empty 1.5/1.6 local maps.
// Linked to: si_core protocol section_specs/text/zip; called by read_operations.cpp and write_operations.cpp.
#include "si/operation/markdown.hpp"

#include <regex>

#include "si/core/protocol.hpp"
#include "si/core/text.hpp"
#include "si/core/zip.hpp"

namespace si::operation {

using si::core::trim;
using si::core::trim_copy;

namespace {

// Appends a trimmed block separated by a blank line; empty blocks are skipped. Called by: render_markdown.
void add_block(std::string& out, std::string_view block) {
    const std::string_view text = trim(block);
    if (text.empty()) return;
    if (!out.empty()) out += "\n\n";
    out += text;
}

// Builds a numbered heading such as `## 1.2. Summary`. Called by: render_markdown.
std::string heading(int depth, std::string_view number, std::string_view title) {
    return std::string(static_cast<std::size_t>(depth), '#') + " " + std::string(number) + ". " + std::string(title);
}

// Subsection 5.2 body: source_facsimiles.md from the BLOB when inlining, else a placeholder naming extract-facsimiles.
// Called by: render_markdown. Uses si::core::zip_read.
std::string facsimile_section(const Document& doc, const RenderOptions& options) {
    if (doc.facsimile_bytes == 0) return "No source-page facsimile is stored.";
    if (options.inline_facsimiles && doc.facsimiles) {
        for (const auto& entry : si::core::zip_read(*doc.facsimiles)) {
            if (entry.name == "source_facsimiles.md") return std::string(entry.data.begin(), entry.data.end());
        }
    }
    return "Stored in `SI_Section_5_2` as a BLOB (" + std::to_string(doc.facsimile_bytes) +
           " bytes) combining `source_facsimiles.md` with its PNG pages; unpack it with `extract-facsimiles`.";
}

// One table-of-contents bullet linking to the heading's anchor slug. Called by: default_table_of_contents.
std::string toc_entry(std::string_view indent, std::string_view number, std::string_view title) {
    const std::string label = std::string(number) + ". " + std::string(title);
    return std::string(indent) + "- [" + label + "](#" + si::core::heading_slug(label) + ")";
}

}  // namespace

// Filename line, then each section_spec in order with group headings (1.10, Section 2 variant, optional Section 5).
// Called by: export-markdown, reader-page.
std::string render_markdown(const Document& doc, const RenderOptions& options) {
    std::string out = si::core::display_filename(doc.si_id);
    add_block(out, "# 1. Abstract");
    for (const auto& spec : si::core::section_specs()) {
        if (spec.column == "SI_Section_1_10_1") add_block(out, "## 1.10. Version Log");
        if (spec.column == "SI_Section_2") {
            add_block(out, doc.is_book_index ? "# 2. Book Structure" : "# 2. Source Extraction");
            add_block(out, doc.section(spec.column));
            continue;
        }
        if (spec.column == "SI_Section_5_1") {
            if (trim(doc.section("SI_Section_5_1")).empty() && doc.facsimile_bytes == 0) break;
            add_block(out, "# 5. Source Facsimiles");
        }
        add_block(out, heading(spec.depth, spec.number, spec.heading));
        add_block(out, spec.blob ? facsimile_section(doc, options) : doc.section(spec.column));
    }
    out += "\n";
    return out;
}

// Heading-driven state machine: `# N` sections in order, Section 1 sub-headings mapped via v4_column_for_heading,
// Section 5 split into 5.1 text and 5.2 facsimile text. Called by: parse-markdown, import-markdown.
ParsedMarkdown parse_markdown(std::string_view markdown) {
    static const std::regex top(R"(^#\s+(\d+)\.?\s+(.+?)\s*$)");
    static const std::regex sub1(R"(^(##|###)\s+(1\.\d+(?:\.\d+)?)\.?\s+(.+?)\s*$)");
    static const std::regex sub5(R"(^##\s+5\.([12])\.?\s+(.+?)\s*$)");
    ParsedMarkdown parsed;
    std::vector<std::string> lines = si::core::split_lines(markdown);
    std::size_t first = 0;
    while (first < lines.size() && trim(lines[first]).empty()) ++first;
    if (first < lines.size() && si::core::ends_with(trim(lines[first]), ".md") && !si::core::starts_with(lines[first], "#")) {
        parsed.filename = trim_copy(lines[first]);
        ++first;
    }

    std::string current;  // column receiving lines; empty when between entries
    std::string buffer;
    int top_section = 0;
    bool in_fence = false;
    bool in_facsimile_text = false;
    // Stores the buffered text in the current column (or facsimile_text) and resets the parser state.
    const auto flush = [&] {
        if (in_facsimile_text) parsed.facsimile_text = trim_copy(buffer);
        else if (!current.empty()) parsed.sections[current] = trim_copy(buffer);
        buffer.clear();
        current.clear();
        in_facsimile_text = false;
    };

    for (std::size_t i = first; i < lines.size(); ++i) {
        const std::string& line = lines[i];
        const std::string_view stripped = trim(line);
        if (si::core::starts_with(stripped, "```") || si::core::starts_with(stripped, "~~~")) in_fence = !in_fence;
        std::smatch match;
        if (!in_fence && std::regex_match(line, match, top)) {
            const int number = std::stoi(match[1].str());
            if (number == top_section + 1 && number <= 5) {
                flush();
                top_section = number;
                if (number >= 2 && number <= 4) current = "SI_Section_" + std::to_string(number);
                continue;
            }
        }
        if (!in_fence && top_section == 1 && std::regex_match(line, match, sub1)) {
            const auto column = si::core::v4_column_for_heading(match[3].str());
            const auto number = si::core::v4_number_for_heading(match[3].str());
            if (number && *number == match[2].str()) {
                flush();
                if (column) current = *column;
                continue;
            }
            if (match[1].str() == "##") parsed.warnings.push_back("Unexpected Section 1 heading: " + line);
        }
        if (!in_fence && top_section == 5 && std::regex_match(line, match, sub5)) {
            flush();
            if (match[1].str() == "1") current = "SI_Section_5_1";
            else in_facsimile_text = true;
            continue;
        }
        if (!current.empty() || in_facsimile_text) {
            buffer += line;
            buffer += '\n';
        }
    }
    flush();
    if (top_section == 0) parsed.warnings.push_back("No '# 1. Abstract' heading found");
    for (const auto& spec : si::core::section_specs()) {
        if (!spec.blob && spec.column != "SI_Section_5_1" && !parsed.sections.count(std::string(spec.column))) {
            parsed.warnings.push_back("Missing entry " + std::string(spec.number) + " " + std::string(spec.heading));
        }
    }
    return parsed;
}

// Called by: create-document (Subsections 1.5 and 1.6).
std::string empty_local_map(std::string_view number) {
    return "### " + std::string(number) + ".1. Source Map\n\n### " + std::string(number) + ".2. Content Map";
}

// Lists Section 1 entries (with 1.5/1.6 map sub-entries), then Sections 2-4 and optional 5.
// Called by: create-document for Subsection 1.9.
std::string default_table_of_contents(bool book_index, bool facsimiles) {
    std::vector<std::string> lines = {toc_entry("", "1", "Abstract")};
    for (const auto& spec : si::core::section_specs()) {
        const std::string_view column = spec.column;
        if (!si::core::starts_with(column, "SI_Section_1_")) continue;
        if (column == "SI_Section_1_10_1") lines.push_back(toc_entry("  ", "1.10", "Version Log"));
        lines.push_back(toc_entry(spec.depth == 3 ? "    " : "  ", spec.number, spec.heading));
        if (column == "SI_Section_1_5" || column == "SI_Section_1_6") {
            lines.push_back(toc_entry("    ", std::string(spec.number) + ".1", "Source Map"));
            lines.push_back(toc_entry("    ", std::string(spec.number) + ".2", "Content Map"));
        }
    }
    lines.push_back(toc_entry("", "2", book_index ? "Book Structure" : "Source Extraction"));
    lines.push_back(toc_entry("", "3", "Extraction and Verification"));
    lines.push_back(toc_entry("", "4", "Post Processing"));
    if (facsimiles) {
        lines.push_back(toc_entry("", "5", "Source Facsimiles"));
        lines.push_back(toc_entry("  ", "5.1", "Source References"));
        lines.push_back(toc_entry("  ", "5.2", "Source Pages"));
    }
    return si::core::join(lines, "\n");
}

}  // namespace si::operation
