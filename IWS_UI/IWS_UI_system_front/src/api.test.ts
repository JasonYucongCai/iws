import { afterEach, describe, expect, it, vi } from "vitest";

import { ApiError, api, tokenFromLaunchValue, tokenFromLocationHash } from "./api";

function jsonResponse(status: number, body: unknown): Response {
  return {
    ok: status >= 200 && status < 300,
    status,
    json: async () => body,
  } as Response;
}

function textResponse(status: number, text: string): Response {
  return {
    ok: status >= 200 && status < 300,
    status,
    json: async () => JSON.parse(text),
  } as Response;
}

afterEach(() => {
  vi.restoreAllMocks();
});

describe("bootstrap token parsing", () => {
  it("reads a token from the URL fragment without sending it as a query", () => {
    expect(tokenFromLocationHash("#token=short-lived" )).toBe("short-lived");
    expect(tokenFromLaunchValue("http://127.0.0.1:8787/#token=short-lived")).toBe("short-lived");
  });

  it("rejects blank or unrelated values", () => {
    expect(tokenFromLaunchValue("  ")).toBeNull();
    expect(tokenFromLocationHash("#section=other")).toBeNull();
  });

  it("sends the chosen channel, model profile, reasoning effort, and workbench with a message", async () => {
    const fetchMock = vi.spyOn(globalThis, "fetch").mockResolvedValue(jsonResponse(200, {
      version: 1,
      outcome: { version: 1, status: "completed" },
      message: {
        message_id: "assistant-message",
        session_id: "session/1",
        role: "assistant",
        content: "ok",
        created_at_unix_ms: 1,
      },
    }));

    const attachment = { tool: "arsenal_ocr", input: "scan.png" } as const;
    const response = await api.sendMessage("session/1", "hello", "copilot", "local-deepseek", "high", undefined, attachment);
    expect(response.outcome.status).toBe("completed");

    expect(fetchMock).toHaveBeenCalledWith(
      "/api/v2/sessions/session%2F1/messages",
      expect.objectContaining({
        method: "POST",
        body: JSON.stringify({
          content: "hello",
          channel_id: "copilot",
          model_profile_id: "local-deepseek",
          reasoning_effort: "high",
          attachment,
        }),
      }),
    );
    expect(fetchMock).toHaveBeenCalledTimes(1);
  });

  it("accepts valid runtime, session, and message response shapes", async () => {
    const runtime = {
      channels: ["copilot"],
      default_channel: "copilot",
      provider: "deterministic",
      model: "offline",
      model_profiles: [{ id: "offline", provider: "deterministic", model: "offline" }],
      default_model_profile_id: "offline",
      unavailable_model_profiles: [{
        profile_file: "deployment.deepseek.toml",
        reason_code: "credential_unavailable",
      }],
    };
    const session = {
      session_id: "session-1",
      title: "Session",
      created_at_unix_ms: 1,
      updated_at_unix_ms: 2,
    };
    const message = {
      message_id: "message-1",
      session_id: "session-1",
      role: "assistant",
      content: "ready",
      created_at_unix_ms: 2,
      outcome: {
        version: 1,
        status: "budget_exhausted",
        reason_code: "AGENT_TOKEN_BUDGET",
      },
    };
    vi.spyOn(globalThis, "fetch")
      .mockResolvedValueOnce(jsonResponse(200, runtime))
      .mockResolvedValueOnce(jsonResponse(200, [session]))
      .mockResolvedValueOnce(jsonResponse(200, [message]));

    await expect(api.runtime()).resolves.toEqual(runtime);
    await expect(api.listSessions()).resolves.toEqual([session]);
    await expect(api.getMessages("session-1")).resolves.toEqual([message]);
  });

  it("rejects malformed or oversized unavailable-profile diagnostics", async () => {
    const runtime = {
      channels: ["copilot"],
      default_channel: "copilot",
      provider: "deterministic",
      model: "offline",
    };
    const invalidProfiles = [
      [{ profile_file: "deployment.bad.toml", reason_code: "credential=secret" }],
      [{ profile_file: "D:\\private\\deployment.bad.toml", reason_code: "read_failed" }],
      Array.from({ length: 65 }, () => ({
        profile_file: "deployment.bad.toml",
        reason_code: "read_failed",
      })),
    ];
    vi.spyOn(globalThis, "fetch").mockImplementation(async () => {
      const body = invalidProfiles.shift();
      return jsonResponse(200, {
        ...runtime,
        unavailable_model_profiles: body,
      });
    });

    for (let index = 0; index < 3; index += 1) {
      await expect(api.runtime()).rejects.toMatchObject({
        status: 200,
        code: "API_RESPONSE_INVALID",
      });
    }
  });

  it.each([
    ["HTML", "<!doctype html><html></html>"],
    ["malformed JSON", "{\"channels\":"],
  ])("rejects %s success bodies with an explicit client error", async (_label, text) => {
    vi.spyOn(globalThis, "fetch").mockResolvedValue(textResponse(200, text));

    await expect(api.runtime()).rejects.toMatchObject({
      name: "ApiError",
      status: 200,
      code: "API_RESPONSE_INVALID",
    });
  });

  it("rejects null and wrong-shaped success bodies", async () => {
    vi.spyOn(globalThis, "fetch")
      .mockResolvedValueOnce(jsonResponse(200, null))
      .mockResolvedValueOnce(jsonResponse(200, [{}]))
      .mockResolvedValueOnce(jsonResponse(200, {
        message_id: "message-1",
        session_id: "session-1",
        role: "system",
        content: "invalid role",
        created_at_unix_ms: 1,
      }))
      .mockResolvedValueOnce(jsonResponse(200, {
        channels: "copilot",
        default_channel: "copilot",
        provider: "deterministic",
        model: "offline",
      }));

    await expect(api.runtime()).rejects.toMatchObject({
      status: 200,
      code: "API_RESPONSE_INVALID",
    });
    await expect(api.listSessions()).rejects.toMatchObject({
      status: 200,
      code: "API_RESPONSE_INVALID",
    });
    await expect(api.sendMessage("session-1", "hello")).rejects.toMatchObject({
      status: 200,
      code: "API_RESPONSE_INVALID",
    });
    await expect(api.runtime()).rejects.toMatchObject({
      status: 200,
      code: "API_RESPONSE_INVALID",
    });
  });

  it("rejects unknown turn versions and inconsistent error outcomes", async () => {
    vi.spyOn(globalThis, "fetch")
      .mockResolvedValueOnce(jsonResponse(200, {
        version: 2,
        outcome: { version: 1, status: "completed" },
        message: {
          message_id: "message-1",
          session_id: "session-1",
          role: "assistant",
          content: "ready",
          created_at_unix_ms: 2,
        },
      }))
      .mockResolvedValueOnce(jsonResponse(200, {
        version: 1,
        outcome: {
          version: 1,
          status: "budget_exhausted",
          reason_code: "AGENT_TOKEN_BUDGET",
        },
        message: {
          message_id: "message-1",
          session_id: "session-1",
          role: "assistant",
          content: "budget exhausted",
          created_at_unix_ms: 2,
        },
        error: {
          code: "AGENT_STEP_BUDGET",
          message: "budget exhausted",
        },
      }));

    await expect(api.sendMessage("session-1", "hello")).rejects.toMatchObject({
      status: 200,
      code: "API_RESPONSE_INVALID",
    });
    await expect(api.sendMessage("session-1", "hello")).rejects.toMatchObject({
      status: 200,
      code: "API_RESPONSE_INVALID",
    });
  });

  it("posts tool decisions with their active turn and one-use approval ID", async () => { // iws-ui verify turn-bound approval wire payload 2026-12-03-16-02
    const fetchMock = vi.spyOn(globalThis, "fetch").mockResolvedValue(textResponse(204, "")); // iws-ui capture the local decision request 2026-12-03-16-02
    await api.decideTool("session/1", "turn-1", "approval-1", true); // iws-ui submit one approved action for its owning turn 2026-12-03-16-02
    expect(fetchMock).toHaveBeenCalledWith( // iws-ui verify the exact approval endpoint and body 2026-12-03-16-02
      "/api/v2/sessions/session%2F1/activity", // iws-ui keep the encoded session route 2026-12-03-16-02
      expect.objectContaining({ // iws-ui inspect the POST contract 2026-12-03-16-02
        method: "POST", // iws-ui preserve explicit decision submission 2026-12-03-16-02
        body: JSON.stringify({ turn_id: "turn-1", id: "approval-1", allow: true }), // iws-ui carry turn and action identity 2026-12-03-16-02
      }), // iws-ui finish the request assertion 2026-12-03-16-02
    ); // iws-ui close the wire-contract regression 2026-12-03-16-02
  }); // iws-ui finish the turn-bound decision test 2026-12-03-16-02

  it("preserves structured API errors and empty successful void responses", async () => {
    vi.spyOn(globalThis, "fetch")
      .mockResolvedValueOnce(jsonResponse(503, {
        error: {
          code: "UI_SERVICE_UNAVAILABLE",
          message: "request could not be completed",
        },
      }))
      .mockResolvedValueOnce(textResponse(204, ""));

    const apiError = await api.runtime().catch((caught: unknown) => caught);
    expect(apiError).toBeInstanceOf(ApiError);
    expect(apiError).toMatchObject({
      status: 503,
      code: "UI_SERVICE_UNAVAILABLE",
      message: "request could not be completed",
    });
    await expect(api.deleteSession("session-1")).resolves.toBeUndefined();
  });
});