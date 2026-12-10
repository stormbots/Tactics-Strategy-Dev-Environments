import { beforeEach, describe, expect, it, vi } from "../testing/unitApi";
import { invoke } from "@tauri-apps/api/core";
import { prepareSetupReview, discardSetupReview } from "./setupReview";
import { operate } from "./bridge";

vi.mock("@tauri-apps/api/core", () => ({ isTauri: () => true, invoke: vi.fn() }));
beforeEach(() => { vi.mocked(invoke).mockReset(); });

describe("native setup review context", () => {
  it("requests only the selected operation and returns the native workspace for display", async () => {
    const ticket = { reviewId: "native-only-id", workspace: "C:\\Development" };
    vi.mocked(invoke).mockResolvedValueOnce(ticket);
    expect(await prepareSetupReview("repair")).toEqual(ticket);
    expect(invoke).toHaveBeenCalledWith("prepare_setup_review", { operation: "repair" });
    expect(invoke).toHaveBeenCalledTimes(1);
  });
  it("passes the one-use context ID with confirmation without passing a workspace path", async () => {
    vi.mocked(invoke).mockResolvedValueOnce({ code: 75, success: false });
    await operate("install", "run-id", false, false, () => {}, undefined, "native-only-id");
    expect(invoke).toHaveBeenCalledWith("run_operation", {
      operation: "install", runId: "run-id", checkUpdates: false,
      acknowledgedUncertainty: false, setupReviewId: "native-only-id",
    });
    expect(invoke).toHaveBeenCalledTimes(1);
  });
  it("keeps read-only validation free of a setup context or preparation request", async () => {
    vi.mocked(invoke).mockResolvedValueOnce({ code: 0, success: true });
    await operate("validate", "run-id", false, false, () => {});
    expect(invoke).toHaveBeenCalledWith("run_operation", {
      operation: "validate", runId: "run-id", checkUpdates: false,
      acknowledgedUncertainty: false,
    });
    expect(invoke).toHaveBeenCalledTimes(1);
  });
  it("cancels using only the matching review ID and never starts an operation", async () => {
    vi.mocked(invoke).mockResolvedValueOnce(undefined);
    await discardSetupReview("old-review-id");
    expect(invoke).toHaveBeenCalledWith("discard_setup_review", { reviewId: "old-review-id" });
    expect(invoke).toHaveBeenCalledTimes(1);
  });
  it("retains preparation failure without substituting a default or retrying", async () => {
    vi.mocked(invoke).mockRejectedValueOnce(new Error("Saved location requires review"));
    await expect(prepareSetupReview("update")).rejects.toThrow("Saved location requires review");
    expect(invoke).toHaveBeenCalledTimes(1);
  });
});
