export interface SessionSummary {
  session_id: string;
  title: string;
  created_at_unix_ms: number;
  updated_at_unix_ms: number;
}

export interface Project {
  project_id: string;
  name: string;
}

export type SessionUpdate = { action: "rename"; name: string } | { action: "move"; project_id: string | null };

export type TurnOutcomeStatus = "completed" | "escalated" | "cancelled" | "budget_exhausted" | "failed";

export interface TurnOutcome {
  version: 1;
  status: TurnOutcomeStatus;
  reason_code?: string;
}

export interface ChatMessage {
  message_id: string;
  session_id: string;
  role: "user" | "assistant";
  content: string;
  created_at_unix_ms: number;
  outcome?: TurnOutcome;
}

export interface TurnError {
  code: string;
  message: string;
}

export interface TurnEnvelope {
  version: 1;
  outcome: TurnOutcome;
  message: ChatMessage;
  error?: TurnError;
}

export interface ApiErrorPayload {
  error: {
    code: string;
    message: string;
  };
}

export type ModelProfileDiagnosticCode =
  | "read_failed"
  | "invalid_configuration"
  | "duplicate_profile_id"
  | "credential_unavailable"
  | "construction_failed"
  | "channel_mismatch"
  | "profile_limit_reached"
  | "directory_unavailable"
  | "directory_scan_incomplete"
  | "discovery_limit_reached";

export interface ModelProfileDiagnostic {
  profile_file: string;
  reason_code: ModelProfileDiagnosticCode;
}

export interface RuntimeInfo {
  channels: string[];
  default_channel: string;
  provider: string;
  model: string;
  model_profiles?: Array<{
    id: string;
    name?: string;
    provider: string;
    model: string;
    model_name?: string;
    api_type?: ApiType;
    supports_reasoning_effort?: ReasoningEffort[];
    default_reasoning_effort?: ReasoningEffort | null;
  }>;
  default_model_profile_id?: string;
  unavailable_model_profiles?: ModelProfileDiagnostic[];
}

export type Capability = { id: string; enabled: boolean; available: boolean };
export type ArsenalEntry = { folder: string; capability: string | null; declares_node: boolean; available: boolean; enabled: boolean };
export type PermissionMode = "manual" | "allow_all" | "assisted";
export type WorkbenchAttachment = { tool: "arsenal_ocr" | "spear_catalog" | "arsenal_recursive_improvement" | "arsenal_medical_image" | "arsenal_multi_agent_construct" | "arsenal_news_monitor" | "arsenal_knowledge_graph" | "arsenal_si_construct"; input?: string };
export type CapabilityOutput = { text?: string; markdown?: string; review_required?: boolean; error?: string };
export type IncidenceTrace = {
  IPP_incidence: number;
  truncated: boolean;
  events: Array<{ node: string; channel: string; stage: string; from_channel: string | null; edge: string | null }>;
  graph?: { node: string; channels: string[]; routes: Array<{ from: string; to: string; edge: string; mode: string }>; truncated: boolean } | null;
};
export type TurnTrace = {
  turn_id?: string;
  incidence?: IncidenceTrace;
  model_round?: number;
  max_rounds?: number;
  tool_calls?: number;
  max_tool_calls?: number;
  notes?: Array<{ round: number; text: string }>;
  events: Array<{
    id: string; tool: string; input: string | null;
    status: "running" | "completed" | "failed" | "denied" | "interrupted";
    result?: CapabilityOutput;
  }>;
};
export type ToolActivity = TurnTrace & {
  active: boolean;
  approval: { id: string; tool: string; authority: string; input: string | null; arguments: unknown } | null;
};
export type AutomationTrigger = "manual" | "daily";
export type AutomationMode = "interactive" | "plan" | "autopilot";
export type AutomationPermissionMode = "manual" | "assisted" | "allow_all";
export type AutomationRunStatus = "running" | "completed" | "failed" | "cancelled";
export type AutomationInput = {
  name: string;
  prompt: string;
  channel_id?: string;
  model_profile_id?: string;
  enabled: boolean;
  trigger: AutomationTrigger;
  schedule_time?: string;
  folder_path?: string;
  mode: AutomationMode;
  permission_mode: AutomationPermissionMode;
};
export type AutomationRun = {
  id: string;
  started_at_unix_ms: number;
  finished_at_unix_ms?: number;
  status: AutomationRunStatus;
  session_id?: string;
  summary?: string;
};
export type Automation = AutomationInput & {
  id: string;
  project_id?: string;
  last_scheduled_date?: string;
  run_history?: AutomationRun[];
};
export type ReasoningEffort = "minimal" | "low" | "medium" | "high" | "max";
export type ApiType = "responses" | "chat-completions";
export type ReasoningEffortFormat = "responses" | "chat-completions";
export type Provider = "deepseek" | "openai" | "anthropic" | "grok" | "custom" | "copilot" | "offline";
export type BackendSpec = {
  provider: Provider;
  model: string;
  endpoint: string | null;
  model_name: string;
  api_type: ApiType;
  input_cost_per_1k: number | null;
  output_cost_per_1k: number | null;
  tool_calling: boolean;
  vision: boolean;
  max_input_tokens: number;
  max_output_tokens: number;
  thinking: boolean;
  supports_reasoning_effort: ReasoningEffort[];
  reasoning_effort_format: ReasoningEffortFormat | null;
  default_reasoning_effort: ReasoningEffort | null;
};
export type ManagedBackend = { id: string; name?: string; provider: Provider; model: string; backend: BackendSpec; key_configured?: boolean };

