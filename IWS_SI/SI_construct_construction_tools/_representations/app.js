"use strict";

const state = {
  corpora: [],
};

const $ = (selector) => document.querySelector(selector);
const numberFormat = new Intl.NumberFormat("en-US");

function showNotice(message) {
  const notice = $("#notice");
  notice.textContent = message;
  notice.hidden = false;
}

function hideNotice() {
  $("#notice").hidden = true;
  $("#notice").textContent = "";
}

function manifestCorpora(manifest) {
  if (!manifest || manifest.format !== "iws.si_construct_manifest" || manifest.protocol !== "SL_V3.0.9") {
    throw new Error("The selected file is not an IWS SI Construct SL_V3.0.9 manifest.");
  }
  if (!Array.isArray(manifest.corpora)) {
    throw new Error("The conversion manifest has no corpus list.");
  }
  return manifest.corpora.map((corpus) => {
    if (!corpus || typeof corpus !== "object"
      || typeof corpus.corpus_folder !== "string"
      || typeof corpus.source_folder !== "string"
      || typeof corpus.database_path !== "string"
      || typeof corpus.assets_path !== "string") {
      throw new Error("The manifest contains an incomplete corpus entry.");
    }
    return corpus;
  });
}

async function loadManifests(files) {
  hideNotice();
  const entries = [];
  for (const file of files) {
    let value;
    try {
      value = JSON.parse(await file.text());
    } catch (error) {
      throw new Error(`Could not parse ${file.name}: ${error.message}`);
    }
    entries.push(...manifestCorpora(value));
  }
  const unique = new Map();
  for (const corpus of entries) {
    const key = `${corpus.entry_number ?? ""}:${corpus.corpus_folder}`;
    if (unique.has(key)) {
      throw new Error(`Duplicate corpus entry loaded: ${corpus.corpus_folder}`);
    }
    unique.set(key, corpus);
  }
  state.corpora = [...unique.values()].sort((left, right) =>
    (left.entry_number ?? 0) - (right.entry_number ?? 0));
  render();
}

function createTextElement(tag, className, text) {
  const element = document.createElement(tag);
  if (className) element.className = className;
  element.textContent = text;
  return element;
}

function render() {
  const list = $("#corpora-list");
  list.replaceChildren();
  const filter = $("#filter").value.trim().toLocaleLowerCase();
  const visible = state.corpora.filter((corpus) => {
    const searchText = [
      corpus.project_title,
      corpus.source_folder,
      corpus.corpus_folder,
      corpus.assets_folder,
    ].join(" ").toLocaleLowerCase();
    return searchText.includes(filter);
  });

  $("#summary-corpora").textContent = numberFormat.format(state.corpora.length);
  $("#summary-documents").textContent = numberFormat.format(sum("si_document_count"));
  $("#summary-edges").textContent = numberFormat.format(sum("resolved_edge_count"));
  $("#summary-files").textContent = numberFormat.format(sum("copied_file_count"));
  $("#empty-state").hidden = state.corpora.length > 0;

  for (const corpus of visible) list.append(createCorpusCard(corpus));
  if (state.corpora.length > 0 && visible.length === 0) {
    list.append(createTextElement("p", "hint", "No corpus matches this filter."));
  }

  const status = $("#status");
  status.classList.toggle("loaded", state.corpora.length > 0);
  status.textContent = state.corpora.length
    ? `${numberFormat.format(state.corpora.length)} manifest entries loaded`
    : "No manifest loaded";
}

function sum(field) {
  return state.corpora.reduce((total, corpus) => total + (Number(corpus[field]) || 0), 0);
}

