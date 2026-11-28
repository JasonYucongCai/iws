// @vitest-environment jsdom

import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { api, type RuntimeInfo } from "./api";
import { BackendDialog } from "./WorkspacePanels";

vi.mock("./api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("./api")>();
  return {
    ...actual,
    api: {
      ...actual.api,
      backends: vi.fn(),
      saveBackend: vi.fn(),
      guardrails: vi.fn(),
      saveGuardrails: vi.fn(),
    },
  };
});

const runtime: RuntimeInfo = {
  channels: ["copilot"],
  default_channel: "copilot",
  provider: "deterministic",
  model: "offline",
  model_profiles: [],
  default_model_profile_id: "offline",
  unavailable_model_profiles: [{
    profile_file: "deployment.deepseek.toml",
    reason_code: "credential_unavailable",
  }],
};

beforeEach(() => {
  Object.defineProperty(HTMLDialogElement.prototype, "showModal", {
    configurable: true,
    value: vi.fn(function (this: HTMLDialogElement) { this.open = true; }),
  });
  Object.defineProperty(HTMLDialogElement.prototype, "close", {
    configurable: true,
    value: vi.fn(function (this: HTMLDialogElement) { this.open = false; }),
  });
  vi.mocked(api.backends).mockResolvedValue([]);
  vi.mocked(api.saveBackend).mockResolvedValue({ id: "local-test-backend" });
  vi.mocked(api.guardrails).mockResolvedValue({ max_tool_calls: 16, max_rounds: 50 });
  vi.mocked(api.saveGuardrails).mockResolvedValue({ max_tool_calls: 24, max_rounds: 60 });
});

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe("BackendDialog", () => {
  it("edits the tool-call and round budgets separately from backend settings", async () => {
    render(<BackendDialog close={() => undefined} runtime={runtime} changed={async () => undefined} />);
    fireEvent.click(screen.getByRole("tab", { name: "Guardrails" }));
    const limit = await screen.findByRole("spinbutton", { name: "Maximum tool calls per chat turn" });
    const rounds = screen.getByRole("spinbutton", { name: "Maximum model rounds (think/act steps) per chat turn" });
    expect((limit as HTMLInputElement).value).toBe("16");
    expect((rounds as HTMLInputElement).value).toBe("50");
    fireEvent.change(limit, { target: { value: "24" } });
    fireEvent.change(rounds, { target: { value: "60" } });
    fireEvent.click(screen.getByRole("button", { name: "Save guardrails" }));
    expect((await screen.findByRole("status")).textContent).toBe("Saved");
    expect(api.saveGuardrails).toHaveBeenCalledWith(24, 60);
    expect(screen.queryByRole("button", { name: "Add backend" })).toBeNull();
  });
  it("explains why an optional deployment profile is unavailable", async () => {
    render(<BackendDialog close={() => undefined} runtime={runtime} changed={async () => undefined} />);

    expect(await screen.findByText("deployment.deepseek.toml")).toBeTruthy();
    expect(screen.getByText("Credential is missing or unavailable.")).toBeTruthy();
  });

  it("saves model API metadata without requiring prices", async () => {
    render(<BackendDialog close={() => undefined} runtime={runtime} changed={async () => undefined} />);
    fireEvent.click((await screen.findByText("Add backend")).closest("button")!);
    fireEvent.change(screen.getByLabelText("Model ID"), { target: { value: "deepseek-flash" } });
    fireEvent.change(screen.getByLabelText("Model name"), { target: { value: "DeepSeek Flash" } });
    fireEvent.change(screen.getByLabelText("API key"), { target: { value: "test-key" } });

    expect(screen.getByLabelText("Input USD / 1K tokens")).toHaveProperty("required", false);
    expect(screen.getByLabelText("Output USD / 1K tokens")).toHaveProperty("required", false);
    fireEvent.click(screen.getByText("Save backend").closest("button")!);

    await waitFor(() => expect(api.saveBackend).toHaveBeenCalledWith(
      expect.objectContaining({
        model: "deepseek-flash",
        model_name: "DeepSeek Flash",
        api_type: "chat-completions",
        input_cost_per_1k: null,
        output_cost_per_1k: null,
        tool_calling: true,
      }),
      "test-key",
      undefined,
      "",
    ));
  });
});
