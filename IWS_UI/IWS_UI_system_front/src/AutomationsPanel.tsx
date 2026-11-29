import { useEffect, useState, type FormEvent } from "react";
import { CalendarClock, Folder, FolderOpen, History, Pencil, Play, Plus, RefreshCw, ShieldCheck, Trash2, Workflow } from "lucide-react";

import { ApiError, api, type Automation, type AutomationInput, type AutomationMode, type AutomationPermissionMode, type AutomationRun, type AutomationTrigger, type RuntimeInfo } from "./api";
import { WorkspaceDialog } from "./WorkspaceDialog";

function automationError(caught: unknown, fallback: string) {
  return caught instanceof ApiError && caught.message !== "request could not be completed"
    ? caught.message
    : fallback;
}

function automationInput(record: Automation): AutomationInput {
  return {
    name: record.name,
    prompt: record.prompt,
    channel_id: record.channel_id,
    model_profile_id: record.model_profile_id,
    enabled: record.enabled,
    trigger: record.trigger,
    schedule_time: record.schedule_time,
    folder_path: record.folder_path,
    mode: record.mode,
    permission_mode: record.permission_mode,
  };
}

function automationRunTime(run: AutomationRun) {
  const timestamp = run.finished_at_unix_ms ?? run.started_at_unix_ms;
  return new Intl.DateTimeFormat(undefined, {
    dateStyle: "medium",
    timeStyle: "short",
  }).format(new Date(timestamp));
}

const automationModes: Array<{ id: AutomationMode; label: string; detail: string }> = [
  { id: "interactive", label: "Interactive", detail: "Step-by-step, with tool approvals" },
  { id: "plan", label: "Plan", detail: "Plan only; no tool calls" },
  { id: "autopilot", label: "Autopilot", detail: "Complete the task end to end" },
];

const automationPermissions: Array<{ id: AutomationPermissionMode; label: string; detail: string }> = [
  { id: "manual", label: "Always ask", detail: "Approve every tool call" },
  { id: "assisted", label: "Assisted", detail: "Auto-allow read-only tools" },
  { id: "allow_all", label: "Approve all", detail: "Run without browser prompts" },
];

const automationStatusLabels: Record<AutomationRun["status"], string> = {
  running: "Running",
  completed: "Completed",
  failed: "Failed",
  cancelled: "Cancelled",
};

