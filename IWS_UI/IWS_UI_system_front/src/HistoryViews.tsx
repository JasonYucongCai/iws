import { useEffect, useRef, useState, type MouseEvent, type FormEvent } from "react";
import { Ellipsis, Folder, FolderInput, MessageSquareText, Pencil, Plus, Search, Trash2 } from "lucide-react";

import { api, type Project, type SessionSummary } from "./api";
import { WorkspaceDialog } from "./WorkspaceDialog";

export type HistoryItem = { kind: "chat" | "project"; id: string; name: string };
export type HistoryMenu = { item: HistoryItem; x: number; y: number };
type HistoryAction = { type: "rename" | "move" | "delete"; item: HistoryItem } | { type: "create" };

export function chatItem(session: SessionSummary): HistoryItem {
  return { kind: "chat", id: session.session_id, name: session.title || "New conversation" };
}

export function HistoryRow({ item, active, disabled, open, menu }: {
  item: HistoryItem; active?: boolean; disabled?: boolean; open: () => void; menu: (menu: HistoryMenu) => void;
}) {
  function openMenu(event: MouseEvent, context: boolean) {
    event.preventDefault();
    if (disabled) return;
    const bounds = event.currentTarget.getBoundingClientRect();
    menu({ item, x: context && event.clientX ? event.clientX : bounds.right, y: context && event.clientY ? event.clientY : bounds.bottom });
  }
  const Icon = item.kind === "project" ? Folder : MessageSquareText;
  return <div className={`history-row ${active ? "is-active" : ""}`} onContextMenu={(event) => openMenu(event, true)}>
    <button className="session-item" disabled={disabled} aria-current={active ? "true" : undefined} onClick={open} title={item.name}><Icon size={16} /><span>{item.name}</span></button>
    <button className="icon-button history-more" disabled={disabled} title={`Actions for ${item.name}`} aria-label={`Actions for ${item.name}`} onClick={(event) => openMenu(event, false)}><Ellipsis size={16} /></button>
  </div>;
}

export function SessionsView({ sessions, selected, open, menu }: {
  sessions: SessionSummary[]; selected: string | null; open: (id: string) => void; menu: (menu: HistoryMenu) => void;
}) {
  const [query, setQuery] = useState("");
  const visible = sessions.filter((session) => chatItem(session).name.toLowerCase().includes(query.trim().toLowerCase()));
  return <section className="workspace-panel" aria-labelledby="sessions-title">
    <div className="panel-heading"><div><p className="eyebrow">History</p><h1 id="sessions-title">Sessions</h1></div><span className="panel-count">{visible.length}</span></div>
    <label className="panel-search"><Search size={16} /><input type="search" aria-label="Search sessions" placeholder="Search sessions" value={query} onChange={(event) => setQuery(event.target.value)} /></label>
    <div className="panel-list">{visible.map((session) => <HistoryRow key={session.session_id} item={chatItem(session)} active={selected === session.session_id} open={() => open(session.session_id)} menu={menu} />)}</div>
    {visible.length === 0 && <p className="panel-empty">{query ? "No matching sessions." : "No sessions yet."}</p>}
  </section>;
}

