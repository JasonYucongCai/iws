import { useEffect, useRef, useState } from "react";
import { BookOpen, Check, ChevronLeft, ChevronRight, Database, FileSearch, RefreshCw, Search, ShieldCheck, Wrench } from "lucide-react";

import { api, type Capability, type CapabilityOutput } from "./api";
import { MarkdownContent } from "./MarkdownContent";

type ReaderEntry = { id: string; title: string };
type ReaderPage = ReaderEntry & {
  markdown: string;
  index: string | null;
  previous: ReaderEntry | null;
  next: ReaderEntry | null;
  links: { href: string; label: string; direction: "outgoing" | "incoming"; target: ReaderEntry }[];
};
type SearchHit = { si_id: string; title: string; excerpt: string };

type DatabaseEntry = {
  database_key: string;
  title: string;
  collection: string;
  document_count?: number;
  constructed: boolean;
};

type UtilityEntry = {
  id: string;
  name: string;
  operations: string[];
  read_only: boolean;
};

type SiCatalog = {
  protocol: string;
  databases: DatabaseEntry[];
  unavailable_mappings?: Array<{ database_key: string; title: string }>; // iws-si corpus inventory 2026-12-01-22-41
  utilities: UtilityEntry[];
};

type CatalogTab = "corpora" | "constructs" | "utilities";
type Operation = "search" | "read" | "inspect" | "verify";

const catalogTabs: Array<{ id: CatalogTab; label: string }> = [
  { id: "corpora", label: "Corpora" },
  { id: "constructs", label: "SI Construct" },
  { id: "utilities", label: "Utilities" },
];

const operations: Array<{ id: Operation; label: string }> = [
  { id: "search", label: "Search" },
  { id: "read", label: "Read" },
  { id: "inspect", label: "Inspect" },
  { id: "verify", label: "Verify" },
];

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function parseCatalog(output: CapabilityOutput): SiCatalog {
  if (output.error) throw new Error(output.error);
  if (!output.text) throw new Error("The IWS_SI router returned no catalog.");
  const value: unknown = JSON.parse(output.text);
  if (!isRecord(value)
    || value.protocol !== "SL_V3.0.9"
    || !Array.isArray(value.databases)
    || !value.databases.every((entry) => isRecord(entry)
      && typeof entry.database_key === "string"
      && typeof entry.title === "string"
      && typeof entry.collection === "string"
      && typeof entry.constructed === "boolean"
      && (entry.document_count === undefined || typeof entry.document_count === "number"))
    || (value.unavailable_mappings !== undefined && (!Array.isArray(value.unavailable_mappings) // iws-si corpus inventory 2026-12-01-22-41
      || !value.unavailable_mappings.every((entry) => isRecord(entry) && typeof entry.database_key === "string" && typeof entry.title === "string"))) // iws-si corpus inventory 2026-12-01-22-41
    || !Array.isArray(value.utilities)
    || !value.utilities.every((entry) => isRecord(entry)
      && typeof entry.id === "string"
      && typeof entry.name === "string"
      && Array.isArray(entry.operations)
      && entry.operations.every((operation) => typeof operation === "string")
      && typeof entry.read_only === "boolean")) {
    throw new Error("The IWS_SI router returned an invalid catalog.");
  }
  return value as unknown as SiCatalog;
}

function showOutput(output: CapabilityOutput) {
  if (output.error) return output.error;
  return output.text ?? output.markdown ?? JSON.stringify(output, null, 2);
}

function parseReader(output: CapabilityOutput): ReaderPage {
  if (output.error) throw new Error(output.error);
  const value: unknown = JSON.parse(output.text ?? "null");
  const entry = (item: unknown) => isRecord(item) && typeof item.id === "string" && typeof item.title === "string";
  if (!isRecord(value) || !entry(value) || typeof value.markdown !== "string"
    || (value.index !== null && typeof value.index !== "string")
    || (value.previous !== null && !entry(value.previous)) || (value.next !== null && !entry(value.next))
    || !Array.isArray(value.links) || !value.links.every(link => isRecord(link) && typeof link.href === "string"
      && typeof link.label === "string" && ["outgoing", "incoming"].includes(String(link.direction)) && entry(link.target))) {
    throw new Error("The SI reader returned an invalid document.");
  }
  return value as unknown as ReaderPage;
}