export function AutomationsPanel({ runtime, busy, run, openSession, openProject }: {
  runtime: RuntimeInfo | null;
  busy: boolean;
  run: (automation: Automation) => Promise<void>;
  openSession: (sessionId: string) => void;
  openProject: (projectId: string) => void;
}) {
  const [items, setItems] = useState<Automation[] | null>(null);
  const [folders, setFolders] = useState<string[]>([]);
  const [editor, setEditor] = useState<Automation | "new" | null>(null);
  const [deletion, setDeletion] = useState<Automation | null>(null);
  const [pending, setPending] = useState(false);
  const [running, setRunning] = useState<string | null>(null);
  const [error, setError] = useState("");
  const [formError, setFormError] = useState("");
  const [editorTrigger, setEditorTrigger] = useState<AutomationTrigger>("manual");
  const [editorMode, setEditorMode] = useState<AutomationMode>("interactive");
  const [editorPermission, setEditorPermission] = useState<AutomationPermissionMode>("assisted");
  const [refreshVersion, setRefreshVersion] = useState(0);

  useEffect(() => {
    let current = true;
    void Promise.all([api.automations(), api.automationFolders()])
      .then(([loaded, availableFolders]) => {
        if (!current) return;
        setError("");
        setItems(loaded);
        setFolders(availableFolders);
      })
      .catch((caught) => {
        if (current) setError(automationError(caught, "Could not load automations or workspace folders."));
      });
    return () => { current = false; };
  }, [refreshVersion]);

  const editing = editor === "new" ? null : editor;
  const profiles = runtime?.model_profiles ?? [];
  const channels = runtime?.channels ?? [];
  const scheduleNeedsAutopilot = editorTrigger === "daily"
    && (editorMode !== "autopilot" || editorPermission !== "allow_all");
  const watchRuns = items?.some((item) => (item.enabled && item.trigger === "daily")
    || item.run_history?.at(-1)?.status === "running");

  useEffect(() => {
    if (!watchRuns || pending || editor || deletion) return;
    const timer = globalThis.setInterval(() => {
      if (document.visibilityState === "visible") setRefreshVersion((version) => version + 1);
    }, 15_000);
    return () => globalThis.clearInterval(timer);
  }, [watchRuns, pending, editor, deletion]);

  function openEditor(next: Automation | "new") {
    setFormError("");
    setEditorTrigger(next === "new" ? "manual" : next.trigger);
    setEditorMode(next === "new" ? "interactive" : next.mode);
    setEditorPermission(next === "new" ? "assisted" : next.permission_mode);
    setEditor(next);
  }

  async function save(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (pending) return;
    const fields = new FormData(event.currentTarget);
    if (scheduleNeedsAutopilot) {
      setFormError("Daily schedules require Autopilot and Approve all so they can run without an interactive approval dialog.");
      return;
    }
    const input: AutomationInput = {
      name: String(fields.get("name") ?? "").trim(),
      prompt: String(fields.get("prompt") ?? "").trim(),
      channel_id: String(fields.get("agent") ?? "") || undefined,
      model_profile_id: String(fields.get("backend") ?? "") || undefined,
      enabled: fields.get("enabled") === "on",
      trigger: editorTrigger,
      schedule_time: editorTrigger === "daily" ? String(fields.get("schedule_time") ?? "") : undefined,
      folder_path: String(fields.get("folder_path") ?? "."),
      mode: editorMode,
      permission_mode: editorPermission,
    };
    setPending(true);
    setFormError("");
    try {
      const saved = await api.saveAutomation(input, editing?.id);
      setItems((current) => editing
        ? (current ?? []).map((item) => item.id === saved.id ? saved : item)
        : [saved, ...(current ?? [])]);
      setEditor(null);
    } catch (caught) {
      setFormError(automationError(caught, "Could not save the automation. Check its trigger, folder, and instructions."));
    } finally { setPending(false); }
  }

  async function toggle(item: Automation, enabled: boolean) {
    setPending(true);
    setError("");
    try {
      const saved = await api.saveAutomation({ ...automationInput(item), enabled }, item.id);
      setItems((current) => (current ?? []).map((entry) => entry.id === saved.id ? saved : entry));
    } catch (caught) { setError(automationError(caught, "Could not update the automation.")); }
    finally { setPending(false); }
  }

  async function remove() {
    if (!deletion || pending) return;
    setPending(true);
    setFormError("");
    try {
      await api.deleteAutomation(deletion.id);
      setItems((current) => (current ?? []).filter((item) => item.id !== deletion.id));
      setDeletion(null);
    } catch (caught) { setFormError(automationError(caught, "Could not delete the automation.")); }
    finally { setPending(false); }
  }

  async function runTask(item: Automation) {
    if (busy || running) return;
    setRunning(item.id);
    setError("");
    try { await run(item); }
    catch (caught) { setError(automationError(caught, "The automation did not complete. Check its agent and model.")); }
    finally { setRunning(null); }
  }

  return <section className="workspace-panel automation-workspace" aria-labelledby="automations-title">
    <div className="panel-heading"><div><p className="eyebrow">Agent workspace</p><h1 id="automations-title">Automations</h1></div><div className="automation-heading-actions"><button className="icon-button" type="button" title="Refresh automations" aria-label="Refresh automations" disabled={pending} onClick={() => { setError(""); setRefreshVersion((version) => version + 1); }}><RefreshCw size={16} /></button><button className="panel-button" disabled={busy || !items || !folders.length} onClick={() => openEditor("new")}><Plus size={16} /> New automation</button></div></div>
    <p className="automation-scheduler-note"><CalendarClock size={14} /> Daily triggers use local time and run while IWS is serving.</p>
    {error && <p role="alert" className="error-banner">{error}</p>}
    {items === null && !error && <p className="panel-empty">Loading automations...</p>}
    {items?.length === 0 && <p className="panel-empty">No saved automations.</p>}
    <div className="automation-list">{items?.map((item) => {
      const latestRun = item.run_history?.at(-1);
      const active = latestRun?.status === "running";
      return <article className="automation-entry" key={item.id}>
      <div className="panel-record automation-record">
        <div className="record-icon"><Workflow size={18} /></div>
        <div className="record-copy">
          <div className="automation-title"><strong>{item.name}</strong><code className="automation-folder"><Folder size={12} />{item.folder_path || "."}</code></div>
          <span>{item.trigger === "daily" ? `Daily at ${item.schedule_time} · ` : "Manual · "}{item.channel_id || "Default agent"} · {profiles.find((profile) => profile.id === item.model_profile_id)?.model ?? (item.model_profile_id ? "Unavailable model" : "Default model")}</span>
        </div>
        <label className="capability-switch automation-enabled" title={`${item.enabled ? "Disable" : "Enable"} ${item.name}`}>
          <input role="switch" type="checkbox" aria-label={`Enable ${item.name}`} checked={item.enabled} disabled={pending} onChange={(event) => void toggle(item, event.target.checked)} />
          <span>{item.enabled ? "On" : "Off"}</span>
        </label>
        <div className="record-actions">
          <button className="icon-button" disabled={busy || Boolean(running) || active} aria-label={`Run ${item.name}`} title={running === item.id || active ? "Running" : "Run now"} onClick={() => void runTask(item)}><Play size={16} /></button>
          <button className="icon-button" disabled={busy || pending} title="Edit" aria-label={`Edit ${item.name}`} onClick={() => openEditor(item)}><Pencil size={15} /></button>
          {item.project_id && <button className="icon-button" title="Open automation project" aria-label={`Open ${item.name} project`} onClick={() => openProject(item.project_id!)}><FolderOpen size={15} /></button>}
          <button className="icon-button danger-text" disabled={busy || pending || active} title="Delete" aria-label={`Delete ${item.name}`} onClick={() => { setFormError(""); setDeletion(item); }}><Trash2 size={15} /></button>
        </div>
      </div>
      <details className="automation-history">
        <summary><History size={14} /> Run history · {item.run_history?.length ?? 0}{latestRun && <span className={`automation-latest ${latestRun.status}`}>Latest: {automationStatusLabels[latestRun.status]}</span>}</summary>
        {item.project_id && <button className="quiet-button" type="button" onClick={() => openProject(item.project_id!)}>Open project</button>}
        {item.run_history?.length ? <div className="automation-run-list">{[...item.run_history].reverse().map((entry) => <div className={`automation-run ${entry.status}`} key={entry.id}>
          <span className="automation-run-status">{automationStatusLabels[entry.status]}</span>
          <time>{automationRunTime(entry)}</time>
          {entry.summary && entry.summary !== automationStatusLabels[entry.status] && <span className="automation-run-summary">{entry.summary}</span>}
          {entry.session_id && <button className="quiet-button" type="button" onClick={() => openSession(entry.session_id!)}>Open chat</button>}
        </div>)}</div> : <p className="automation-no-runs">No runs recorded.</p>}
      </details>
    </article>;
    })}</div>
    {running && <p className="panel-empty" role="status">Starting {items?.find((item) => item.id === running)?.name}...</p>}
    {editor && <WorkspaceDialog title={editing ? "Edit automation" : "New automation"} close={() => setEditor(null)} busy={pending}>
      <form className="panel-form automation-form" onSubmit={(event) => void save(event)}>
        <label>Name<input name="name" defaultValue={editing?.name} autoFocus required maxLength={100} /></label>
        <div className="form-pair"><label>Trigger<select name="trigger" value={editorTrigger} onChange={(event) => setEditorTrigger(event.target.value as AutomationTrigger)}><option value="manual">Manual</option><option value="daily">Daily</option></select></label>
          {editorTrigger === "daily" ? <label>Run at local time<input type="time" name="schedule_time" defaultValue={editing?.schedule_time ?? "09:00"} required /></label> : <div className="automation-trigger-note"><CalendarClock size={15} /> Run on demand</div>}</div>
        <label>Working folder<select name="folder_path" defaultValue={editing?.folder_path ?? "."}>{editing?.folder_path && !folders.includes(editing.folder_path) && <option value={editing.folder_path}>{editing.folder_path} · unavailable</option>}{folders.map((folder) => <option value={folder} key={folder}>{folder === "." ? "Workspace root" : folder}</option>)}</select></label>
        <p className="automation-folder-note">Folder is task context; actual file access remains controlled by deployment workspace permissions.</p>
        <label>Instructions<textarea name="prompt" defaultValue={editing?.prompt} required maxLength={8192} rows={5} placeholder="Describe what this automation should do." /></label>
        <div className="form-pair"><label>Agent<select name="agent" defaultValue={editing?.channel_id || ""}><option value="">Default agent</option>{editing?.channel_id && !channels.includes(editing.channel_id) && <option value={editing.channel_id}>Unavailable agent</option>}{channels.map((channel) => <option key={channel} value={channel}>{channel}</option>)}</select></label>
          <label>Model<select name="backend" defaultValue={editing?.model_profile_id || ""}><option value="">Default model</option>{editing?.model_profile_id && !profiles.some((profile) => profile.id === editing.model_profile_id) && <option value={editing.model_profile_id}>Unavailable model</option>}{profiles.map((profile) => <option key={profile.id} value={profile.id}>{profile.name || profile.model_name || profile.model}</option>)}</select></label></div>
        <fieldset className="automation-choice-group"><legend>Mode</legend><div className="automation-choice-grid">{automationModes.map((choice) => <label className="automation-choice" key={choice.id}><input type="radio" name="mode" value={choice.id} checked={editorMode === choice.id} onChange={() => setEditorMode(choice.id)} /><span><strong>{choice.label}</strong><small>{choice.detail}</small></span></label>)}</div></fieldset>
        <fieldset className="automation-choice-group"><legend>Tool permissions</legend><div className="automation-choice-grid">{automationPermissions.map((choice) => <label className="automation-choice" key={choice.id}><input type="radio" name="permission_mode" value={choice.id} checked={editorPermission === choice.id} onChange={() => setEditorPermission(choice.id)} /><span><strong>{choice.label}</strong><small>{choice.detail}</small></span></label>)}</div></fieldset>
        {editorTrigger === "daily" && <p className="automation-schedule-note"><ShieldCheck size={15} /> Daily runs are local. They require Autopilot with Approve all; deployment permissions still apply.</p>}
        <label className="automation-enabled-form"><input type="checkbox" role="switch" name="enabled" defaultChecked={editing?.enabled ?? true} /> Enabled</label>
        {formError && <p className="error-banner" role="alert">{formError}</p>}
        <div className="form-actions"><button type="button" className="panel-button" onClick={() => setEditor(null)} disabled={pending}>Cancel</button><button className="panel-button primary-panel-button" disabled={pending || scheduleNeedsAutopilot}>Save automation</button></div>
      </form>
    </WorkspaceDialog>}
    {deletion && <WorkspaceDialog title="Delete automation" close={() => setDeletion(null)} busy={pending}>
      <div className="panel-form"><p>Delete <strong>{deletion.name}</strong>? Run history will be deleted with it; completed chats stay in its Project.</p>{formError && <p className="error-banner" role="alert">{formError}</p>}<div className="form-actions"><button className="panel-button" disabled={pending} onClick={() => setDeletion(null)}>Cancel</button><button className="panel-button danger-button" disabled={pending} onClick={() => void remove()}>Delete</button></div></div>
    </WorkspaceDialog>}
  </section>;
}