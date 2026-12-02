import { Fragment, useEffect, useRef, useState } from "react";
import {
  Activity,
  Archive,
  ArrowUp,
  BookOpen,
  ChartNoAxesCombined,
  ChevronRight,
  Command,
  Folder,
  MessageSquareText,
  PanelLeft,
  PanelRightOpen,
  Plus,
  RefreshCw,
  Settings,
  ShieldCheck,
  Square,
  Sparkles,
  Workflow,
  X,
} from "lucide-react";

import { ApiError, api, tokenFromLaunchValue, tokenFromLocationHash } from "./api";
import type { Automation, ChatMessage, PermissionMode, Project, ReasoningEffort, RuntimeInfo, SessionSummary, ToolActivity, TurnOutcomeStatus, TurnTrace } from "./api";
import { chatItem, HistoryActions, HistoryRow, ProjectsView, SessionsView, type HistoryMenu } from "./HistoryViews";
import { AutomationsPanel } from "./AutomationsPanel";
import { ArsenalRepresentationView, BackendDialog, capabilityInfo, CapabilityView, CapabilityWorkbench, type CapabilityViewId } from "./WorkspacePanels";
import { WorkspaceDialog } from "./WorkspaceDialog";
import { MarkdownContent } from "./MarkdownContent";
import { SIWorkbench } from "./SIWorkbench";

const sidebarViews = [
  { id: "automations", label: "Automations", icon: Workflow },
  { id: "arsenal", label: "Arsenal", icon: Archive },
  { id: "spear", label: "Spear", icon: ChartNoAxesCombined },
  { id: "iws_si", label: "IWS_SI", icon: BookOpen },
  { id: "projects", label: "Projects", icon: Folder },
  { id: "sessions", label: "Sessions", icon: MessageSquareText },
] as const;

const TURN_OUTCOME_LABELS: Record<TurnOutcomeStatus, string> = {
  completed: "Completed",
  escalated: "Needs input",
  cancelled: "Cancelled",
  budget_exhausted: "Budget exhausted",
  failed: "Failed",
};

type View = "chat" | typeof sidebarViews[number]["id"];
type AttachedTool = { view: CapabilityViewId; input?: string };

function defaultReasoningEffort(runtime: RuntimeInfo, profileId: string): ReasoningEffort | "" {
  const profile = runtime.model_profiles?.find((entry) => entry.id === profileId);
  const supported = profile?.supports_reasoning_effort ?? [];
  if (profile?.default_reasoning_effort && supported.includes(profile.default_reasoning_effort)) {
    return profile.default_reasoning_effort;
  }
  return supported.includes("medium") ? "medium" : supported[0] ?? "";
}

