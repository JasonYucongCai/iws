// @vitest-environment jsdom

import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { Automation, AutomationRun, ChatMessage, RuntimeInfo, SessionSummary, TurnEnvelope } from "./api";
import { api } from "./api";
import App from "./App";

vi.mock("./api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("./api")>();
  return {
    ...actual,
    api: {
      ...actual.api,
      bootstrap: vi.fn(),
      createSession: vi.fn(),
      getMessages: vi.fn(),
      health: vi.fn(),
      listProjects: vi.fn(),
      listSessions: vi.fn(),
      runtime: vi.fn(),
      sendMessage: vi.fn(),
      toolActivity: vi.fn(),
      turnDiagnostics: vi.fn(),
      cancelTurn: vi.fn(),
      decideTool: vi.fn(),
      automations: vi.fn(),
      automationFolders: vi.fn(),
      saveAutomation: vi.fn(),
      deleteAutomation: vi.fn(),
      runAutomation: vi.fn(),
      capabilities: vi.fn(),
      setCapability: vi.fn(),
      runCapability: vi.fn(),
      updateSession: vi.fn(),
    },
  };
});

const sessionA: SessionSummary = {
  session_id: "session-a",
  title: "Session A",
  created_at_unix_ms: 1,
  updated_at_unix_ms: 1,
};

const sessionB: SessionSummary = {
  session_id: "session-b",
  title: "Session B",
  created_at_unix_ms: 2,
  updated_at_unix_ms: 2,
};

const messageA: ChatMessage = {
  message_id: "message-a",
  session_id: sessionA.session_id,
  role: "assistant",
  content: "A-only transcript",
  created_at_unix_ms: 1,
};

const messageB: ChatMessage = {
  message_id: "message-b",
  session_id: sessionB.session_id,
  role: "assistant",
  content: "B-only transcript",
  created_at_unix_ms: 2,
};

function completedTurn(message: ChatMessage): TurnEnvelope {
  return {
    version: 1,
    outcome: { version: 1, status: "completed" },
    message,
  };
}

const runtime: RuntimeInfo = {
  channels: ["copilot"],
  default_channel: "copilot",
  provider: "deterministic",
  model: "offline",
  model_profiles: [],
  default_model_profile_id: "",
};

const automationRun: AutomationRun = {
  id: "run-1",
  started_at_unix_ms: 10,
  finished_at_unix_ms: 20,
  status: "completed",
  session_id: sessionA.session_id,
  summary: "Completed",
};

const automationA: Automation = {
  id: "automation-a",
  name: "Weekly notes",
  prompt: "Summarize the selected folder",
  channel_id: "copilot",
  model_profile_id: "",
  enabled: true,
  trigger: "manual",
  folder_path: "src",
  mode: "interactive",
  permission_mode: "assisted",
  run_history: [automationRun],
};

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((resolvePromise, rejectPromise) => {
    resolve = resolvePromise;
    reject = rejectPromise;
  });
  return { promise, resolve, reject };
}

