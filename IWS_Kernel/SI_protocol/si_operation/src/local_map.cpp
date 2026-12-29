// si_operation/src/local_map.cpp
// Implementation of local_map.hpp: parses Markdown links in Subsections 1.5 Outgoing / 1.6 Incoming Local Map,
// inserts links under the Source Map / Content Map sub-headings, and walks the local-map graph.
// Linked to: document_store (resolve_si_id); called by read_operations.cpp, write_operations.cpp, verify_operation.cpp.
#include "si/operation/local_map.hpp"

#include <deque>
#include <map>
#include <regex>
#include <set>
#include <stdexcept>

#include "si/core/protocol.hpp"
#include "si/core/text.hpp"
#include "si/operation/document_store.hpp"

namespace si::operation {

using si::core::Json;

// Called by: build_graph, read_operations.cpp link_json, add-local-map-entry result.
std::string_view kind_name(MapKind kind) {
    switch (kind) {
        case MapKind::Source: return "source";
        case MapKind::Content: return "content";
        default: return "unspecified";
    }
}

namespace {

// Decodes %XX escapes in a link path. Called by: link_target.
std::string percent_decode(std::string_view text) {
    std::string out;
    for (std::size_t i = 0; i < text.size(); ++i) {
        if (text[i] == '%' && i + 2 < text.size() && si::core::is_hex(text.substr(i + 1, 2))) {
            out += static_cast<char>(std::stoi(std::string(text.substr(i + 1, 2)), nullptr, 16));
            i += 2;
        } else {
            out += text[i];
        }
    }
    return out;
}

// Target SI_ID of a relative .md href (#fragment/?query dropped); external or non-.md links give "".
// Called by: parse_local_map.
std::string link_target(std::string_view href) {
    std::string path(href);
    if (const auto hash = path.find('#'); hash != std::string::npos) path.resize(hash);
    if (const auto query = path.find('?'); query != std::string::npos) path.resize(query);
    path = percent_decode(path);
    const std::string lower = si::core::to_lower_ascii(path);
    if (si::core::starts_with(lower, "http:") || si::core::starts_with(lower, "https:") || !si::core::ends_with(lower, ".md")) {
        return {};
    }
    return si::core::strip_md_extension(path);
}

// Detects a Source Map / Content Map Markdown heading line. Called by: parse_local_map, add_map_link.
std::optional<MapKind> heading_kind(std::string_view line) {
    const std::string_view text = si::core::trim(line);
    if (!si::core::starts_with(text, "#")) return std::nullopt;
    const std::string lower = si::core::to_lower_ascii(text);
    if (lower.find("source map") != std::string::npos) return MapKind::Source;
    if (lower.find("content map") != std::string::npos) return MapKind::Content;
    return std::nullopt;
}

}  // namespace

// Headings switch the current kind; each [label](href) becomes a MapLink with the trailing note (dash/colon stripped).
// Called by: build_graph and the read/write/verify operations.
std::vector<MapLink> parse_local_map(std::string_view text) {
    static const std::regex link(R"(\[([^\]]*)\]\(([^)\s]+)(?:\s+"[^"]*")?\))");
    std::vector<MapLink> links;
    MapKind kind = MapKind::Unspecified;
    for (const std::string& line : si::core::split_lines(text)) {
        if (const auto found = heading_kind(line)) {
            kind = *found;
            continue;
        }
        const auto begin = std::sregex_iterator(line.begin(), line.end(), link);
        const auto end = std::sregex_iterator();
        for (auto it = begin; it != end; ++it) {
            MapLink entry;
            entry.kind = kind;
            entry.label = (*it)[1].str();
            entry.href = (*it)[2].str();
            entry.target = link_target(entry.href);
            auto next = it;
            ++next;
            const auto note_start = static_cast<std::size_t>(it->position(0) + it->length(0));
            const auto note_end = next == end ? line.size() : static_cast<std::size_t>(next->position(0));
            std::string note = si::core::trim_copy(std::string_view(line).substr(note_start, note_end - note_start));
            for (const char* prefix : {"\xE2\x80\x94", "-", ":"}) {
                if (si::core::starts_with(note, prefix)) note = si::core::trim_copy(std::string_view(note).substr(std::string_view(prefix).size()));
            }
            entry.note = note;
            links.push_back(std::move(entry));
        }
    }
    return links;
}