function createCorpusCard(corpus) {
  const article = document.createElement("article");
  article.className = "corpus-card";

  const header = document.createElement("div");
  header.className = "corpus-header";
  const titleGroup = document.createElement("div");
  titleGroup.append(createTextElement("h3", "corpus-title", corpus.project_title || corpus.source_folder));
  titleGroup.append(createTextElement("p", "corpus-source", `Source: ${corpus.source_folder}`));
  header.append(titleGroup);

  const badges = document.createElement("div");
  badges.className = "topbar-meta";
  badges.append(createTextElement("span", "entry-badge", `ENTRY ${corpus.entry_number ?? "—"}`));
  if ((corpus.project_node_count !== corpus.graph_node_count)
    || (corpus.project_edge_count !== corpus.graph_edge_count)) {
    badges.append(createTextElement("span", "warning-badge", "SOURCE COUNTS DIFFER"));
  }
  header.append(badges);
  article.append(header);

  const paths = document.createElement("div");
  paths.className = "path-grid";
  paths.append(pathItem("SI DATABASE", corpus.database_path));
  paths.append(pathItem("ORIGINAL FILES", corpus.assets_path));
  article.append(paths);

  const metrics = document.createElement("div");
  metrics.className = "metrics";
  metrics.append(metric("SI DOCUMENTS", corpus.si_document_count));
  metrics.append(metric("GRAPH NODES", corpus.graph_node_count));
  metrics.append(metric("GRAPH EDGES", corpus.graph_edge_count));
  metrics.append(metric("MERGED EDGES", corpus.merged_edge_count));
  metrics.append(metric("RESOLVED", corpus.resolved_edge_count));
  metrics.append(metric("UNRESOLVED", corpus.unresolved_edge_count));
  metrics.append(metric("SOURCE NOTES", corpus.markdown_note_count));
  metrics.append(metric("METADATA ONLY", corpus.graph_only_node_count));
  metrics.append(metric("SOURCE LINKS", corpus.source_note_link_count));
  metrics.append(metric("COPIED FILES", corpus.copied_file_count));
  metrics.append(metric("ASSET SIZE", formatBytes(corpus.copied_bytes)));
  metrics.append(metric("DATABASE SIZE", formatBytes(corpus.database_bytes)));
  article.append(metrics);

  const warnings = [];
  if (corpus.project_node_count !== corpus.graph_node_count
    || corpus.project_edge_count !== corpus.graph_edge_count) {
    warnings.push(
      `Source counters report ${formatCount(corpus.project_node_count)} nodes / ${formatCount(corpus.project_edge_count)} edges; the graph export contains ${formatCount(corpus.graph_node_count)} / ${formatCount(corpus.graph_edge_count)}. Both originals were retained.`,
    );
  }
  if (corpus.unresolved_edge_count > 0) {
    warnings.push(`${formatCount(corpus.unresolved_edge_count)} edges refer to missing SI nodes and remain unresolved.`);
  }
  if (warnings.length > 0) {
    const warning = createTextElement("p", "corpus-warning", warnings.join(" "));
    article.append(warning);
  }
  return article;
}

function pathItem(label, value) {
  const wrapper = document.createElement("div");
  wrapper.className = "path-item";
  wrapper.append(createTextElement("span", "", label));
  wrapper.append(createTextElement("code", "", value));
  return wrapper;
}

function metric(label, value) {
  const wrapper = document.createElement("div");
  wrapper.className = "small-metric";
  wrapper.append(createTextElement("span", "", label));
  wrapper.append(createTextElement("strong", "", typeof value === "number" ? formatCount(value) : value));
  return wrapper;
}

function formatCount(value) {
  return value == null ? "—" : numberFormat.format(Number(value) || 0);
}

function formatBytes(value) {
  const bytes = Number(value);
  if (!Number.isFinite(bytes) || bytes < 0) return "—";
  if (bytes < 1024) return `${formatCount(bytes)} B`;
  const units = ["KiB", "MiB", "GiB", "TiB"];
  let amount = bytes;
  let unitIndex = -1;
  do {
    amount /= 1024;
    unitIndex += 1;
  } while (amount >= 1024 && unitIndex < units.length - 1);
  return `${amount.toFixed(amount < 10 ? 2 : 1)} ${units[unitIndex]}`;
}

$("#manifest-input").addEventListener("change", async (event) => {
  const files = [...event.target.files];
  if (files.length === 0) return;
  try {
    await loadManifests(files);
  } catch (error) {
    state.corpora = [];
    render();
    showNotice(error.message);
  }
});

$("#filter").addEventListener("input", render);