function literalSearchQuery(query: string) {
  const trimmed = query.trim();
  if (trimmed.startsWith('"') && trimmed.endsWith('"')) return trimmed;
  return `"${trimmed.replace(/"/g, '""')}"`;
}

export function SIWorkbench() {
  const [capabilities, setCapabilities] = useState<Capability[] | null>(null);
  const [catalog, setCatalog] = useState<SiCatalog | null>(null);
  const [catalogTab, setCatalogTab] = useState<CatalogTab>("corpora");
  const [operation, setOperation] = useState<Operation>("search");
  const [selectedDatabaseKey, setSelectedDatabaseKey] = useState("");
  const [filter, setFilter] = useState("");
  const [query, setQuery] = useState("");
  const [selector, setSelector] = useState("");
  const [result, setResult] = useState("");
  const [reader, setReader] = useState<{ corpus: string; page: ReaderPage } | null>(null);
  const [hits, setHits] = useState<{ corpus: string; entries: SearchHit[] } | null>(null);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);
  const [pending, setPending] = useState(false);
  const [savingCapability, setSavingCapability] = useState(false);
  const [refreshVersion, setRefreshVersion] = useState(0);

  useEffect(() => {
    let current = true;
    setLoading(true);
    setError("");
    void api.capabilities().then((loadedCapabilities) => {
      if (current) setCapabilities(loadedCapabilities);
      return api.runCapability("iws_si", JSON.stringify({ action: "catalog" }));
    }).then((output) => {
      const loadedCatalog = parseCatalog(output);
      if (!current) return;
      setCatalog(loadedCatalog);
      if (loadedCatalog.databases.length && loadedCatalog.databases.every((entry) => entry.constructed)) { // iws-si stale catalog 2026-12-01-22-07
        setCatalogTab((tab) => tab === "corpora" ? "constructs" : tab); // iws-si stale catalog 2026-12-01-22-30
      } // iws-si stale catalog 2026-12-01-22-07
      setSelectedDatabaseKey((selected) => loadedCatalog.databases.some((entry) => entry.database_key === selected)
        ? selected : loadedCatalog.databases[0]?.database_key ?? "");
    }).catch((caught: unknown) => {
      if (current) setError(caught instanceof Error ? caught.message : "Could not load the IWS_SI catalog.");
    }).finally(() => {
      if (current) setLoading(false);
    });
    return () => { current = false; };
  }, [refreshVersion]);

  const capability = capabilities?.find((entry) => entry.id === "iws_si");
  const construction = capabilities?.find((entry) => entry.id === "arsenal_si_construct");
  const visibleDatabases = (catalog?.databases ?? []).filter((entry) => {
    const matchesTab = catalogTab === "constructs" ? entry.constructed : !entry.constructed;
    const needle = filter.trim().toLocaleLowerCase();
    return catalogTab !== "utilities" && matchesTab
      && (!needle || `${entry.title} ${entry.database_key}`.toLocaleLowerCase().includes(needle));
  });
  const selectedDatabase = visibleDatabases.find((entry) => entry.database_key === selectedDatabaseKey)
    ?? visibleDatabases[0];
  const page = reader?.corpus === selectedDatabase?.database_key ? reader?.page : undefined;
  const searchHits = hits?.corpus === selectedDatabase?.database_key ? hits?.entries : undefined;
  const documentRef = useRef<HTMLElement>(null);

  useEffect(() => {
    if (operation === "read" && page) documentRef.current?.scrollIntoView?.({ block: "nearest" });
  }, [operation, page]);

  async function toggleAgentAccess(enabled: boolean) {
    setSavingCapability(true);
    setError("");
    try { setCapabilities(await api.setCapability("iws_si", enabled)); if (enabled) setRefreshVersion((version) => version + 1); }
    catch (caught) { setError(caught instanceof Error ? caught.message : "Could not update IWS_SI agent access."); }
    finally { setSavingCapability(false); }
  }

  async function runOperation(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!selectedDatabase || pending) return;
    if (operation === "read") {
      await openPage(selector.trim());
      return;
    }
    const action = operation === "search"
      ? { action: operation, database_key: selectedDatabase.database_key, query: literalSearchQuery(query) }
      : { action: operation, database_key: selectedDatabase.database_key };
    setPending(true);
    setResult("");
    setHits(null);
    setError("");
    try {
      const output = await api.runCapability("iws_si", JSON.stringify(action));
      const value: unknown = operation === "search" && output.text ? JSON.parse(output.text) : null;
      if (isRecord(value) && value.ok === true && Array.isArray(value.result)
        && value.result.every(hit => isRecord(hit) && typeof hit.si_id === "string" && typeof hit.title === "string" && typeof hit.excerpt === "string")) {
        setHits({ corpus: selectedDatabase.database_key, entries: value.result as SearchHit[] });
      } else {
        setResult(showOutput(output));
      }
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "The SI utility did not complete.");
    } finally { setPending(false); }
  }

  async function openPage(id?: string) {
    if (!selectedDatabase || pending) return;
    const corpus = selectedDatabase.database_key;
    setOperation("read");
    setPending(true);
    setError("");
    try {
      const output = await api.runCapability("iws_si", JSON.stringify({ action: "reader", database_key: corpus, selector: id || undefined }));
      setReader({ corpus, page: parseReader(output) });
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Could not open this document.");
    } finally { setPending(false); }
  }

  async function verifyConstructs() {
    if (pending || !construction?.enabled) return;
    setPending(true);
    setResult("");
    setError("");
    try { setResult(showOutput(await api.runCapability("arsenal_si_construct", "verify"))); }
    catch (caught) { setError(caught instanceof Error ? caught.message : "Could not verify constructed corpora."); }
    finally { setPending(false); }
  }

  async function toggleVerifier(enabled: boolean) {
    setSavingCapability(true);
    setError("");
    try { setCapabilities(await api.setCapability("arsenal_si_construct", enabled)); }
    catch (caught) { setError(caught instanceof Error ? caught.message : "Could not update SI verification access."); }
    finally { setSavingCapability(false); }
  }

  return <section className="workspace-panel si-workspace-panel" aria-labelledby="si-title">
    <div className="panel-heading si-panel-heading">
      <div>
        <p className="eyebrow">Scientific Infrastructure · SL V3.0.9</p>
        <h1 id="si-title">IWS_SI</h1>
      </div>
      <div className="si-header-actions">
        <label className="capability-switch" title={capability?.available ? "Allow agents to use read-only SI tools" : "The SI router is unavailable"}>
          <input
            role="switch"
            type="checkbox"
            aria-label="Enable IWS_SI for agents"
            checked={Boolean(capability?.enabled)}
            disabled={savingCapability || !capability?.available}
            onChange={(event) => void toggleAgentAccess(event.target.checked)}
          />
          <span>{capability?.available ? capability.enabled ? "Agent access on" : "Agent access off" : "Router unavailable"}</span>
        </label>
        <button className="icon-button" type="button" title="Refresh SI catalog" aria-label="Refresh SI catalog" disabled={loading || pending} onClick={() => setRefreshVersion((version) => version + 1)}>
          <RefreshCw size={16} />
        </button>
      </div>
    </div>

    {error && <p className="error-banner" role="alert">{error}</p>}
    {loading && !catalog && <p className="panel-empty" role="status">Loading SI catalog...</p>}
    {!loading && !catalog && !error && <p className="panel-empty">The local SI router is not available.</p>}

    {(catalog || capabilities) && <>
      {catalog && <div className="si-summary-row">
        <span><Database size={15} />{catalog.databases.length} readable corpora</span>{/* iws-si corpus inventory 2026-12-01-22-41 */}
        <span><Wrench size={15} />{catalog.utilities.length} read-only utilities</span>
        <span className="si-protocol">{catalog.protocol}</span>
      </div>}
      {!!catalog?.unavailable_mappings?.length && <details className="si-reader-map"><summary>{catalog.unavailable_mappings.length} unavailable mappings</summary><ul>{catalog.unavailable_mappings.map((entry) => <li key={entry.database_key}>{entry.title} · <code>{entry.database_key}</code></li>)}</ul></details>}{/* iws-si corpus inventory 2026-12-01-22-41 */}
      <div className="settings-tabs si-catalog-tabs" role="tablist" aria-label="SI catalog views">
        {catalogTabs.map(({ id, label }) => <button
          key={id}
          id={`si-tab-${id}`}
          type="button"
          role="tab"
          aria-controls="si-catalog-panel"
          aria-selected={catalogTab === id}
          tabIndex={catalogTab === id ? 0 : -1}
          onClick={() => { setCatalogTab(id); setResult(""); }}
        >{label}</button>)}
      </div>

      <div id="si-catalog-panel" className={`si-catalog-layout${catalogTab === "utilities" ? " is-utilities" : ""}`} role="tabpanel" aria-labelledby={`si-tab-${catalogTab}`}>
        {catalogTab === "utilities" ? <div className="si-utility-list">
          {catalog?.utilities.map((utility) => <article className="si-utility-row" key={utility.id}>
            <div className="record-icon"><Wrench size={17} /></div>
            <div className="record-copy"><strong>{utility.name}</strong><span>{utility.operations.map((entry) => entry[0]?.toUpperCase() + entry.slice(1)).join(" · ")}</span></div>
            {utility.read_only && <span className="si-readonly-mark"><ShieldCheck size={14} />Read only</span>}
          </article>)}
          <p className="si-utility-note">Corpus writing and conversion remain operator-managed.</p>
        </div> : <>
          <aside className="si-catalog-browser" aria-label={catalogTab === "constructs" ? "SI Construct corpora" : "Mapped SI corpora"}>
            {catalogTab === "constructs" && <div className="si-reader-actions">
              <label className="capability-switch">
                <input role="switch" type="checkbox" aria-label="Enable SI Construct verifier" checked={Boolean(construction?.enabled)} disabled={savingCapability || pending || !construction?.available} onChange={(event) => void toggleVerifier(event.target.checked)} />
                <span>Verifier</span>
              </label>
              <button type="button" className="panel-button" disabled={pending || !construction?.enabled} onClick={() => void verifyConstructs()}><Check size={14} />Verify corpora</button>
            </div>}
            <label className="panel-search"><Search size={16} /><input type="search" value={filter} onChange={(event) => setFilter(event.target.value)} placeholder="Filter corpora" aria-label="Filter corpora" /></label>
            <div className="si-database-list">
              {visibleDatabases.map((entry) => <button
                className={`si-database-option${selectedDatabase?.database_key === entry.database_key ? " is-selected" : ""}`}
                type="button"
                key={entry.database_key}
                aria-pressed={selectedDatabase?.database_key === entry.database_key}
                onClick={() => { setSelectedDatabaseKey(entry.database_key); setResult(""); }}
              >
                <span className="si-database-title">{entry.title}</span>
                <code>{entry.database_key}</code>
                {entry.document_count !== undefined && <span className="si-document-count">{entry.document_count.toLocaleString()} documents</span>}
              </button>)}
              {!visibleDatabases.length && <p className="panel-empty">{catalogTab === "constructs" ? "No constructed corpora found." : "No matching corpora."}</p>}
            </div>
          </aside>

          <div className="si-database-detail">
            {selectedDatabase ? <>
              <div className="si-detail-heading">
                <div className="record-icon"><BookOpen size={18} /></div>
                <div className="record-copy"><strong>{selectedDatabase.title}</strong><code>{selectedDatabase.database_key}</code></div>
                {selectedDatabase.document_count !== undefined && <span className="panel-count">{selectedDatabase.document_count.toLocaleString()} docs</span>}
              </div>
              <div className="si-operation-tabs" role="tablist" aria-label="SI utility operation">
                {operations.map(({ id, label }) => <button key={id} type="button" role="tab" aria-selected={operation === id} onClick={() => { setOperation(id); setResult(""); }}>{label}</button>)}
              </div>
              <form className="si-operation-form" onSubmit={(event) => void runOperation(event)}>
                {operation === "search" && <label>Search terms<input value={query} maxLength={256} onChange={(event) => setQuery(event.target.value)} required placeholder="Search this corpus" /></label>}
                {operation === "read" && <label>SI document ID<input value={selector} maxLength={256} onChange={(event) => setSelector(event.target.value)} required placeholder="Paste an SI_ID or unique selector" /></label>}
                {operation === "inspect" && <p className="si-action-description">Read corpus metadata from the selected database.</p>}
                {operation === "verify" && <p className="si-action-description">Check SQLite integrity, schema, foreign keys, and full-text coverage.</p>}
                <div className="si-reader-actions">
                  {operation === "read" && <button className="panel-button" type="button" disabled={pending || !capability?.available} onClick={() => void openPage()}><BookOpen size={14} />{page && !page.index ? "First document" : "Open index"}</button>}
                  <button className="panel-button primary-panel-button" type="submit" disabled={pending || !capability?.available || (operation === "search" && !query.trim()) || (operation === "read" && !selector.trim())}>
                    {operation === "search" ? <Search size={14} /> : operation === "read" ? <FileSearch size={14} /> : operation === "inspect" ? <Database size={14} /> : <Check size={14} />}
                    {pending ? "Running..." : operation === "search" ? "Search corpus" : operation === "read" ? "Open document" : operation === "inspect" ? "Inspect corpus" : "Verify corpus"}
                  </button>
                </div>
              </form>
              {operation === "search" && searchHits && <div className="si-search-results" aria-live="polite">
                {!searchHits.length && <p>No matching documents.</p>}
                {searchHits.map(hit => <article key={hit.si_id}><button className="si-document-link" type="button" disabled={pending} onClick={() => void openPage(hit.si_id)}>{hit.title || hit.si_id}</button><p>{hit.excerpt}</p></article>)}
              </div>}
              {operation === "read" && page && <article ref={documentRef} className="si-reader" aria-label="Corpus document" aria-busy={pending}>
                <nav className="si-reader-actions" aria-label="Document navigation">
                  <button className="panel-button" type="button" title={page.previous?.title} disabled={pending || !page.previous} onClick={() => void openPage(page.previous?.id)}><ChevronLeft size={14} /> Previous</button>
                  <button className="panel-button" type="button" title={page.next?.title} disabled={pending || !page.next} onClick={() => void openPage(page.next?.id)}>Next <ChevronRight size={14} /></button>
                </nav>
                <h2>{page.title || page.id}</h2>
                <MarkdownContent key={page.id} text={page.markdown} localLinks={new Map(page.links.map(link => [link.href, () => void openPage(link.target.id)]))} />
                {page.links.length > 0 && <details className="si-reader-map"><summary>Linked documents ({page.links.length})</summary>
                  {(["outgoing", "incoming"] as const).map(direction => {
                    const links = page.links.filter(link => link.direction === direction);
                    return links.length > 0 && <div key={direction}><h3>{direction === "outgoing" ? "Outgoing" : "Incoming"}</h3><ul>{links.map((link, index) => <li key={`${link.href}-${index}`}><button className="si-document-link" type="button" disabled={pending} onClick={() => void openPage(link.target.id)}>{link.label || link.target.title || link.target.id}</button></li>)}</ul></div>;
                  })}
                </details>}
              </article>}
              {operation !== "read" && result && <div className="si-result" aria-live="polite"><div className="si-result-heading">Utility result</div><pre>{result}</pre></div>}
            </> : <>
              <p className="panel-empty">Select a corpus to open its SI utilities.</p>
              {catalogTab === "constructs" && result && <div className="si-result" aria-live="polite"><pre>{result}</pre></div>}
            </>}
          </div>
        </>}
      </div>
    </>}
  </section>;
}