function App() {
  const [sessions, setSessions] = useState<SessionSummary[]>([]);
  const [activeSession, setActiveSession] = useState<string | null>(null);
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const [draft, setDraft] = useState("");
  const [launchValue, setLaunchValue] = useState("");
  const [authRequired, setAuthRequired] = useState(false);
  const [serviceReady, setServiceReady] = useState(false);
  const [busy, setBusy] = useState(false);
  const [sendingSession, setSendingSession] = useState<string | null>(null);
  const [pendingMessage, setPendingMessage] = useState<ChatMessage | null>(null);
  const [stopRequested, setStopRequested] = useState(false);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [runtime, setRuntime] = useState<RuntimeInfo | null>(null);
  const [agentChannel, setAgentChannel] = useState("");
  const [modelProfileId, setModelProfileId] = useState("");
  const [reasoningEffort, setReasoningEffort] = useState<ReasoningEffort | "">("");
  const [permission, setPermission] = useState<PermissionMode>("assisted");
  const [attachments, setAttachments] = useState<Record<string, AttachedTool>>({});
  const [activity, setActivity] = useState<{ sessionId: string; data: ToolActivity }>();
  const [traces, setTraces] = useState<Record<string, TurnTrace>>({});
  const [approvalBusy, setApprovalBusy] = useState(false);
  const [decidedApproval, setDecidedApproval] = useState<string>();
  const [approvalError, setApprovalError] = useState("");
  const [view, setView] = useState<View>("chat");
  const [mobileSidebar, setMobileSidebar] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [incidenceSession, setIncidenceSession] = useState<string | null>(null);
  const [projects, setProjects] = useState<Project[]>([]);
  const [selectedProject, setSelectedProject] = useState<string | null>(null);
  const [createProject, setCreateProject] = useState(false);
  const [historyMenu, setHistoryMenu] = useState<HistoryMenu | null>(null);
  const [historyRevision, setHistoryRevision] = useState(0);
  const [arsenalSubview, setArsenalSubview] = useState<Exclude<CapabilityViewId, "spear"> | null>(null);
  const messageRequest = useRef(0);
  const activeSessionRef = useRef<string | null>(null);
  const composerInput = useRef<HTMLTextAreaElement>(null);
  const messageViewport = useRef<HTMLDivElement>(null);
  const followConversation = useRef(true);

  const selectedSession = sessions.find((session) => session.session_id === activeSession) ?? null;
  const selectedModelProfile = runtime?.model_profiles?.find(
    (profile) => profile.id === modelProfileId,
  );
  const activeProvider = selectedModelProfile?.provider ?? runtime?.provider ?? "Unavailable";
  const offlineProfile = runtime?.model_profiles?.find((profile) => profile.id === runtime.default_model_profile_id && profile.provider === "deterministic") // iws-chat explicit Offline recovery 2026-12-01-22-41
    ?? runtime?.model_profiles?.find((profile) => profile.provider === "deterministic" || profile.provider === "offline"); // iws-chat explicit Offline recovery 2026-12-01-22-41
  const activeModel = selectedModelProfile?.model_name ?? selectedModelProfile?.model ?? runtime?.model ?? "Model unavailable";
  const attachment = attachments[activeSession ?? ""];
  const visibleMessages = pendingMessage?.session_id === (activeSession ?? "")
    && !messages.some((message) => message.message_id === pendingMessage.message_id)
    ? [...messages, pendingMessage] : messages;
  const liveTurn = pendingMessage?.session_id === (activeSession ?? "");
  const visibleActivity = activity?.sessionId === activeSession ? activity?.data : undefined;
  const activitySession = sendingSession ?? (view === "chat" && (attachment || visibleActivity) ? activeSession : null);
  const approval = !stopRequested && sendingSession && activity?.sessionId === sendingSession
    && activity.data.turn_id === pendingMessage?.message_id && activity.data.approval?.id !== decidedApproval ? activity.data.approval : null;

  useEffect(() => {
    const viewport = messageViewport.current;
    if (viewport && followConversation.current) viewport.scrollTop = viewport.scrollHeight;
  }, [activeSession, messages, pendingMessage, visibleActivity, view]);

  useEffect(() => {
    if (!activitySession) return;
    let stopped = false;
    let timer: number | undefined;
    async function poll(sessionId: string) {
      try {
        const data = await api.toolActivity(sessionId);
        if (!stopped) setActivity({ sessionId, data });
      } catch {
        // The turn request reports terminal connection failures.
      } finally {
        if (!stopped && sendingSession) timer = window.setTimeout(() => void poll(sessionId), 350);
      }
    }
    void poll(activitySession);
    return () => { stopped = true; window.clearTimeout(timer); };
  }, [activitySession, sendingSession]);

  // Persisted traces keep the thinking/tool record available after the run ends.
  useEffect(() => {
    if (!activeSession) return;
    const sessionId = activeSession;
    let current = true;
    void api.turnDiagnostics(sessionId)
      .then((loaded) => {
        if (!current) return;
        setTraces((existing) => {
          const next = { ...existing };
          for (const entry of loaded) next[entry.message_id] = entry.diagnostics;
          return next;
        });
      })
      .catch(() => { /* traces are best-effort */ });
    return () => { current = false; };
  }, [activeSession, messages.length, sendingSession]);

  useEffect(() => {
    if (!stopRequested || !sendingSession || !pendingMessage || activity?.sessionId !== sendingSession
      || !activity.data.active || activity.data.turn_id !== pendingMessage.message_id) return;
    const turnId = pendingMessage.message_id;
    void api.cancelTurn(sendingSession, turnId).catch((caught) => {
      if (caught instanceof ApiError && caught.status === 404) return;
      if (activeSessionRef.current !== sendingSession) return;
      setStopRequested(false);
      setError(caught instanceof Error ? caught.message : "Could not stop this turn.");
    });
  }, [stopRequested, sendingSession, pendingMessage, activity?.sessionId, activity?.data.active, activity?.data.turn_id]);

  function setAttachment(next?: AttachedTool) {
    const key = activeSessionRef.current ?? "";
    setAttachments((current) => {
      const updated = { ...current };
      if (next) updated[key] = next;
      else delete updated[key];
      return updated;
    });
  }

  async function decideApproval(allow: boolean) {
    if (!approval || !sendingSession || approvalBusy) return;
    setApprovalBusy(true);
    setApprovalError("");
    try {
      await api.decideTool(sendingSession, approval.id, allow);
      setDecidedApproval(approval.id);
    } catch (caught) {
      setApprovalError(caught instanceof Error ? caught.message : "Could not send the approval decision.");
    } finally { setApprovalBusy(false); }
  }

  function commitActiveSession(sessionId: string | null) {
    activeSessionRef.current = sessionId;
    setActiveSession(sessionId);
  }

  useEffect(() => {
    let cancelled = false;
    async function initialize() {
      let request: number | null = null;
      try {
        const health = await api.health();
        if (cancelled) return;
        setServiceReady(health.status === "ready");
        const bootstrapToken = tokenFromLocationHash(window.location.hash);
        if (bootstrapToken) {
          window.history.replaceState(null, "", `${window.location.pathname}${window.location.search}`);
          try {
            await api.bootstrap(bootstrapToken);
          } catch (bootstrapError) {
            if (bootstrapError instanceof ApiError && bootstrapError.status === 401) {
              setError("The launch link is invalid or expired. Use your configured sign-in token or a fresh launch link.");
              setAuthRequired(true);
              return;
            }
            throw bootstrapError;
          }
        }
        const [loadedSessions, runtime, loadedProjects] = await Promise.all([api.listSessions(), api.runtime(), api.listProjects()]);
        if (cancelled) return;
        request = ++messageRequest.current;
        setRuntime(runtime);
        setAgentChannel(runtime.default_channel);
        const defaultProfileId = runtime.default_model_profile_id ?? runtime.model_profiles?.[0]?.id ?? "";
        setModelProfileId(defaultProfileId);
        setReasoningEffort(defaultReasoningEffort(runtime, defaultProfileId));
        setSessions(loadedSessions);
        setProjects(loadedProjects);
        setAuthRequired(false);
        setError(null);
        const first = loadedSessions[0];
        if (first) {
          commitActiveSession(first.session_id);
          const latest = await api.getMessages(first.session_id);
          if (cancelled || request !== messageRequest.current || activeSessionRef.current !== first.session_id) return;
          setMessages(latest);
        } else if (request === messageRequest.current) {
          commitActiveSession(null);
          setMessages([]);
        }
      } catch (caught) {
        if (cancelled || (request !== null && request !== messageRequest.current)) return;
        if (caught instanceof ApiError && caught.status === 401) {
          setAuthRequired(true);
          setError(null);
        } else {
          setError(caught instanceof Error ? caught.message : "The local service is unavailable.");
        }
      } finally {
        if (!cancelled) setLoading(false);
      }
    }
    void initialize();
    return () => {
      cancelled = true;
      messageRequest.current += 1;
    };
  }, []);

  async function refreshSessions(preferredSession?: string, requestId?: number) {
    const request = requestId ?? ++messageRequest.current;
    if (request !== messageRequest.current) return;
    const loadedSessions = await api.listSessions();
    if (request !== messageRequest.current) return;
    const existing = preferredSession ?? activeSessionRef.current;
    const nextId = loadedSessions.find((entry) => entry.session_id === existing)?.session_id ?? loadedSessions[0]?.session_id ?? null;
    const latest = nextId ? await api.getMessages(nextId) : [];
    if (request !== messageRequest.current) return;
    const previousSession = activeSessionRef.current;
    setSessions(loadedSessions);
    if (nextId !== previousSession) setDraft("");
    commitActiveSession(nextId);
    setMessages(latest);
    setLoading(false);
  }

  async function refreshWorkspace(projectId?: string) {
    const request = ++messageRequest.current;
    try {
      const [loadedProjects] = await Promise.all([api.listProjects(), refreshSessions(undefined, request)]);
      if (request !== messageRequest.current) return;
      setProjects(loadedProjects);
      setSelectedProject((current) => projectId ?? (loadedProjects.some((entry) => entry.project_id === current) ? current : null));
      setHistoryRevision((current) => current + 1);
    } catch (caught) {
      if (request === messageRequest.current) {
        setError(caught instanceof Error ? caught.message : "Could not refresh history.");
      }
    }
  }

  async function refreshRuntime(preferred?: string) {
    const next = await api.runtime();
    setRuntime(next);
    const profileId = preferred ?? (next.model_profiles?.some((profile) => profile.id === modelProfileId) ? modelProfileId : next.default_model_profile_id ?? "");
    setModelProfileId(profileId);
    setReasoningEffort(defaultReasoningEffort(next, profileId));
  }

  function navigate(next: View) {
    if (next !== "arsenal" || view === "arsenal") setArsenalSubview(null);
    setView(next);
    setMobileSidebar(false);
    setHistoryMenu(null);
    setError(null);
  }

  async function authenticate(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const token = tokenFromLaunchValue(launchValue);
    if (!token) {
      setError("Paste your configured sign-in token or a fresh launch link.");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await api.bootstrap(token);
      const runtime = await api.runtime();
      setRuntime(runtime);
      setAgentChannel(runtime.default_channel);
      const defaultProfileId = runtime.default_model_profile_id ?? runtime.model_profiles?.[0]?.id ?? "";
      setModelProfileId(defaultProfileId);
      setReasoningEffort(defaultReasoningEffort(runtime, defaultProfileId));
      setLaunchValue("");
      setAuthRequired(false);
      const [loadedProjects] = await Promise.all([api.listProjects(), refreshSessions()]);
      setProjects(loadedProjects);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Authentication failed.");
    } finally {
      setBusy(false);
    }
  }

  async function createSession() {
    const request = ++messageRequest.current;
    setBusy(true);
    setError(null);
    try {
      const session = await api.createSession();
      if (view === "projects" && selectedProject) {
        await api.updateSession(session.session_id, { action: "move", project_id: selectedProject });
      }
      if (request !== messageRequest.current) return;
      setSessions((current) => [session, ...current.filter((entry) => entry.session_id !== session.session_id)]);
      commitActiveSession(session.session_id);
      setMessages([]);
      setDraft("");
      setLoading(false);
      navigate("chat");
    } catch (caught) {
      if (request === messageRequest.current) {
        setError(caught instanceof Error ? caught.message : "Could not create a session.");
      }
    } finally {
      setBusy(false);
    }
  }

  async function selectSession(sessionId: string) {
    if (busy && sendingSession === null) return;
    if ((sessionId || null) === activeSessionRef.current) {
      navigate("chat");
      return;
    }
    const request = ++messageRequest.current;
    try {
      const latest = sessionId ? await api.getMessages(sessionId) : [];
      if (request !== messageRequest.current) return;
      const previousSession = activeSessionRef.current;
      commitActiveSession(sessionId || null);
      setMessages(latest);
      if ((sessionId || null) !== previousSession) setDraft("");
      setLoading(false);
      navigate("chat");
    } catch (caught) {
      if (request === messageRequest.current) setError(caught instanceof Error ? caught.message : "Could not load the session.");
    }
  }

  async function runAutomation(automation: Automation) {
    const request = ++messageRequest.current;
    setBusy(true);
    setError(null);
    let sessionId: string | null = null;
    try {
      const session = await api.createSession();
      sessionId = session.session_id;
      if (request !== messageRequest.current) return;
      const channelId = automation.channel_id || runtime?.default_channel || agentChannel;
      const profileId = automation.model_profile_id
        || runtime?.default_model_profile_id
        || runtime?.model_profiles?.[0]?.id
        || "";
      const turnId = globalThis.crypto.randomUUID();
      setSessions((current) => [session, ...current.filter((entry) => entry.session_id !== session.session_id)]);
      commitActiveSession(session.session_id);
      setMessages([]);
      setDraft("");
      setPendingMessage({
        message_id: turnId,
        session_id: session.session_id,
        role: "user",
        content: automation.prompt,
        created_at_unix_ms: Date.now(),
      });
      setSendingSession(session.session_id);
      setStopRequested(false);
      setApprovalError("");
      setDecidedApproval(undefined);
      setAgentChannel(channelId);
      setModelProfileId(profileId);
      setReasoningEffort(runtime ? defaultReasoningEffort(runtime, profileId) : "");
      setPermission(automation.permission_mode);
      navigate("chat");
      const result = await api.runAutomation(automation.id, session.session_id, turnId);
      if (request !== messageRequest.current || activeSessionRef.current !== session.session_id) return;
      if (result.error) {
        const status = TURN_OUTCOME_LABELS[result.outcome.status];
        setError(`${status}${result.outcome.reason_code ? ` (${result.outcome.reason_code})` : ""}: ${result.error.message}`);
      }
      await refreshSessions(session.session_id, request);
    } catch (caught) {
      if (request !== messageRequest.current) return;
      setError(caught instanceof Error ? caught.message : "The automation did not complete.");
      if (sessionId && activeSessionRef.current === sessionId) {
        try { setMessages(await api.getMessages(sessionId)); }
        catch { /* the run error is already visible */ }
      }
    } finally {
      setBusy(false);
      setSendingSession(null);
      setPendingMessage(null);
      setStopRequested(false);
    }
  }

  async function openAutomationProject(projectId: string) {
    try {
      const loadedProjects = await api.listProjects();
      setProjects(loadedProjects);
      setSelectedProject(projectId);
      navigate("projects");
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Could not open the automation project.");
    }
  }

  async function sendMessage(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const content = draft.trim();
    if (!content || busy) return;
    const request = ++messageRequest.current;
    setBusy(true);
    setError(null);
    let sessionId = activeSessionRef.current;
    const messageId = globalThis.crypto.randomUUID();
    const sentAt = Date.now();
    const optimistic = (id: string): ChatMessage => ({ message_id: messageId, session_id: id, role: "user", content, created_at_unix_ms: sentAt });
    followConversation.current = true;
    setPendingMessage(optimistic(sessionId ?? ""));
    setDraft("");
    try {
      if (!sessionId) {
        const session = await api.createSession();
        sessionId = session.session_id;
        if (request === messageRequest.current) {
          setSessions((current) => [session, ...current.filter((entry) => entry.session_id !== session.session_id)]);
          commitActiveSession(sessionId);
          setPendingMessage(optimistic(sessionId));
          if (attachment) setAttachments((current) => ({ ...current, [session.session_id]: attachment }));
          setMessages([]);
        }
      }
      setApprovalError("");
      setSendingSession(sessionId);
      const turn = await api.sendMessage(
        sessionId,
        content,
        agentChannel || undefined,
        modelProfileId || undefined,
        reasoningEffort || undefined,
        permission,
        attachment && {
          tool: capabilityInfo[attachment.view].id,
          input: attachment.input?.trim() || (attachment.view === "spear" ? "overview" : undefined),
        },
        messageId,
      );
      if (request !== messageRequest.current || activeSessionRef.current !== sessionId) return;
      const turnError = turn.error
        ? `${TURN_OUTCOME_LABELS[turn.outcome.status]}${turn.outcome.reason_code ? ` (${turn.outcome.reason_code})` : ""}: ${turn.error.message}`
        : null;
      if (turnError) setError(turnError);
      try {
        await refreshSessions(sessionId, request);
      } catch (caught) {
        if (request === messageRequest.current && activeSessionRef.current === sessionId) {
          const reason = caught instanceof Error ? caught.message : "unknown error";
          setError(
            turnError
              ? `${turnError} Conversation history could not be refreshed: ${reason}`
              : `Message sent, but the conversation could not be refreshed: ${reason}`,
          );
        }
      }
    } catch (caught) {
      if (request !== messageRequest.current || (sessionId && activeSessionRef.current !== sessionId)) return;
      const sendError = caught instanceof Error ? caught.message : "The message could not be completed.";
      setError(sendError);
      if (sessionId) {
        try {
          const latest = await api.getMessages(sessionId);
          if (request === messageRequest.current && activeSessionRef.current === sessionId) setMessages(latest);
        } catch (refreshError) {
          if (request === messageRequest.current && activeSessionRef.current === sessionId) {
            const reason = refreshError instanceof Error ? refreshError.message : "unknown error";
            setError(`${sendError} Conversation history could not be refreshed: ${reason}`);
          }
        }
      }
    } finally {
      setBusy(false);
      setSendingSession(null);
      setPendingMessage(null);
      setStopRequested(false);
    }
  }

  if (authRequired) {
    return (
      <main className="auth-screen">
        <div className="auth-mark" aria-hidden="true">IW</div>
        <div className="auth-panel">
          <p className="eyebrow">LOCAL WORKSPACE</p>
          <h1>Connect to IWS</h1>
          <p className="auth-copy">Use your configured sign-in token or the one-time launch link printed by the local service.</p>
          <form className="auth-form" onSubmit={authenticate}>
            <label htmlFor="launch-link">Launch link or token</label>
            <input
              id="launch-link"
              type="password"
              autoComplete="off"
              value={launchValue}
              onChange={(event) => setLaunchValue(event.target.value)}
              placeholder="http://127.0.0.1:8787/#token=..."
              required
            />
            <button className="primary-button" type="submit" disabled={busy}>
              <ShieldCheck size={17} />
              {busy ? "Connecting" : "Connect locally"}
            </button>
          </form>
          {error && <p className="error-banner" role="alert">{error}</p>}
          <div className="auth-foot"><span className="status-dot" /> Local service {serviceReady ? "ready" : "checking"}</div>
        </div>
      </main>
    );
  }

  return (
    <div className="app-shell">
      {mobileSidebar && <button className="mobile-drawer-backdrop" aria-label="Close sidebar" onClick={() => setMobileSidebar(false)} />}
      <aside className={`sidebar ${mobileSidebar ? "is-open" : ""}`} id="workspace-sidebar" onKeyDown={(event) => { if (event.key === "Escape") setMobileSidebar(false); }}>
        <div className="brand-row">
          <div className="brand-mark" aria-hidden="true">IW</div>
          <div className="brand-name"><strong>Information</strong><span>Welfare System</span></div>
          <button className="icon-button mobile-close" aria-label="Close navigation" onClick={() => setMobileSidebar(false)}><X size={18} /></button>
        </div>
        <button className="new-session-button" onClick={() => void createSession()} disabled={busy || !runtime}>
          <Plus size={17} strokeWidth={2.4} />
          <span>New conversation</span>
        </button>
        <nav className="workspace-nav" aria-label="Workspace">
          {sidebarViews.map(({ id, label, icon: Icon }) => <button className={`workspace-nav-item ${view === id ? "is-active" : ""}`} aria-current={view === id ? "page" : undefined} key={id} disabled={busy || !runtime} onClick={() => navigate(id)}><Icon size={16} /><span>{label}</span></button>)}
        </nav>
        <div className="sidebar-label-row">
          <span className="sidebar-label">Recent</span>
          <button className="icon-button subtle-icon" disabled={busy || !runtime} onClick={() => void refreshWorkspace()} title="Refresh conversations" aria-label="Refresh conversations"><RefreshCw size={14} /></button>
        </div>
        <nav className="session-list" aria-label="Conversations">
          {sessions.length === 0 && <p className="empty-sessions">Your conversations will appear here.</p>}
          {sessions.slice(0, 8).map((session) => <HistoryRow key={session.session_id} item={chatItem(session)} active={view === "chat" && activeSession === session.session_id} disabled={busy && sendingSession === null} open={() => void selectSession(session.session_id)} menu={setHistoryMenu} />)}
        </nav>
        <div className="sidebar-bottom">
          <div className="profile-chip">
            <div className="profile-avatar">L</div>
            <div className="profile-copy"><strong>Local profile</strong><span>Private workspace</span></div>
            <button className="icon-button" disabled={!runtime || busy} aria-label="Local profile settings" title="Local profile settings" onClick={() => setSettingsOpen(true)}><Settings size={17} /></button>
          </div>
        </div>
      </aside>

      <main className="workspace">
        <header className="topbar">
          <button className="icon-button mobile-navigation" aria-label="Open navigation" aria-controls="workspace-sidebar" aria-expanded={mobileSidebar} onClick={() => setMobileSidebar(true)}><PanelLeft size={18} /></button>
          <div className="breadcrumbs"><span>Workspace</span><span className="crumb-divider">/</span><strong>{sidebarViews.find((entry) => entry.id === view)?.label ?? "Assistant"}</strong>{view === "arsenal" && arsenalSubview && <><span className="crumb-divider">/</span><strong>{arsenalSubview === "arsenal" ? capabilityInfo.arsenal.name : capabilityInfo[arsenalSubview].title}</strong></>}</div>
          <div className="topbar-actions">
            <label className="agent-select">Agent
              <select aria-label="Choose agent" value={agentChannel} disabled={busy || !runtime} onChange={(event) => setAgentChannel(event.target.value)}>
                {!runtime && <option value="">Loading</option>}
                {runtime?.channels.map((channel) => <option key={channel} value={channel}>{channel === "copilot" ? "Copilot" : channel.charAt(0).toUpperCase() + channel.slice(1)}</option>)}
              </select>
            </label>
            <div className={`connection-state ${serviceReady ? "is-ready" : "is-offline"}`}><span className="status-dot" />{serviceReady ? "Connected locally" : "Service unavailable"}</div>
            <div className="avatar-small" aria-label="Local profile">L</div>
          </div>
        </header>

        {view === "chat" && <div className="mobile-session-row">
          <select value={activeSession ?? ""} disabled={busy && sendingSession === null} onChange={(event) => void selectSession(event.target.value)} aria-label="Choose conversation">
            <option value="">New conversation</option>
            {sessions.map((session) => <option value={session.session_id} key={session.session_id}>{session.title || "New conversation"}</option>)}
          </select>
          <button className="icon-button" disabled={busy || !runtime} onClick={() => void createSession()} aria-label="New conversation"><Plus size={18} /></button>
        </div>}

        {view !== "chat" && error && <p className="error-banner workspace-error" role="alert">{error}</p>}
        {view === "projects" && <ProjectsView projects={projects} selected={selectedProject} choose={setSelectedProject} open={(id) => void selectSession(id)} menu={setHistoryMenu} create={() => setCreateProject(true)} revision={historyRevision} />}
        {view === "sessions" && <SessionsView sessions={sessions} selected={activeSession} open={(id) => void selectSession(id)} menu={setHistoryMenu} />}
        {view === "automations" && <AutomationsPanel runtime={runtime} busy={busy} run={runAutomation} openSession={(sessionId) => void selectSession(sessionId)} openProject={(projectId) => void openAutomationProject(projectId)} />}
        {view === "arsenal" && (arsenalSubview
          ? <section className="workspace-panel" aria-labelledby="arsenal-subview-title">
            <div className="panel-heading"><div><p className="eyebrow">Arsenal representation</p><h1 id="arsenal-subview-title">{arsenalSubview === "arsenal" ? capabilityInfo.arsenal.name : capabilityInfo[arsenalSubview].title}</h1></div><button className="quiet-button" type="button" onClick={() => setArsenalSubview(null)}>Back to IPP capabilities</button></div>
            <ArsenalRepresentationView view={arsenalSubview} attach={(tool, input) => { setAttachment({ view: tool, input }); navigate("chat"); }} />
          </section>
          : <CapabilityView key="arsenal" view="arsenal" onOpen={(module) => { if (module !== "spear") setArsenalSubview(module); }} attach={(tool, input) => { setAttachment({ view: tool, input }); navigate("chat"); }} />)}
        {view === "spear" && <CapabilityView key="spear" view="spear" attach={(tool, input) => { setAttachment({ view: tool, input }); navigate("chat"); }} />}
        {view === "iws_si" && <SIWorkbench />}

        {view === "chat" && <div className={`conversation-layout${attachment ? " has-tool" : ""}`}>
        <section className="conversation-area" aria-label="Conversation">
          <div className="conversation-heading">
            <div>
              <p className="eyebrow">PRIVATE SESSION</p>
              <h1>{selectedSession?.title || "A clear place to think"}</h1>
            </div>
            <button className="quiet-button" onClick={() => void refreshWorkspace()} disabled={loading || busy}>
              <RefreshCw size={15} /> Refresh
            </button>
          </div>

          <div className="message-viewport" ref={messageViewport} aria-live="polite" onScroll={(event) => {
            const viewport = event.currentTarget;
            followConversation.current = viewport.scrollHeight - viewport.clientHeight - viewport.scrollTop < 40;
          }}>
            {loading ? (
              <div className="loading-state"><span className="loading-bar" /><span>Loading local workspace</span></div>
            ) : visibleMessages.length === 0 ? (
              <div className="empty-conversation">
                <div className="empty-icon"><Sparkles size={20} /></div>
                <p className="eyebrow">{agentChannel || "ASSISTANT"}</p>
                <h2>What are you working through?</h2>
                <p>Conversation history is saved in this local profile.</p>
                <div className="suggestion-row">
                  <button onClick={() => setDraft("Help me organize my next steps.")}>Organize my next steps <ArrowUpRightIcon /></button>
                  <button onClick={() => setDraft("Summarize the problem I am trying to solve.")}>Clarify a problem <ArrowUpRightIcon /></button>
                </div>
              </div>
            ) : (
              <div className="message-thread">
                {visibleMessages.map((message) => (
                  <Fragment key={message.message_id}>
                  <article className={`message-row ${message.role}`} key={message.message_id}>
                    <div className={`message-avatar ${message.role}`}>{message.role === "assistant" ? <Sparkles size={15} /> : "L"}</div>
                    <div className="message-body">
                      <div className="message-meta"><strong>{message.role === "assistant" ? "Assistant" : "You"}</strong><time>{formatTime(message.created_at_unix_ms)}</time></div>
                      {message.outcome && (
                        <span className={`message-status ${message.outcome.status}`} role="status">
                          {TURN_OUTCOME_LABELS[message.outcome.status]}
                        </span>
                      )}
                      {message.outcome?.reason_code && (
                        <code className="message-outcome-code">{message.outcome.reason_code}</code>
                      )}
                      {message.role === "assistant" ? <MarkdownContent text={message.content} /> : <p>{message.content}</p>}
                      {message.outcome?.status === "failed" && ["LLM_UNAVAILABLE", "LLM_REJECTED"].includes(message.outcome.reason_code ?? "") && offlineProfile && modelProfileId !== offlineProfile.id && <button type="button" className="panel-button" disabled={busy} onClick={() => { setModelProfileId(offlineProfile.id); setReasoningEffort(""); setError(null); composerInput.current?.focus(); }}>Use Offline</button>}{/* iws-chat explicit Offline recovery 2026-12-01-22-41 */}
                    </div>
                  </article>
                  {(visibleActivity?.turn_id === message.message_id || pendingMessage?.message_id === message.message_id || traces[message.message_id]) && <TurnDiagnostics
                    activity={visibleActivity?.turn_id === message.message_id ? visibleActivity : undefined}
                    trace={traces[message.message_id]}
                    pending={pendingMessage?.message_id === message.message_id}
                    stopping={stopRequested}
                  />}
                  </Fragment>
                ))}
              </div>
            )}
          </div>

          <div className="composer-wrap">
            {error && <div className="error-banner" role="alert">{error}</div>}
            <form className="composer" onSubmit={sendMessage}>
              <textarea
                ref={composerInput}
                value={draft}
                onChange={(event) => setDraft(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter" && !event.shiftKey) {
                    event.preventDefault();
                    event.currentTarget.form?.requestSubmit();
                  }
                }}
                placeholder="Write a message..."
                rows={2}
                maxLength={64000}
                aria-label="Message"
                disabled={busy || !serviceReady}
              />
              <div className="composer-toolbar">
                <label className="composer-select attachment-picker" title="Attach a tool"><PanelRightOpen size={15} /><select aria-label="Attach tool" disabled={!runtime} value={attachment?.view ?? ""} onChange={(event) => {
                  const tool = event.target.value;
                  setAttachment(tool === "arsenal" || tool === "spear" ? { view: tool } : undefined);
                }}>
                  <option value="">Attach</option><option value="arsenal">Arsenal: OCR</option><option value="spear">Spear: Catalog</option>
                </select></label>
                <div className="composer-actions">
                  <label className="composer-select model-picker" title="Model backend"><select aria-label="Choose backend" value={modelProfileId} disabled={busy || !runtime?.model_profiles?.length} onChange={(event) => {
                    const profileId = event.target.value;
                    setModelProfileId(profileId);
                    setReasoningEffort(runtime ? defaultReasoningEffort(runtime, profileId) : "");
                  }}>
                    {runtime?.model_profiles?.length ? runtime.model_profiles.map((profile) => <option key={profile.id} value={profile.id}>{profile.provider === "deterministic" ? "Offline" : `${profile.provider} - ${profile.model_name ?? profile.model}`}</option>) : <option value="">{runtime ? activeModel : "Backend"}</option>}
                  </select></label>
                  {(selectedModelProfile?.supports_reasoning_effort?.length ?? 0) > 0 && <label className="composer-select" title="Reasoning effort"><select aria-label="Reasoning effort" value={reasoningEffort} disabled={busy} onChange={(event) => setReasoningEffort(event.target.value as ReasoningEffort)}>
                    {selectedModelProfile?.supports_reasoning_effort?.map((effort) => <option value={effort} key={effort}>{effort.charAt(0).toUpperCase() + effort.slice(1)}</option>)}
                  </select></label>}
                  <label className="composer-select" title="Tool permissions"><ShieldCheck size={15} /><select aria-label="Tool permissions" value={permission} disabled={busy} onChange={(event) => setPermission(event.target.value as PermissionMode)}>
                    <option value="manual">Manual</option><option value="allow_all">Allow all</option><option value="assisted">Assisted</option>
                  </select></label>
                  {liveTurn ? <button className="send-button stop-button" type="button" disabled={stopRequested} title={stopRequested ? "Stopping" : "Stop response"} aria-label={stopRequested ? "Stopping" : "Stop response"} onClick={() => setStopRequested(true)}><Square size={14} fill="currentColor" /></button>
                    : <button className="send-button" type="submit" disabled={busy || !draft.trim() || !serviceReady} title="Send message" aria-label="Send message"><ArrowUp size={18} /></button>}
                </div>
              </div>
            </form>
            <div className="incidence-composer-footer">
              <p className="composer-disclaimer">{activeProvider === "deterministic" ? "Offline profile" : "Remote model requests use the configured provider."}</p>
              <button type="button" className="quiet-button" disabled={!activeSession} onClick={() => setIncidenceSession(activeSession)}><Activity size={15} />IPP_Incidence</button>
            </div>
          </div>
        </section>
        {attachment && <CapabilityWorkbench key={`${activeSession ?? "new"}:${attachment.view}`} view={attachment.view} initialInput={attachment.input} onInputChange={(input) => setAttachment({ ...attachment, input })} activity={activity?.sessionId === activeSession ? activity.data : undefined} detach={() => setAttachment()} agentBusy={busy} askAgent={(prompt) => { setDraft(prompt); composerInput.current?.focus(); }} />}
        </div>}
      </main>

      <aside className="details-panel">
        <div className="details-heading"><span>Runtime</span></div>
        <div className="runtime-card">
          <div className="runtime-card-top"><div className="runtime-icon"><Activity size={17} /></div><span className="runtime-badge"><span className="status-dot" /> {serviceReady ? "READY" : "UNAVAILABLE"}</span></div>
          <h2>Local node</h2>
          <div className="runtime-divider" />
          <dl className="runtime-facts"><div><dt>Agent</dt><dd>{agentChannel}</dd></div><div><dt>Provider</dt><dd>{activeProvider}</dd></div><div><dt>Model</dt><dd>{activeModel}</dd></div><div><dt>History</dt><dd>SQLite</dd></div></dl>
        </div>
        <div className="details-section">
          <div className="details-section-title"><span>Execution path</span><span className="mono-label">IPP</span></div>
          <ol className="execution-list"><li><span className="execution-mark checked"><ShieldCheck size={13} /></span><div><strong>Input guard</strong><span>Schema and origin checked</span></div></li><li><span className="execution-mark checked"><ShieldCheck size={13} /></span><div><strong>Policy</strong><span>Local request authorized</span></div></li><li><span className="execution-mark checked"><ShieldCheck size={13} /></span><div><strong>Audit</strong><span>Persisted before dispatch</span></div></li></ol>
        </div>
        <div className="runtime-note"><Command size={14} /><span>{activeSession ? `Session ${activeSession.slice(0, 8)}` : "No session selected"}</span></div>
      </aside>
      <HistoryActions menu={historyMenu} closeMenu={() => setHistoryMenu(null)} create={createProject} projects={projects} done={refreshWorkspace} finishCreate={() => setCreateProject(false)} />
      {settingsOpen && <BackendDialog close={() => setSettingsOpen(false)} runtime={runtime} changed={refreshRuntime} />}
      {/* iws-incidence session fetch 2026-12-01-22-12 */}
      {incidenceSession && incidenceSession === activeSession && view === "chat" && !approval && <IncidenceDialog key={incidenceSession} session={incidenceSession} refresh={messages.length} close={() => setIncidenceSession(null)} />}
      {approval && <WorkspaceDialog key={approval.id} title="Guardrail approval" close={() => void decideApproval(false)} busy={approvalBusy}>
        <div className="panel-form"><p><strong>{Object.values(capabilityInfo).find((tool) => tool.id === approval.tool)?.name ?? approval.tool}</strong> · {approval.authority}</p>
          {approval.input ? <p>{approval.input}</p> : <div className="tool-result"><pre>{JSON.stringify(approval.arguments, null, 2)}</pre></div>}
          {approvalError && <p className="error-banner" role="alert">{approvalError}</p>}
          <div className="form-actions"><button className="panel-button danger-text" onClick={() => setStopRequested(true)} disabled={approvalBusy}><Square size={14} /> Stop turn</button><button className="panel-button" onClick={() => void decideApproval(false)} disabled={approvalBusy} autoFocus>Deny</button><button className="panel-button primary-panel-button" onClick={() => void decideApproval(true)} disabled={approvalBusy}>Approve once</button></div>
        </div>
      </WorkspaceDialog>}
    </div>
  );
}