beforeEach(() => {
  Object.defineProperty(HTMLDialogElement.prototype, "showModal", { configurable: true, value: vi.fn(function (this: HTMLDialogElement) { this.open = true; }) });
  Object.defineProperty(HTMLDialogElement.prototype, "close", { configurable: true, value: vi.fn(function (this: HTMLDialogElement) { this.open = false; }) });
  vi.mocked(api.bootstrap).mockResolvedValue({ authenticated: true });
  vi.mocked(api.createSession).mockResolvedValue(sessionA);
  vi.mocked(api.getMessages).mockImplementation(async (sessionId) =>
    sessionId === sessionA.session_id ? [messageA] : [messageB],
  );
  vi.mocked(api.health).mockResolvedValue({ status: "ready" });
  vi.mocked(api.listProjects).mockResolvedValue([]);
  vi.mocked(api.listSessions).mockResolvedValue([sessionA, sessionB]);
  vi.mocked(api.runtime).mockResolvedValue(runtime);
  vi.mocked(api.sendMessage).mockResolvedValue({
    ...completedTurn({
      ...messageA,
      message_id: "sent-message",
    }),
  });
  vi.mocked(api.updateSession).mockResolvedValue(undefined);
  vi.mocked(api.toolActivity).mockResolvedValue({ active: false, approval: null, events: [] });
  vi.mocked(api.turnDiagnostics).mockResolvedValue([]);
  vi.mocked(api.cancelTurn).mockResolvedValue(undefined);
  vi.mocked(api.decideTool).mockResolvedValue(undefined);
  vi.mocked(api.automations).mockResolvedValue([automationA]);
  vi.mocked(api.automationFolders).mockResolvedValue([".", "docs", "src"]);
  vi.mocked(api.saveAutomation).mockImplementation(async (input, id) => ({ ...input, id: id ?? "automation-new", run_history: [] }));
  vi.mocked(api.deleteAutomation).mockResolvedValue(undefined);
  vi.mocked(api.runAutomation).mockResolvedValue(completedTurn(messageA));
  vi.mocked(api.capabilities).mockResolvedValue([
    { id: "arsenal_ocr", enabled: false, available: true },
    { id: "spear_catalog", enabled: false, available: true },
    { id: "arsenal_recursive_improvement", enabled: false, available: true },
    { id: "arsenal_medical_image", enabled: false, available: true },
    { id: "arsenal_multi_agent_construct", enabled: false, available: true },
    { id: "arsenal_news_monitor", enabled: false, available: true },
    { id: "arsenal_knowledge_graph", enabled: false, available: true },
    { id: "arsenal_si_construct", enabled: false, available: true },
    { id: "iws_si", enabled: false, available: true },
  ]);
  vi.mocked(api.setCapability).mockResolvedValue([]);
  vi.mocked(api.runCapability).mockResolvedValue({ markdown: "World Bank catalog" });
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.clearAllMocks();
});