export class ApiError extends Error {
  readonly status: number;
  readonly code: string;

  constructor(status: number, code: string, message: string) {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.code = code;
  }
}

type ResponseValidator<T> = (value: unknown) => value is T;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isApiErrorPayload(value: unknown): value is ApiErrorPayload {
  return isRecord(value)
    && isRecord(value.error)
    && typeof value.error.code === "string"
    && typeof value.error.message === "string";
}

function isModelProfile(value: unknown): value is NonNullable<RuntimeInfo["model_profiles"]>[number] {
  return isRecord(value)
    && typeof value.id === "string"
    && typeof value.provider === "string"
    && typeof value.model === "string"
    && (value.name === undefined || typeof value.name === "string")
    && (value.api_type === undefined || value.api_type === "responses" || value.api_type === "chat-completions")
    && (value.supports_reasoning_effort === undefined
      || (Array.isArray(value.supports_reasoning_effort)
        && value.supports_reasoning_effort.every((effort) => ["minimal", "low", "medium", "high", "max"].includes(String(effort)))))
    && (value.default_reasoning_effort === undefined
      || value.default_reasoning_effort === null
      || ["minimal", "low", "medium", "high", "max"].includes(String(value.default_reasoning_effort)));
}

const MODEL_PROFILE_DIAGNOSTIC_LIMIT = 64;
const MODEL_PROFILE_DIAGNOSTIC_CODES: readonly string[] = [
  "read_failed",
  "invalid_configuration",
  "duplicate_profile_id",
  "credential_unavailable",
  "construction_failed",
  "channel_mismatch",
  "profile_limit_reached",
  "directory_unavailable",
  "directory_scan_incomplete",
  "discovery_limit_reached",
];

function isModelProfileDiagnostic(value: unknown): value is ModelProfileDiagnostic {
  return isRecord(value)
    && typeof value.profile_file === "string"
    && /^[A-Za-z0-9._-]{1,64}$/.test(value.profile_file)
    && typeof value.reason_code === "string"
    && MODEL_PROFILE_DIAGNOSTIC_CODES.includes(value.reason_code);
}