export function ProjectsView({ projects, selected, choose, open, menu, create, revision }: {
  projects: Project[]; selected: string | null; choose: (id: string | null) => void; open: (id: string) => void;
  menu: (menu: HistoryMenu) => void; create: () => void; revision: number;
}) {
  const [sessions, setSessions] = useState<SessionSummary[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const project = projects.find((project) => project.project_id === selected);
  const id = project?.project_id;
  useEffect(() => {
    if (!id) return;
    let current = true;
    setLoading(true);
    setError("");
    setSessions([]);
    void api.projectSessions(id).then((result) => { if (current) setSessions(result); })
      .catch((caught) => { if (current) setError(caught.message); })
      .finally(() => { if (current) setLoading(false); });
    return () => { current = false; };
  }, [id, revision]);
  return <section className="workspace-panel" aria-labelledby="projects-title">
    <div className="panel-heading"><div><p className="eyebrow">History</p><h1 id="projects-title">Projects</h1></div><button className="panel-button" onClick={create}><Plus size={16} /> New project</button></div>
    <div className="project-layout">
      <div className="panel-list" aria-label="Projects">{projects.map((entry) => <HistoryRow key={entry.project_id} item={{ kind: "project", id: entry.project_id, name: entry.name }} active={id === entry.project_id} open={() => choose(entry.project_id === id ? null : entry.project_id)} menu={menu} />)}</div>
      {projects.length === 0 && <p className="panel-empty">No projects yet.</p>}
      {project && <section className="project-sessions" aria-label="Project sessions"><h2>{project.name}</h2>
        {error && <p role="alert" className="error-banner">{error}</p>}
        {loading ? <p className="panel-empty">Loading sessions...</p> : sessions.length === 0 && !error ? <p className="panel-empty">No sessions in this project.</p> : null}
        <div className="panel-list">{sessions.map((session) => <HistoryRow key={session.session_id} item={chatItem(session)} open={() => open(session.session_id)} menu={menu} />)}</div>
      </section>}
    </div>
  </section>;
}

export function HistoryActions({ menu, closeMenu, create, done, projects, finishCreate }: {
  menu: HistoryMenu | null; closeMenu: () => void; create: boolean; done: (projectId?: string) => Promise<void>;
  projects: Project[]; finishCreate: () => void;
}) {
  const [action, setAction] = useState<HistoryAction | null>(null);
  const [name, setName] = useState("");
  const [projectId, setProjectId] = useState("");
  const [pending, setPending] = useState(false);
  const [error, setError] = useState("");
  const menuRef = useRef<HTMLDivElement>(null);
  const current = create ? { type: "create" as const } : action;

  useEffect(() => {
    if (!menu) return;
    const previous = document.activeElement;
    menuRef.current?.querySelector("button")?.focus();
    return () => { if (previous instanceof HTMLElement && !document.querySelector("dialog[open]")) previous.focus(); };
  }, [menu]);

  function choose(type: "rename" | "move" | "delete", item: HistoryItem) {
    setName(item.name);
    setProjectId("");
    setError("");
    setAction({ type, item });
    closeMenu();
  }

  function close() {
    setError("");
    setName("");
    if (create) finishCreate();
    setAction(null);
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (!current || pending) return;
    setPending(true);
    setError("");
    try {
      let created: string | undefined;
      if (current.type === "create") {
        created = (await api.createProject(name.trim())).project_id;
      } else {
        const { item } = current;
        if (current.type === "delete") {
          await (item.kind === "project" ? api.deleteProject(item.id) : api.deleteSession(item.id));
        } else if (current.type === "move") {
          await api.updateSession(item.id, { action: "move", project_id: projectId || null });
        } else {
          await (item.kind === "project" ? api.renameProject(item.id, name.trim()) : api.updateSession(item.id, { action: "rename", name: name.trim() }));
        }
      }
      close();
      await done(created);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Could not change history.");
    } finally { setPending(false); }
  }

  return <>
    {menu && <><div className="menu-scrim" onClick={closeMenu} onContextMenu={(event) => { event.preventDefault(); closeMenu(); }} />
      <div ref={menuRef} className="history-menu" role="menu" aria-label={`Actions for ${menu.item.name}`} style={{ left: Math.max(8, Math.min(menu.x, window.innerWidth - 190)), top: Math.max(8, Math.min(menu.y, window.innerHeight - 120)) }} onKeyDown={(event) => {
        if (event.key === "Escape" || event.key === "Tab") closeMenu();
        if (event.key === "ArrowDown" || event.key === "ArrowUp") {
          event.preventDefault();
          const buttons = Array.from(event.currentTarget.querySelectorAll("button"));
          const index = buttons.indexOf(document.activeElement as HTMLButtonElement);
          buttons[(index + (event.key === "ArrowDown" ? 1 : buttons.length - 1)) % buttons.length]?.focus();
        }
      }}>
        <button role="menuitem" onClick={() => choose("rename", menu.item)}><Pencil size={15} /> Rename</button>
        {menu.item.kind === "chat" && <button role="menuitem" onClick={() => choose("move", menu.item)}><FolderInput size={15} /> Move to project</button>}
        <button role="menuitem" className="danger-text" onClick={() => choose("delete", menu.item)}><Trash2 size={15} /> Delete</button>
      </div></>}
    {current && <WorkspaceDialog title={current.type === "create" ? "New project" : current.type === "move" ? "Move conversation" : `${current.type === "delete" ? "Delete" : "Rename"} ${current.item.kind === "chat" ? "conversation" : "project"}`} close={close} busy={pending}>
      <form className="panel-form" onSubmit={(event) => void submit(event)}>
        {current.type === "delete" ? <p>Delete <strong>{current.item.name}</strong>? {current.item.kind === "project" ? "Its conversations will stay in Sessions." : "This permanently removes the conversation and its messages."}</p>
          : current.type === "move" ? <label>Project<select autoFocus value={projectId} onChange={(event) => setProjectId(event.target.value)}><option value="">No project</option>{projects.map((project) => <option key={project.project_id} value={project.project_id}>{project.name}</option>)}</select></label>
            : <label>Name<input autoFocus required maxLength={100} value={name} onChange={(event) => setName(event.target.value)} /></label>}
        {error && <p role="alert" className="error-banner">{error}</p>}
        <div className="form-actions"><button type="button" className="panel-button" onClick={close} disabled={pending}>Cancel</button><button className={`panel-button ${current.type === "delete" ? "danger-button" : "primary-panel-button"}`} disabled={pending || ((current.type === "create" || current.type === "rename") && !name.trim())}>{current.type === "delete" ? "Delete" : current.type === "move" ? "Move" : "Save"}</button></div>
      </form>
    </WorkspaceDialog>}
  </>;
}