function IncidenceDialog({ session, refresh, close }: { session: string; refresh: number; close: () => void }) { // iws-incidence session fetch 2026-12-01-22-12
  const [records, setRecords] = useState<Array<{ message_id: string; diagnostics: TurnTrace }>>(); // iws-incidence session fetch 2026-12-01-22-12
  const [error, setError] = useState(false); // iws-incidence session fetch 2026-12-01-22-12
  useEffect(() => { // iws-incidence session fetch 2026-12-01-22-12
    let active = true; // iws-incidence session fetch 2026-12-01-22-12
    void api.turnDiagnostics(session, 100).then((loaded) => { if (active) { setRecords(loaded); setError(false); } }) // iws-incidence session fetch 2026-12-01-22-12
      .catch(() => { if (active) setError(true); }); // iws-incidence session fetch 2026-12-01-22-12
    return () => { active = false; }; // iws-incidence session fetch 2026-12-01-22-12
  }, [session, refresh]); // iws-incidence session fetch 2026-12-01-22-12
  const entries = records?.flatMap(({ message_id, diagnostics }) => diagnostics.incidence ? [{ key: message_id, incidence: diagnostics.incidence }] : []).reverse(); // iws-incidence session fetch 2026-12-01-22-12
  return <WorkspaceDialog title="IPP Incidence" close={close}>{/* iws-incidence session fetch 2026-12-01-22-12 */}
    {error ? <p role="alert" className="error-banner">Could not read the recorded IPP traces.</p> : !entries ? <p role="status">Loading IPP traces…</p> : <IncidenceHistory entries={entries} />}{/* iws-incidence session fetch 2026-12-01-22-12 */}
  </WorkspaceDialog>; // iws-incidence session fetch 2026-12-01-22-12
} // iws-incidence session fetch 2026-12-01-22-12