function isRuntimeInfo(value: unknown): value is RuntimeInfo {
  return isRecord(value)
    && Array.isArray(value.channels)
    && value.channels.every((channel: unknown) => typeof channel === "string")
    && typeof value.default_channel === "string"
    && typeof value.provider === "string"
    && typeof value.model === "string"
    && (value.model_profiles === undefined
      || (Array.isArray(value.model_profiles) && value.model_profiles.every(isModelProfile)))
    && (value.default_model_profile_id === undefined
      || typeof value.default_model_profile_id === "string")
    && (value.unavailable_model_profiles === undefined
      || (Array.isArray(value.unavailable_model_profiles)
        && value.unavailable_model_profiles.length <= MODEL_PROFILE_DIAGNOSTIC_LIMIT
        && value.unavailable_model_profiles.every(isModelProfileDiagnostic)));
}

function isUnixTimestamp(value: unknown): value is number {
  return typeof value === "number" && Number.isFinite(value);
}

function isSessionSummary(value: unknown): value is SessionSummary {
  return isRecord(value)
    && typeof value.session_id === "string"
    && typeof value.title === "string"
    && isUnixTimestamp(value.created_at_unix_ms)
    && isUnixTimestamp(value.updated_at_unix_ms);
}

function isSessionSummaryList(value: unknown): value is SessionSummary[] {
  return Array.isArray(value) && value.every(isSessionSummary);
}

function isChatMessage(value: unknown): value is ChatMessage {
  return isRecord(value)
    && typeof value.message_id === "string"
    && typeof value.session_id === "string"
    && (value.role === "user" || value.role === "assistant")
    && typeof value.content === "string"
    && isUnixTimestamp(value.created_at_unix_ms)
    && (value.outcome === undefined || isTurnOutcome(value.outcome));
}

function isChatMessageList(value: unknown): value is ChatMessage[] {
  return Array.isArray(value) && value.every(isChatMessage);
}

function isTurnOutcome(value: unknown): value is TurnOutcome {
  if (!isRecord(value) || value.version !== 1) return false;
  const statuses: readonly string[] = [
    "completed",
    "escalated",
    "cancelled",
    "budget_exhausted",
    "failed",
  ];
  if (typeof value.status !== "string" || !statuses.includes(value.status)) return false;
  if (value.status === "completed") return value.reason_code === undefined;
  return typeof value.reason_code === "string"
    && /^[A-Z0-9_]{1,64}$/.test(value.reason_code);
}

function isTurnEnvelope(value: unknown): value is TurnEnvelope {
  if (!isRecord(value)
    || value.version !== 1
    || !isTurnOutcome(value.outcome)
    || !isChatMessage(value.message)
    || value.message.role !== "assistant"
    || value.message.outcome !== undefined) {
    return false;
  }
  const requiresError = ["cancelled", "budget_exhausted", "failed"].includes(value.outcome.status);
  if (!requiresError) return value.error === undefined;
  return isRecord(value.error)
    && value.error.code === value.outcome.reason_code
    && typeof value.error.message === "string"
    && value.error.message.trim().length > 0
    && value.error.message === value.message.content;
}

function invalidResponse(status: number): ApiError {
  return new ApiError(status, "API_RESPONSE_INVALID", "The local service returned an invalid response.");
}

async function responseBody(path: string, init: RequestInit = {}) {
  const response = await fetch(path, {
    ...init,
    credentials: "include",
    headers: {
      ...(init.body ? { "Content-Type": "application/json" } : {}),
      ...init.headers,
    },
  });

  let body: unknown;
  let parsed = true;
  try {
    body = await response.json();
  } catch {
    parsed = false;
  }

  if (!response.ok) {
    const payload = parsed && isApiErrorPayload(body) ? body.error : undefined;
    throw new ApiError(
      response.status,
      payload?.code ?? "HTTP_ERROR",
      payload?.message ?? "The local service could not complete the request.",
    );
  }
  return { response, body, parsed };
}