// Finds the subsection for `kind` (recreating the v4 sub-heading if missing) and inserts `line` after its last entry.
// Called by: add-local-map-entry.
std::string add_map_link(std::string_view text, std::string_view number, MapKind kind, std::string_view line) {
    if (kind == MapKind::Unspecified) throw std::invalid_argument("Map kind must be source or content");
    std::vector<std::string> lines = si::core::split_lines(si::core::trim(text));
    if (lines.size() == 1 && lines[0].empty()) lines.clear();
    std::optional<std::size_t> section_start;
    std::size_t section_end = lines.size();
    for (std::size_t i = 0; i < lines.size(); ++i) {
        const auto found = heading_kind(lines[i]);
        if (section_start && si::core::starts_with(si::core::trim(lines[i]), "#")) {
            section_end = i;
            break;
        }
        if (found && *found == kind) section_start = i;
    }
    const std::string source = "### " + std::string(number) + ".1. Source Map";
    const std::string content = "### " + std::string(number) + ".2. Content Map";
    if (!section_start) {
        // Restore the v4 sub-heading layout before inserting.
        if (kind == MapKind::Source) {
            lines.insert(lines.begin(), {source, ""});
            section_start = 0;
            section_end = 2;
            for (std::size_t i = 2; i < lines.size(); ++i) {
                if (si::core::starts_with(si::core::trim(lines[i]), "#")) {
                    section_end = i;
                    break;
                }
                section_end = i + 1;
            }
        } else {
            if (!lines.empty()) lines.push_back("");
            lines.push_back(content);
            section_start = lines.size() - 1;
            section_end = lines.size();
        }
    }
    // Insert after the last non-blank line of the subsection.
    std::size_t position = section_end;
    while (position > *section_start + 1 && si::core::trim(lines[position - 1]).empty()) --position;
    std::vector<std::string> insert;
    if (position == *section_start + 1) insert.push_back("");
    insert.emplace_back(line);
    if (position < lines.size() && !si::core::trim(lines[position]).empty()) insert.push_back("");
    lines.insert(lines.begin() + static_cast<std::ptrdiff_t>(position), insert.begin(), insert.end());
    return si::core::join(lines, "\n");
}

// BFS from the resolved root up to options.depth, reading each node's 1.5 (outgoing) and 1.6 (incoming) links.
// Called by: the `graph` operation. Uses resolve_si_id, parse_local_map.
Json build_graph(si::core::Database& db, const GraphOptions& options) {
    if (options.depth < 1 || options.depth > 3) throw std::invalid_argument("Graph depth must be 1, 2, or 3");
    if (options.direction != "outgoing" && options.direction != "incoming" && options.direction != "both") {
        throw std::invalid_argument("direction must be outgoing, incoming, or both");
    }
    if (options.kind != "source" && options.kind != "content" && options.kind != "all") {
        throw std::invalid_argument("kind must be source, content, or all");
    }
    const bool follow_out = options.direction != "incoming";
    const bool follow_in = options.direction != "outgoing";
    // Keeps links with an SI_ID target whose kind matches options.kind (unspecified-kind links always pass).
    const auto accept = [&](const MapLink& link) {
        return !link.target.empty() && (options.kind == "all" || kind_name(link.kind) == options.kind ||
                                        link.kind == MapKind::Unspecified);
    };

    const std::string root = resolve_si_id(db, options.root);
    std::map<std::string, int> depth_of{{root, 0}};
    std::map<std::string, std::string> titles;
    std::set<std::string> missing;
    std::set<std::tuple<std::string, std::string, std::string, std::string>> edges;
    std::deque<std::string> queue{root};
    auto load = db.prepare("SELECT SI_Section_1_1, SI_Section_1_5, SI_Section_1_6 FROM documents WHERE SI_ID = ?1");
    while (!queue.empty()) {
        const std::string current = queue.front();
        queue.pop_front();
        load.reset();
        load.bind(1, current);
        if (!load.step()) {
            missing.insert(current);
            continue;
        }
        titles[current] = si::core::first_line(load.column_text(0));
        const int depth = depth_of[current];
        std::vector<std::pair<std::string, bool>> neighbours;  // target, outgoing
        if (follow_out) {
            for (const auto& link : parse_local_map(load.column_text(1))) {
                if (!accept(link)) continue;
                edges.insert({current, link.target, std::string(kind_name(link.kind)), "1.5"});
                neighbours.emplace_back(link.target, true);
            }
        }
        if (follow_in) {
            for (const auto& link : parse_local_map(load.column_text(2))) {
                if (!accept(link)) continue;
                edges.insert({link.target, current, std::string(kind_name(link.kind)), "1.6"});
                neighbours.emplace_back(link.target, false);
            }
        }
        if (depth >= options.depth) continue;
        for (const auto& [target, outgoing] : neighbours) {
            if (depth_of.count(target)) continue;
            depth_of[target] = depth + 1;
            queue.push_back(target);
        }
    }

    Json nodes = Json::array();
    for (const auto& [id, depth] : depth_of) {
        nodes.push_back(Json::object({{"SI_ID", id},
                                      {"depth", depth},
                                      {"title", titles.count(id) ? Json(titles[id]) : Json()},
                                      {"exists", !missing.count(id)}}));
    }
    Json edge_list = Json::array();
    for (const auto& [from, to, kind, section] : edges) {
        if (!depth_of.count(from) || !depth_of.count(to)) continue;
        edge_list.push_back(Json::object({{"from", from}, {"to", to}, {"kind", kind}, {"declared_in", section}}));
    }
    return Json::object({{"root", root},
                         {"depth", options.depth},
                         {"direction", options.direction},
                         {"kind", options.kind},
                         {"nodes", std::move(nodes)},
                         {"edges", std::move(edge_list)},
                         {"missing", static_cast<std::int64_t>(missing.size())}});
}

}  // namespace si::operation