describe("session message requests", () => {
  it("edits automation trigger, folder, permissions, model mode, enable state, and run history", async () => {
    render(<App />);
    await screen.findByText(messageA.content);
    fireEvent.click(screen.getByRole("button", { name: "Automations" }));

    expect(await screen.findByText("Weekly notes")).toBeTruthy();
    expect(screen.getByText("src", { selector: ".automation-folder" })).toBeTruthy();
    expect(screen.getByText("Latest: Completed")).toBeTruthy();
    fireEvent.click(screen.getByText("Run history · 1"));
    expect(await screen.findByText("Completed")).toBeTruthy();

    fireEvent.click(screen.getByRole("switch", { name: "Enable Weekly notes" }));
    await waitFor(() => expect(api.saveAutomation).toHaveBeenCalledWith(
      expect.objectContaining({ enabled: false }),
      "automation-a",
    ));

    fireEvent.click(screen.getByRole("button", { name: "Edit Weekly notes" }));
    fireEvent.change(screen.getByLabelText("Trigger"), { target: { value: "daily" } });
    fireEvent.change(screen.getByLabelText("Run at local time"), { target: { value: "08:30" } });
    fireEvent.change(screen.getByLabelText("Working folder"), { target: { value: "docs" } });
    fireEvent.click(screen.getByRole("radio", { name: /Autopilot/ }));
    fireEvent.click(screen.getByRole("radio", { name: /Approve all/ }));
    fireEvent.click(screen.getByRole("button", { name: "Save automation" }));

    await waitFor(() => expect(api.saveAutomation).toHaveBeenCalledWith(expect.objectContaining({
      enabled: false,
      trigger: "daily",
      schedule_time: "08:30",
      folder_path: "docs",
      mode: "autopilot",
      permission_mode: "allow_all",
    }), "automation-a"));
  });

  it("retries loading automations after the first request fails", async () => {
    vi.mocked(api.automations).mockRejectedValueOnce(new Error("unavailable"));
    render(<App />);
    await screen.findByText(messageA.content);
    fireEvent.click(screen.getByRole("button", { name: "Automations" }));
    expect(await screen.findByRole("alert")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Refresh automations" }));
    expect(await screen.findByText("Weekly notes")).toBeTruthy();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("runs an automation in a guarded conversation session", async () => {
    render(<App />);
    await screen.findByText(messageA.content);
    fireEvent.click(screen.getByRole("button", { name: "Automations" }));
    fireEvent.click(await screen.findByRole("button", { name: "Run Weekly notes" }));

    await waitFor(() => expect(api.runAutomation).toHaveBeenCalledWith(
      "automation-a",
      sessionA.session_id,
      expect.any(String),
    ));
    expect(await screen.findByRole("region", { name: "Conversation" })).toBeTruthy();
    expect(await screen.findByText(messageA.content)).toBeTruthy();
  });

  it("opens each newly connected ready arsenal capability", async () => {
    vi.mocked(api.runCapability).mockResolvedValue({ text: "<!doctype html><html><body>News Monitor representation</body></html>" });
    render(<App />);
    await screen.findByText(messageA.content);
    fireEvent.click(screen.getByRole("button", { name: "Arsenal" }));
    const workspaceNav = screen.getByRole("navigation", { name: "Workspace" });
    expect(await screen.findByText("IWS_Aresenal/OCR_module_arsenal")).toBeTruthy();

    for (const [navigation, openButton, title, frameTitle] of [
      ["OCR", "Open OCR", "OCR", ""],
      ["Recursive Improvement", "Open Candidate review", "Recursive Improvement", "Recursive Improvement representation"],
      ["Medical Image", "Open Analysis graph", "Medical Image", "Medical Image representation"],
      ["Multi-Agent Construct", "Open IPP and workflow validation", "Multi-Agent Construct", "Multi-Agent Construct representation"],
      ["News Monitor", "Open Local news monitor", "News Monitor", "News Monitor representation"],
      ["Knowledge Graph", "Open SI corpus graph", "Knowledge Graph", "Knowledge Graph representation"],
    ]) {
      expect(within(workspaceNav).queryByRole("button", { name: navigation })).toBeNull();
      const open = await screen.findByRole("button", { name: openButton });
      expect((open as HTMLButtonElement).disabled).toBe(false);
      fireEvent.click(open);
      expect(await screen.findByRole("heading", { name: title, level: 1 })).toBeTruthy();
      if (frameTitle) expect(await screen.findByTitle(frameTitle)).toBeTruthy();
      if (navigation === "News Monitor") {
        await waitFor(() => expect(api.runCapability).toHaveBeenCalledWith("arsenal_news_monitor", "dashboard"));
      }
      fireEvent.click(screen.getByRole("button", { name: "Back to IPP capabilities" }));
    }

  });

  it("runs bounded News Monitor, Knowledge Graph, and SI verification actions", async () => {
    vi.mocked(api.runCapability).mockImplementation(async (id, input) => ({ text: id === "iws_si" && input.includes('"catalog"')
      ? JSON.stringify({ protocol: "SL_V3.0.9", databases: [], utilities: [] }) : "bounded report" }));
    render(<App />);
    await screen.findByText(messageA.content);

    fireEvent.click(screen.getByRole("button", { name: "Arsenal" }));
    fireEvent.click(await screen.findByRole("button", { name: "Open Local news monitor" }));
    fireEvent.change(screen.getByLabelText("Operation"), { target: { value: "fetch" } });
    fireEvent.click(screen.getByRole("button", { name: "Fetch once" }));
    await waitFor(() => expect(api.runCapability).toHaveBeenCalledWith("arsenal_news_monitor", "fetch"));
    expect(await screen.findByText("bounded report")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Arsenal" }));
    fireEvent.click(await screen.findByRole("button", { name: "Open SI corpus graph" }));
    fireEvent.change(screen.getByLabelText("Search terms"), { target: { value: "growth" } });
    fireEvent.click(screen.getByRole("button", { name: "Search corpus" }));
    await waitFor(() => expect(api.runCapability).toHaveBeenCalledWith("arsenal_knowledge_graph", "search:growth"));

    fireEvent.click(screen.getByRole("button", { name: "IWS_SI" }));
    fireEvent.click(await screen.findByRole("tab", { name: "Utilities" }));
    fireEvent.click(screen.getByRole("button", { name: "Verify corpora" }));
    await waitFor(() => expect(api.runCapability).toHaveBeenCalledWith("arsenal_si_construct", "verify"));
  });

  it("browses and operates on constructed IWS_SI corpora through read-only utilities", async () => {
    const catalog = {
      protocol: "SL_V3.0.9",
      databases: [
        { database_key: "SI_CFA/L1_V1", title: "Level I", collection: "SI_CFA", document_count: 84, constructed: false },
        { database_key: "SI_construct/_calabiyau3fold", title: "CalabiYau3fold", collection: "SI_construct", constructed: true },
      ],
      utilities: [
        { id: "core_basic", name: "Core Basic Reader", operations: ["read", "search"], read_only: true },
        { id: "core_utility", name: "Core Utility", operations: ["inspect", "verify"], read_only: true },
      ],
    };
    vi.mocked(api.runCapability).mockImplementation(async (id, input) => {
      if (id !== "iws_si") return { markdown: "World Bank catalog" };
      const request = JSON.parse(input) as { action: string; selector?: string };
      if (request.action === "reader") {
        const index = { id: "index", title: "Book index" };
        const chapter = { id: "document-hash", title: "A chapter" };
        return { text: JSON.stringify(request.selector && request.selector !== index.id
          ? { ...chapter, markdown: "Chapter contents", index: index.id, previous: index, next: null, links: [] }
          : { ...index, markdown: "[Open the chapter](chapter.md)", index: index.id, previous: null, next: chapter,
            links: [{ href: "chapter.md", label: "Open the chapter", direction: "outgoing", target: chapter }] }) };
      }
      if (request.action === "search") return { text: JSON.stringify({ ok: true, result: [{ si_id: "document-hash", title: "A search hit", excerpt: "Result excerpt" }] }) };
      return request.action === "catalog"
        ? { text: JSON.stringify(catalog) }
        : { text: JSON.stringify({ ok: true, action: request.action }) };
    });
    vi.mocked(api.setCapability).mockResolvedValue([{ id: "iws_si", enabled: true, available: true }]);

    render(<App />);
    await screen.findByText(messageA.content);
    fireEvent.click(screen.getByRole("button", { name: "IWS_SI" }));
    fireEvent.click(await screen.findByRole("tab", { name: "SI Construct" }));
    fireEvent.click(screen.getByRole("button", { name: /SI_construct\/_calabiyau3fold/ }));
    expect(await screen.findAllByText("CalabiYau3fold")).toHaveLength(2);

    fireEvent.change(screen.getByLabelText("Search terms"), { target: { value: "Calabi-Yau" } });
    fireEvent.click(screen.getByRole("button", { name: "Search corpus" }));
    await waitFor(() => expect(api.runCapability).toHaveBeenCalledWith("iws_si", JSON.stringify({
      action: "search",
      database_key: "SI_construct/_calabiyau3fold",
      query: '"Calabi-Yau"',
    })));

    fireEvent.click(screen.getByRole("tab", { name: "Read" }));
    fireEvent.click(screen.getByRole("button", { name: "Open index" }));
    const document = await screen.findByRole("article", { name: "Corpus document" });
    const inlineLink = document.querySelector(".markdown-content button");
    expect(inlineLink).toBeTruthy();
    fireEvent.click(inlineLink!);
    expect(await screen.findByText("Chapter contents")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Previous" }));
    expect(await screen.findByRole("heading", { name: "Book index" })).toBeTruthy();
    fireEvent.click(screen.getByRole("tab", { name: "Search" }));
    fireEvent.click(screen.getByRole("button", { name: "A search hit" }));
    expect(await screen.findByText("Chapter contents")).toBeTruthy();
    fireEvent.change(screen.getByLabelText("SI document ID"), { target: { value: "document-hash" } });
    fireEvent.click(screen.getByRole("button", { name: "Open document" }));
    await waitFor(() => expect(api.runCapability).toHaveBeenCalledWith("iws_si", JSON.stringify({
      action: "reader",
      database_key: "SI_construct/_calabiyau3fold",
      selector: "document-hash",
    })));

    fireEvent.click(screen.getByRole("tab", { name: "Verify" }));
    fireEvent.click(screen.getByRole("button", { name: "Verify corpus" }));
    await waitFor(() => expect(api.runCapability).toHaveBeenCalledWith("iws_si", JSON.stringify({
      action: "verify",
      database_key: "SI_construct/_calabiyau3fold",
    })));

    fireEvent.click(screen.getByRole("switch", { name: "Enable IWS_SI for agents" }));
    await waitFor(() => expect(api.setCapability).toHaveBeenCalledWith("iws_si", true));
  });

  it("shows the submitted message and diagnostics immediately, then stops the matching turn", async () => {
    const send = deferred<TurnEnvelope>();
    vi.mocked(api.sendMessage).mockReturnValue(send.promise);
    vi.mocked(api.toolActivity).mockImplementation(async () => ({
      active: true, approval: null, turn_id: vi.mocked(api.sendMessage).mock.calls[0]?.[7],
      model_round: 2, tool_calls: 1, max_tool_calls: 24,
      events: [{ id: "read-1", tool: "read_file", input: null, status: "completed" }],
    }));
    render(<App />);
    await screen.findByText(messageA.content);
    fireEvent.change(screen.getByLabelText("Message"), { target: { value: "Read first" } });
    fireEvent.click(screen.getByRole("button", { name: "Send message" }));
    expect(screen.getByText("Read first")).toBeTruthy();
    expect(await screen.findByText("Model round 2")).toBeTruthy();
    expect(screen.getByText("Tools 1/24")).toBeTruthy();
    const messageId = vi.mocked(api.sendMessage).mock.calls[0][7]!;
    fireEvent.click(screen.getByRole("button", { name: "Stop response" }));
    await waitFor(() => expect(api.cancelTurn).toHaveBeenCalledWith(sessionA.session_id, messageId));
    expect(screen.getByRole("button", { name: "Stopping" })).toHaveProperty("disabled", true);
    vi.mocked(api.getMessages).mockResolvedValue([{ ...messageA, message_id: messageId, role: "user", content: "Read first" }, messageA]);
    await act(async () => { send.resolve(completedTurn(messageA)); await send.promise; });
    expect(screen.getAllByText("Read first")).toHaveLength(1);
    expect(await screen.findByRole("button", { name: "Send message" })).toBeTruthy();
  });

  it("keeps a finished turn's thinking trace expandable afterwards", async () => {
    vi.mocked(api.getMessages).mockResolvedValue([messageA]);
    vi.mocked(api.turnDiagnostics).mockResolvedValue([{
      message_id: messageA.message_id,
      diagnostics: {
        model_round: 4,
        max_rounds: 50,
        tool_calls: 3,
        max_tool_calls: 50,
        notes: [{ round: 2, text: "Inspecting the workspace layout." }],
        events: [{ id: "read-1", tool: "read_file", input: "Cargo.toml", status: "completed" }],
      },
    }]);
    render(<App />);

    // Collapsed by default, but available after the turn has finished.
    const toggle = await screen.findByRole("button", { name: /Thinking trace/ });
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByText("Inspecting the workspace layout.")).toBeNull();

    fireEvent.click(toggle);
    expect(await screen.findByText("Inspecting the workspace layout.")).toBeTruthy();
    expect(screen.getByText("read_file")).toBeTruthy();
    expect(screen.getByText("Model round 4/50")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Hide" }));
    expect(screen.queryByText("Inspecting the workspace layout.")).toBeNull();
  });

  it("renders assistant Markdown without rendering raw HTML or loading images", async () => {
    vi.mocked(api.getMessages).mockResolvedValue([{
      ...messageA,
      content: "**File inspection**\n\n- `read_file`\n\n| Tool | Access |\n| --- | --- |\n| OCR | Read |\n\n<img src=\"https://example.com/raw.png\">\n\n![Preview](https://example.com/preview.png)",
    }]);
    render(<App />);
    expect((await screen.findByText("File inspection")).tagName).toBe("STRONG");
    expect(screen.getByText("read_file").tagName).toBe("CODE");
    expect(screen.getByRole("table")).toBeTruthy();
    expect(screen.getByText("Preview")).toBeTruthy();
    expect(document.querySelector(".markdown-content img")).toBeNull();
  });

  it("opens Spear directly and scopes an attached tool to its conversation", async () => {
    render(<App />);
    expect(await screen.findByText(messageA.content)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Spear" }));
    fireEvent.click(await waitFor(() => {
      const button = screen.getByRole("button", { name: "Open Data source catalog" });
      expect((button as HTMLButtonElement).disabled).toBe(false);
      return button;
    }));
    fireEvent.change(screen.getByLabelText("Source catalog"), { target: { value: "global" } });
    fireEvent.click(screen.getByRole("button", { name: "View catalog" }));
    expect(await screen.findByText("World Bank catalog")).toBeTruthy();
    expect(api.runCapability).toHaveBeenCalledWith("spear_catalog", "global");
    fireEvent.click(screen.getByRole("button", { name: "Open with agent" }));
    expect(screen.getByRole("region", { name: "Spear workbench" })).toBeTruthy();
    expect((screen.getByRole("combobox", { name: "Source catalog" }) as HTMLSelectElement).value).toBe("global");
    expect(screen.getByRole("region", { name: "Conversation" })).toBeTruthy();
    fireEvent.change(screen.getByLabelText("Choose conversation"), { target: { value: sessionB.session_id } });
    expect(await screen.findByText(messageB.content)).toBeTruthy();
    expect(screen.queryByRole("region", { name: "Spear workbench" })).toBeNull();
  });

  it("fetches only a named public Spear sample and renders its capture report", async () => {
    vi.mocked(api.runCapability).mockResolvedValue({ text: "BLS CPI capture report" });
    render(<App />);
    await screen.findByText(messageA.content);
    fireEvent.click(screen.getByRole("button", { name: "Spear" }));
    fireEvent.click(await screen.findByRole("button", { name: "Open Data source catalog" }));
    fireEvent.change(screen.getByLabelText("Source catalog"), {
      target: { value: "fetch:bls_cpi_2024" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Fetch public sample" }));
    await waitFor(() =>
      expect(api.runCapability).toHaveBeenCalledWith("spear_catalog", "fetch:bls_cpi_2024"),
    );
    expect(await screen.findByText("BLS CPI capture report")).toBeTruthy();
  });

  it("approves the pending manual tool call and shows the OCR result for that session", async () => {
    const send = deferred<TurnEnvelope>();
    vi.mocked(api.sendMessage).mockReturnValue(send.promise);
    vi.mocked(api.toolActivity).mockImplementation(async () => vi.mocked(api.sendMessage).mock.calls.length === 0
      ? { active: false, approval: null, events: [] }
      : { active: true, turn_id: vi.mocked(api.sendMessage).mock.calls[0][7], approval: { id: "permit", tool: "arsenal_ocr", authority: "workspace_read", input: "scan.png", arguments: { filename: "scan.png" } }, events: [] });
    vi.mocked(api.decideTool).mockImplementation(async () => {
      vi.mocked(api.toolActivity).mockResolvedValue({ active: false, approval: null, events: [{ id: "call", tool: "arsenal_ocr", input: "scan.png", status: "completed", result: { text: "Recognized result", review_required: true } }] });
      send.resolve(completedTurn(messageA));
    });
    render(<App />);
    expect(await screen.findByText(messageA.content)).toBeTruthy();
    fireEvent.change(screen.getByLabelText("Attach tool"), { target: { value: "arsenal" } });
    fireEvent.change(screen.getByLabelText("OCR inbox filename"), { target: { value: "scan.png" } });
    fireEvent.change(screen.getByLabelText("Tool permissions"), { target: { value: "manual" } });
    fireEvent.change(screen.getByLabelText("Message"), { target: { value: "Read scan.png" } });
    fireEvent.click(screen.getByRole("button", { name: "Send message" }));
    expect(await screen.findByRole("dialog", { name: "Guardrail approval" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Approve once" }));
    expect(api.sendMessage).toHaveBeenCalledWith(sessionA.session_id, "Read scan.png", "copilot", undefined, undefined, "manual", { tool: "arsenal_ocr", input: "scan.png" }, expect.any(String));
    expect(api.decideTool).toHaveBeenCalledWith(sessionA.session_id, "permit", true);
    expect(await screen.findByText("Recognized result")).toBeTruthy();
    expect(screen.getByText("Review required")).toBeTruthy();
  });

  it("uses the model default and sends the selected reasoning effort", async () => {
    const reasoningRuntime: RuntimeInfo = {
      ...runtime,
      model_profiles: [{
        id: "local-deepseek-flash",
        provider: "deepseek",
        model: "deepseek-flash",
        supports_reasoning_effort: ["high", "max"],
        default_reasoning_effort: "high",
      }],
      default_model_profile_id: "local-deepseek-flash",
    };
    vi.mocked(api.runtime).mockResolvedValue(reasoningRuntime);

    render(<App />);

    const effort = await screen.findByLabelText("Reasoning effort") as HTMLSelectElement;
    expect(effort.value).toBe("high");
    fireEvent.change(effort, { target: { value: "max" } });
    fireEvent.change(screen.getByLabelText("Message"), { target: { value: "Think this through" } });
    fireEvent.click(screen.getByRole("button", { name: "Send message" }));

    await waitFor(() => expect(api.sendMessage).toHaveBeenCalledWith(
      sessionA.session_id,
      "Think this through",
      "copilot",
      "local-deepseek-flash",
      "max",
      "assisted",
      undefined,
      expect.any(String),
    ));
  });

  it("does not let an earlier session load replace the latest selection", async () => {
    const firstLoad = deferred<ChatMessage[]>();
    vi.mocked(api.getMessages).mockImplementation((sessionId) =>
      sessionId === sessionA.session_id ? firstLoad.promise : Promise.resolve([messageB]),
    );

    render(<App />);
    await waitFor(() => expect(api.getMessages).toHaveBeenCalledWith(sessionA.session_id));

    fireEvent.change(screen.getByLabelText("Choose conversation"), {
      target: { value: sessionB.session_id },
    });

    expect(await screen.findByText(messageB.content)).toBeTruthy();
    await act(async () => {
      firstLoad.resolve([messageA]);
      await firstLoad.promise;
    });

    expect(screen.queryByText(messageA.content)).toBeNull();
    expect(screen.getByText(messageB.content)).toBeTruthy();
  });

  it("does not let a send completion replace a session selected while sending", async () => {
    const send = deferred<TurnEnvelope>();
    vi.mocked(api.sendMessage).mockReturnValue(send.promise);

    render(<App />);
    expect(await screen.findByText(messageA.content)).toBeTruthy();

    fireEvent.change(screen.getByLabelText("Message"), {
      target: { value: "continue session A" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Send message" }));
    await waitFor(() => expect(api.sendMessage).toHaveBeenCalledTimes(1));

    fireEvent.change(screen.getByLabelText("Choose conversation"), {
      target: { value: sessionB.session_id },
    });
    expect(await screen.findByText(messageB.content)).toBeTruthy();

    await act(async () => {
      send.resolve(completedTurn({ ...messageA, message_id: "sent-message" }));
      await send.promise;
    });

    expect(screen.queryByText(messageA.content)).toBeNull();
    expect(screen.getByText(messageB.content)).toBeTruthy();
  });

  it("shows a safe budget error from the turn envelope", async () => {
    const reason = "The agent turn reached its configured execution budget; earlier authorized tool actions may already have taken effect.";
    const outcome = {
      version: 1 as const,
      status: "budget_exhausted" as const,
      reason_code: "AGENT_TOKEN_BUDGET",
    };
    const budgetMessage: ChatMessage = {
      ...messageA,
      message_id: "budget-message",
      content: reason,
      outcome,
    };
    vi.mocked(api.sendMessage).mockResolvedValue({
      version: 1,
      outcome,
      message: { ...budgetMessage, outcome: undefined },
      error: { code: "AGENT_TOKEN_BUDGET", message: reason },
    });

    render(<App />);
    expect(await screen.findByText(messageA.content)).toBeTruthy();
    fireEvent.change(screen.getByLabelText("Message"), {
      target: { value: "continue" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Send message" }));

    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain(reason);
    expect(alert.textContent).toContain("Budget exhausted (AGENT_TOKEN_BUDGET)");
  });

  it("renders persisted terminal status and safe reason code from history", async () => {
    const budgetMessage: ChatMessage = {
      ...messageA,
      message_id: "budget-message",
      content: "The agent turn reached its configured execution budget.",
      outcome: {
        version: 1,
        status: "budget_exhausted",
        reason_code: "AGENT_TOKEN_BUDGET",
      },
    };
    vi.mocked(api.getMessages).mockResolvedValue([budgetMessage]);

    render(<App />);

    expect(await screen.findByText("Budget exhausted")).toBeTruthy();
    expect(screen.getByText("AGENT_TOKEN_BUDGET")).toBeTruthy();
  });

  it("preserves the current conversation when a refresh cannot load its replacement", async () => {
    render(<App />);
    expect(await screen.findByText(messageA.content)).toBeTruthy();

    vi.mocked(api.listSessions).mockResolvedValueOnce([sessionB]);
    vi.mocked(api.getMessages).mockRejectedValueOnce(new Error("replacement unavailable"));

    fireEvent.click(screen.getByRole("button", { name: "Refresh" }));

    expect(await screen.findByText("replacement unavailable")).toBeTruthy();
    expect(screen.getByText(messageA.content)).toBeTruthy();
  });

  it("ignores a pending session load after unmount", async () => {
    const secondLoad = deferred<ChatMessage[]>();
    vi.mocked(api.getMessages).mockImplementation((sessionId) =>
      sessionId === sessionA.session_id ? Promise.resolve([messageA]) : secondLoad.promise,
    );
    const consoleError = vi.spyOn(console, "error").mockImplementation(() => undefined);

    const app = render(<App />);
    expect(await screen.findByText(messageA.content)).toBeTruthy();

    fireEvent.change(screen.getByLabelText("Choose conversation"), {
      target: { value: sessionB.session_id },
    });
    await waitFor(() => expect(api.getMessages).toHaveBeenCalledWith(sessionB.session_id));
    app.unmount();

    await act(async () => {
      secondLoad.resolve([messageB]);
      await secondLoad.promise;
    });

    expect(consoleError).not.toHaveBeenCalled();
  });
});
