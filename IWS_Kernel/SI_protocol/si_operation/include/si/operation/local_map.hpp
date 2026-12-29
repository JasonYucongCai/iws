// si_operation/include/si/operation/local_map.hpp
// Local-map model for protocol Subsections 1.5 Outgoing Local Map and 1.6 Incoming Local Map: link parsing,
// link insertion under the Source Map / Content Map sub-headings, and local-map graph traversal.
// Linked to: local_map.cpp; used by read_operations.cpp (local-map, reader-page, graph), write_operations.cpp, verify_operation.cpp.
#pragma once

#include <string>
#include <string_view>
#include <vector>

#include "si/core/json.hpp"
#include "si/core/sqlite.hpp"

namespace si::operation {

// Sub-heading a link sits under: <n>.1 Source Map, <n>.2 Content Map, or none.
enum class MapKind { Source, Content, Unspecified };

// One Markdown link parsed from a 1.5 / 1.6 local-map entry.
struct MapLink {
    MapKind kind = MapKind::Unspecified;
    std::string label;
    std::string href;
    std::string target;  // SI_ID derived from a .md link; empty for other links
    std::string note;    // text after the link on the same line
};

// Lower-case MapKind name ("source", "content", "unspecified") for JSON output and --kind matching.
// Used by: build_graph, local-map, add-local-map-entry.
std::string_view kind_name(MapKind kind);
// Parses Markdown links in a local-map entry, using the Source Map / Content Map sub-headings for the kind.
// Used by: build_graph, local-map, reader-page, add-local-map-entry, and verify.
std::vector<MapLink> parse_local_map(std::string_view text);
// Appends a link line to the Source Map or Content Map subsection of a v4 local-map entry.
// Recreates a missing sub-heading; throws for MapKind::Unspecified. Used by: add-local-map-entry.
std::string add_map_link(std::string_view text, std::string_view number, MapKind kind, std::string_view line);

// build_graph options, filled from the `graph` operation's --si-id/--depth/--direction/--kind arguments.
struct GraphOptions {
    std::string root;
    int depth = 1;
    std::string direction = "both";  // outgoing, incoming, both
    std::string kind = "all";        // source, content, all
};

// Local-map-derived graph of depth 1-3 around a document (Section 5.2).
// Breadth-first over 1.5 (outgoing) and 1.6 (incoming) links; returns nodes, edges, and a missing count.
// Used by: the `graph` operation.
si::core::Json build_graph(si::core::Database& db, const GraphOptions& options);

}  // namespace si::operation