async function request<T>(
  path: string,
  init: RequestInit = {},
  validate?: ResponseValidator<T>,
): Promise<T> {
  const { response, body, parsed } = await responseBody(path, init);
  if (!parsed || body === null) throw invalidResponse(response.status);
  if (validate) {
    if (!validate(body)) throw invalidResponse(response.status);
    return body;
  }
  return body as T;
}

async function requestVoid(path: string, init: RequestInit = {}): Promise<void> {
  await responseBody(path, init);
}

function write<T>(path: string, method: "POST" | "PATCH", body: unknown) {
  return request<T>(path, { method, body: JSON.stringify(body) });
}

const HISTORY_PAGE_SIZE = 100;

export const api = {
  capabilities: () => request<Capability[]>("/api/v1/capabilities"),
  arsenalInventory: () => request<ArsenalEntry[]>("/api/v1/arsenal/inventory"),
  setCapability: (id: string, enabled: boolean) => write<Capability[]>(`/api/v1/capabilities/${encodeURIComponent(id)}`, "PATCH", { enabled }),
  runCapability: (id: string, input: string) => write<CapabilityOutput>(`/api/v1/capabilities/${encodeURIComponent(id)}/run`, "POST", { input }),
  toolActivity: (sessionId: string) => request<ToolActivity>(`/api/v2/sessions/${encodeURIComponent(sessionId)}/activity`),
  turnDiagnostics: (sessionId: string, limit = HISTORY_PAGE_SIZE) => request<Array<{ message_id: string; diagnostics: TurnTrace }>>(`/api/v2/sessions/${encodeURIComponent(sessionId)}/diagnostics?limit=${limit}`),
  cancelTurn: (sessionId: string, turnId: string) => requestVoid(`/api/v2/sessions/${encodeURIComponent(sessionId)}/turns/${encodeURIComponent(turnId)}/cancel`, { method: "POST" }),
  guardrails: () => request<{ max_tool_calls: number; max_rounds: number }>("/api/v1/settings/guardrails"),
  saveGuardrails: (maxToolCalls: number, maxRounds: number) => write<{ max_tool_calls: number; max_rounds: number }>("/api/v1/settings/guardrails", "PATCH", { max_tool_calls: maxToolCalls, max_rounds: maxRounds }),
  decideTool: (sessionId: string, turnId: string, approvalId: string, allow: boolean) => requestVoid( // iws-ui pass active turn identity alongside its one-use approval 2026-12-03-15-58
    `/api/v2/sessions/${encodeURIComponent(sessionId)}/activity`, // iws-ui keep the existing v2 approval endpoint 2026-12-03-15-58
    { method: "POST", body: JSON.stringify({ turn_id: turnId, id: approvalId, allow }) }, // iws-ui include the expected turn and action in the decision 2026-12-03-15-58
  ), // iws-ui finish the turn-bound approval request 2026-12-03-15-58
  automations: () => request<Automation[]>("/api/v1/automations"),
  automationFolders: () => request<string[]>("/api/v1/automation-folders", {}, (value): value is string[] => Array.isArray(value) && value.every((folder) => typeof folder === "string")),
  saveAutomation: (input: AutomationInput, id?: string) => id
    ? write<Automation>(`/api/v1/automations/${encodeURIComponent(id)}`, "PATCH", input)
    : write<Automation>("/api/v1/automations", "POST", input),
  deleteAutomation: (id: string) => requestVoid(`/api/v1/automations/${encodeURIComponent(id)}`, { method: "DELETE" }),
  runAutomation: (id: string, sessionId: string, turnId: string) => write<TurnEnvelope>(
    `/api/v1/automations/${encodeURIComponent(id)}/run`,
    "POST",
    { session_id: sessionId, turn_id: turnId },
  ),
  backends: () => request<ManagedBackend[]>("/api/v1/settings/backends"),
  saveBackend: (backend: BackendSpec, apiKey: string, id?: string, name?: string, clearApiKey = false) => {
    const payload = { name, backend, ...(apiKey ? { api_key: apiKey } : {}), ...(clearApiKey ? { clear_api_key: true } : {}) };
    return id ? write<{ id: string }>(`/api/v1/settings/backends/${encodeURIComponent(id)}`, "PATCH", payload)
      : write<{ id: string }>("/api/v1/settings/backends", "POST", payload);
  },
  deleteBackend: (id: string) => requestVoid(`/api/v1/settings/backends/${encodeURIComponent(id)}`, { method: "DELETE" }),
  runtime: () => request<RuntimeInfo>("/api/v1/runtime", {}, isRuntimeInfo),
  health: () => request<{ status: "ready" | "not_ready" }>("/api/v1/health"),
  bootstrap: (token: string) =>
    request<{ authenticated: boolean }>("/api/v1/auth/bootstrap", {
      method: "POST",
      body: JSON.stringify({ token }),
    }),
  listSessions: () => request<SessionSummary[]>("/api/v1/sessions?limit=200", {}, isSessionSummaryList),
  createSession: () =>
    request<SessionSummary>("/api/v1/sessions", { method: "POST" }, isSessionSummary),
  updateSession: (id: string, update: SessionUpdate) =>
    requestVoid(`/api/v1/sessions/${encodeURIComponent(id)}`, { method: "PATCH", body: JSON.stringify(update) }),
  deleteSession: (id: string) => requestVoid(`/api/v1/sessions/${encodeURIComponent(id)}`, { method: "DELETE" }),
  listProjects: () => request<Project[]>("/api/v1/projects"),
  createProject: (name: string) => request<Project>("/api/v1/projects", { method: "POST", body: JSON.stringify({ name }) }),
  renameProject: (id: string, name: string) => requestVoid(`/api/v1/projects/${encodeURIComponent(id)}`, { method: "PATCH", body: JSON.stringify({ name }) }),
  deleteProject: (id: string) => requestVoid(`/api/v1/projects/${encodeURIComponent(id)}`, { method: "DELETE" }),
  projectSessions: (id: string) => request<SessionSummary[]>(
    `/api/v1/projects/${encodeURIComponent(id)}/sessions?limit=200`,
    {},
    isSessionSummaryList,
  ),
  getMessages: (sessionId: string) =>
    request<ChatMessage[]>(
      `/api/v2/sessions/${encodeURIComponent(sessionId)}/messages?limit=${HISTORY_PAGE_SIZE}`,
      {},
      isChatMessageList,
    ),
  sendMessage: (
    sessionId: string,
    content: string,
    channelId?: string,
    modelProfileId?: string,
    reasoningEffort?: ReasoningEffort,
    permission?: PermissionMode,
    attachment?: WorkbenchAttachment,
    turnId?: string,
  ) =>
    request<TurnEnvelope>(`/api/v2/sessions/${encodeURIComponent(sessionId)}/messages`, {
      method: "POST",
      body: JSON.stringify({
        content,
        channel_id: channelId,
        model_profile_id: modelProfileId,
        ...(reasoningEffort ? { reasoning_effort: reasoningEffort } : {}),
        ...(permission ? { permission } : {}),
        ...(attachment ? { attachment } : {}),
        ...(turnId ? { turn_id: turnId } : {}),
      }),
    }, isTurnEnvelope),
};

export function tokenFromLocationHash(hash: string): string | null {
  const parameters = new URLSearchParams(hash.replace(/^#/, ""));
  return parameters.get("token");
}

export function tokenFromLaunchValue(value: string): string | null {
  const trimmed = value.trim();
  if (!trimmed) return null;
  try {
    const parsed = new URL(trimmed);
    return tokenFromLocationHash(parsed.hash);
  } catch {
    return tokenFromLocationHash(trimmed.startsWith("#") ? trimmed : `#token=${trimmed}`);
  }
}