function IncidenceHistory({ entries }: { entries: Array<{ key: string; incidence: NonNullable<TurnTrace["incidence"]> }> }) {
  if (!entries.length) return <p className="panel-empty">No saved incidence evidence in the recent turn history. Older turns may predate incidence recording; their identifiers cannot be recovered from chat text.</p>; // iws-incidence legacy evidence 2026-12-01-22-12
  return <div className="panel-list incidence-traces">{entries.map(({ key, incidence }, index) => {
    const flow = incidence.events.filter((event) => event.stage === "received");
    return <details key={key} open={index === 0 || undefined}>
      <summary>Incidence {incidence.IPP_incidence}</summary>
      {incidence.graph && <>
        <h3>Installed graph</h3>
        <p><code>{incidence.graph.node}</code> · {incidence.graph.channels.join(", ")}</p>
        {incidence.graph.routes.length ? <ul>{incidence.graph.routes.map((route, offset) => <li key={offset}><code>{route.from}</code> → <code>{route.to}</code> · {route.mode}</li>)}</ul> : <p>No installed routes.</p>}
        {incidence.graph.truncated && <p>Additional graph entries not retained.</p>}
      </>}
      <h3>Observed flow</h3>
      <ul>{flow.map((event, offset) => <li key={offset}>
        {event.from_channel && <><code>{event.from_channel}</code> <span aria-label="to">→</span> </>}
        <code>{event.node}/{event.channel}</code>{event.edge && <> · <code>{event.edge}</code></>}
      </li>)}</ul>
      <h3>Executor events</h3>
      <ol>{incidence.events.map((event, offset) => <li key={offset}><code>{event.channel}</code> · {event.stage.replaceAll("_", " ")}</li>)}</ol>
      {incidence.truncated && <p>Additional events not retained.</p>}
    </details>;
  })}</div>;
}

