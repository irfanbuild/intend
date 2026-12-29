import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  listen: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: mocks.listen }));

import { api } from "./api";

describe("api write ordering", () => {
  beforeEach(() => {
    mocks.invoke.mockReset();
    mocks.listen.mockReset();
  });

  it("does not invoke a second write before the first resolves", async () => {
    let resolveFirst!: (value: unknown) => void;
    const first = new Promise((resolve) => {
      resolveFirst = resolve;
    });
    mocks.invoke.mockReturnValueOnce(first).mockResolvedValueOnce(null);

    const save = api.saveDraft("capture", null, "Words", null);
    const discard = api.discardDraft("capture", "d1");
    await Promise.resolve();

    const beforeResolve = mocks.invoke.mock.calls.map((call) => call[0]);
    resolveFirst({ id: "d1" });
    await Promise.all([save, discard]);

    expect(beforeResolve).toEqual(["save_draft"]);
    expect(mocks.invoke.mock.calls[0]).toEqual([
      "save_draft",
      { surface: "capture", localDay: null, body: "Words", id: null },
    ]);
    expect(mocks.invoke.mock.calls.map((call) => call[0])).toEqual([
      "save_draft",
      "discard_draft",
    ]);
    expect(mocks.invoke.mock.calls[1]).toEqual(["discard_draft", { surface: "capture", id: "d1" }]);
  });

  it("runs the next write after the previous one rejects", async () => {
    mocks.invoke
      .mockRejectedValueOnce(new Error("save failed"))
      .mockResolvedValueOnce(undefined);

    const first = api.saveDraft("capture", null, "Words", null);
    const second = api.skipMorning();

    await expect(first).rejects.toThrow("save failed");
    await second;

    expect(mocks.invoke).toHaveBeenCalledTimes(2);
    expect(mocks.invoke).toHaveBeenLastCalledWith("skip_morning");
  });
});
