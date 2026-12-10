import { afterEach, beforeEach, describe, expect, it, vi } from "../testing/unitApi";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import App from "./App";
import { operate } from "./bridge";
import { prepareSetupReview, discardSetupReview } from "./setupReview";

vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock("./setupReview", () => ({ prepareSetupReview: vi.fn(), discardSetupReview: vi.fn(async () => {}) }));
vi.mock("./bridge", async () => {
  const actual = await vi.importActual<typeof import("./bridge")>("./bridge");
  return { ...actual, native: true,
    inspect: vi.fn(async () => ({ code: 0, success: true, validation_collected_at: 1796920000,
      lines: ["SKYVIEW_EVENT|validation|PASS|Git: 2.49", "SKYVIEW_EVENT|summary|0|All required checks passed"],
      log_path: "test.log", platform: { label: "Linux Mint 22.3", supported: true } })),
    operate: vi.fn(async () => ({ code: 75, success: false, lines: [], log_path: "test.log",
      platform: { label: "Linux Mint 22.3", supported: true }, mutation_outcome: "not_started" })),
  };
});
vi.mock("./updateDiscovery", async () => {
  const actual = await vi.importActual<typeof import("./updateDiscovery")>("./updateDiscovery");
  return { ...actual, checkPreflight: vi.fn(async () => [{ name: "System disk", status: "pass", detail: "Enough space" }]) };
});
beforeEach(() => {
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} });
  vi.mocked(operate).mockClear();
  vi.mocked(prepareSetupReview).mockReset();
  vi.mocked(discardSetupReview).mockClear();
  vi.mocked(prepareSetupReview).mockResolvedValue({ reviewId: "native-review-id", workspace: "/home/student/Development" });
});
afterEach(() => { cleanup(); vi.unstubAllGlobals(); });
async function requestInstall() {
  const summary = screen.getByText("Other actions");
  if (!summary.closest("details")?.open) fireEvent.click(summary);
  fireEvent.click(screen.getByRole("button", { name: "Install development tools" }));
}
async function ready() {
  render(<App />);
  await screen.findByRole("heading", { name: "Ready!" });
}
describe("native application setup review", () => {
  it("shows the captured workspace and submits its native ID only after confirmation", async () => {
    await ready(); await requestInstall();
    await screen.findByRole("heading", { name: "Before Install begins" });
    expect(screen.getByText("/home/student/Development")).toBeTruthy();
    expect(operate).not.toHaveBeenCalled();
    const button = screen.getByRole("button", { name: "Continue with Install" });
    await waitFor(() => expect((button as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(button);
    await waitFor(() => expect(operate).toHaveBeenCalledTimes(1));
    expect(vi.mocked(operate).mock.calls[0][6]).toBe("native-review-id");
  });
  it("cancels the matching review without launching setup", async () => {
    await ready(); await requestInstall();
    await screen.findByRole("heading", { name: "Before Install begins" });
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(discardSetupReview).toHaveBeenCalledWith("native-review-id"));
    expect(operate).not.toHaveBeenCalled();
  });
  it("shows a failed source review without substituting a workspace or starting work", async () => {
    vi.mocked(prepareSetupReview).mockRejectedValueOnce(new Error("Saved workspace needs review"));
    await ready(); await requestInstall();
    await screen.findByText(/Saved workspace needs review/);
    expect(screen.queryByRole("button", { name: "Continue with Install" })).toBeNull();
    expect(operate).not.toHaveBeenCalled();
  });
  it("discards a late native review after navigation and never launches it", async () => {
    let finish!: (value: {reviewId: string; workspace: string}) => void;
    vi.mocked(prepareSetupReview).mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
    await ready(); await requestInstall();
    await waitFor(() => expect(prepareSetupReview).toHaveBeenCalledTimes(1));
    fireEvent.click(screen.getByRole("button", { name: "About" }));
    finish({ reviewId: "late-review", workspace: "/home/student/Development" });
    await waitFor(() => expect(discardSetupReview).toHaveBeenCalledWith("late-review"));
    expect(screen.queryByRole("button", { name: "Continue with Install" })).toBeNull();
    expect(operate).not.toHaveBeenCalled();
  });
});