function TurnDiagnostics({ activity, trace, pending, stopping }: { activity?: ToolActivity; trace?: TurnTrace; pending: boolean; stopping: boolean }) {
  const source = activity ?? trace;
  const round = source?.model_round ?? 0;
  const [expanded, setExpanded] = useState(false);
  const completed = !pending && !activity?.active;
  const events = source?.events ?? [];
  const notes = source?.notes ?? [];
  const hasDetail = notes.length > 0 || events.length > 0;
  const phase = pending && stopping ? "Stopping" : activity?.approval ? "Waiting for approval"
    : events.some((event) => event.status === "running") ? "Running tool"
    : pending ? (round ? "Waiting for model" : "Starting turn") : "Activity recorded";

  // A finished turn collapses to a summary the operator can open again at any time.
  if (completed && hasDetail && !expanded) {
    return <div className="turn-diagnostics" aria-label="Turn diagnostics">
      <button type="button" className="turn-diagnostic-summary turn-diagnostic-toggle" aria-expanded={false} onClick={() => setExpanded(true)}>
        <Activity size={14} />
        <strong>Thinking trace</strong>
        {round > 0 && <span>{round} model round{round === 1 ? "" : "s"}</span>}
        {source?.tool_calls !== undefined && <span>{source.tool_calls} tool call{source.tool_calls === 1 ? "" : "s"}</span>}
        <ChevronRight size={14} aria-hidden="true" />
      </button>
    </div>;
  }

  return <div className="turn-diagnostics" aria-label="Turn diagnostics" aria-live="polite">
    <div className="turn-diagnostic-summary">
      <Activity size={14} /><strong>{phase}</strong>
      {round > 0 && <span>Model round {round}{source?.max_rounds ? `/${source.max_rounds}` : ""}</span>}
      {source?.max_tool_calls !== undefined && <span>Tools {source.tool_calls ?? 0}/{source.max_tool_calls}</span>}
      {completed && hasDetail && <button type="button" className="panel-button turn-diagnostic-toggle" aria-expanded={true} onClick={() => setExpanded(false)}>Hide</button>}
    </div>
    {notes.map((note) => <p className="turn-note" key={`note-${note.round}`}>{note.text}</p>)}
    {events.length ? <ul>{events.map((event) => <li key={event.id}><code>{event.tool}</code> <span>{event.status}</span>{event.input ? <span> · {event.input}</span> : null}</li>)}</ul> : null}
  </div>;
}

function ArrowUpRightIcon() {
  return <ArrowUp size={14} aria-hidden="true" />;
}

function formatTime(timestamp: number): string {
  return new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" }).format(timestamp);
}

export default App;