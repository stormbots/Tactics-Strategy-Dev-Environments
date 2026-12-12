import { afterEach, beforeEach, describe, expect, it, vi } from "../testing/unitApi";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import App from "./App";
import { inspect, operate } from "./bridge";
import { prepareSetupReview, discardSetupReview } from "./setupReview";
import { saveLocations } from "./projectLocations";
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock("./setupReview", () => ({ prepareSetupReview: vi.fn(async () => ({ reviewId: "old-operation-review", workspace: "/home/student/Old" })), discardSetupReview: vi.fn(async () => {}) }));
vi.mock("./bridge", async () => {
  const actual = await vi.importActual<typeof import("./bridge")>("./bridge");
  return { ...actual, native: true,
    inspect: vi.fn(async () => ({ code: 0, success: true, validation_collected_at: 1796920000, lines: ["SKYVIEW_EVENT|validation|PASS|Git: 2.49", "SKYVIEW_EVENT|summary|0|Complete"], log_path: "fixture.log", platform: { label: "Linux Mint 22.3", supported: true } })),
    operate: vi.fn(),
  };
});
vi.mock("./updateDiscovery", async () => {
  const actual = await vi.importActual<typeof import("./updateDiscovery")>("./updateDiscovery");
  return { ...actual, checkPreflight: vi.fn(async () => [{ name: "System disk", status: "pass", detail: "Enough space" }]) };
});
vi.mock("./projectLocations", () => ({
  inspectLocations: vi.fn(async () => ({ outcome: "notRequested", fingerprint: "old", current: { revision: 2, workspace: "/home/student/Old", projects: [], configuredProjects: [], source: "saved", fingerprint: "old" }, checks: [], checkComplete: true })),
  reviewLocations: vi.fn(async () => ({ reviewId: "location-choice", workspace: "/home/student/New", projects: [] })),
  saveLocations: vi.fn(async () => ({ outcome: "committed", fingerprint: "new", current: { revision: 3, workspace: "/home/student/New", projects: [], configuredProjects: [], source: "saved", fingerprint: "new" }, checks: [], checkComplete: true })),
  discardLocations: vi.fn(async () => {}), openSavedWorkspace: vi.fn(async () => {}),
}));
beforeEach(() => { vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} }); });
afterEach(() => { cleanup(); vi.unstubAllGlobals(); });
async function selectLocations() {
  fireEvent.click(screen.getByRole("button", { name: "Review project locations" }));
  await screen.findByLabelText("Workspace folder");
  fireEvent.change(screen.getByLabelText("Workspace folder"), { target: { value: "/home/student/New" } });
  fireEvent.click(screen.getByRole("button", { name: "Review these locations" }));
  await screen.findByRole("button", { name: "Save these locations" });
}
describe("app project-location integration", () => {
  it("invalidates old operation approval and refreshes validation automatically after reference Save", async () => {
    render(<App />); await screen.findByRole("heading", { name: "Ready!" });
    const disclosure = screen.getByText("Other actions"); if (!disclosure.closest("details")?.open) fireEvent.click(disclosure);
    fireEvent.click(screen.getByRole("button", { name: "Install development tools" }));
    await screen.findByRole("heading", { name: "Before Install begins" });
    expect(prepareSetupReview).toHaveBeenCalledTimes(1);
    await selectLocations(); fireEvent.click(screen.getByRole("button", { name: "Save these locations" }));
    await screen.findByText(/Your location choice is saved/);
    await waitFor(() => expect(inspect).toHaveBeenCalledTimes(2));
    expect(discardSetupReview).toHaveBeenCalledWith("old-operation-review");
    expect(screen.queryByRole("button", { name: "Continue with Install" })).toBeNull();
    expect(operate).not.toHaveBeenCalled(); expect(saveLocations).toHaveBeenCalledExactlyOnceWith("location-choice");
  });
  it("does not keep a previous ready result when the automatic validation collection fails", async () => {
    render(<App />); await screen.findByRole("heading", { name: "Ready!" });
    vi.mocked(inspect).mockRejectedValueOnce(new Error("Collection timed out."));
    await selectLocations(); fireEvent.click(screen.getByRole("button", { name: "Save these locations" }));
    await screen.findByRole("heading", { name: "Check not finished" });
    expect(screen.queryByRole("heading", { name: "Ready!" })).toBeNull();
    expect(saveLocations).toHaveBeenCalledTimes(1); expect(operate).not.toHaveBeenCalled();
    expect((screen.getByLabelText("Workspace folder") as HTMLInputElement).value).toBe("/home/student/New");
  });
});
