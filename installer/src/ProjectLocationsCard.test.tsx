import { afterEach, beforeEach, describe, expect, it, vi } from "../testing/unitApi";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { ProjectLocationsCard } from "./ProjectLocationsCard";
import { inspectLocations, reviewLocations, saveLocations, discardLocations, openSavedWorkspace, type LocationResult, type LocationReview } from "./projectLocations";
vi.mock("./projectLocations", () => ({ inspectLocations: vi.fn(), reviewLocations: vi.fn(), saveLocations: vi.fn(), discardLocations: vi.fn(async () => {}), openSavedWorkspace: vi.fn(async () => {}) }));
const initial: LocationResult = { outcome: "notRequested", fingerprint: "old", current: { revision: 2, workspace: "/home/student/Old workspace", projects: [{ projectId: "Course", path: "/home/student/Course clone" }], configuredProjects: ["Course"], source: "saved", fingerprint: "old" }, checks: [{ id: "Course", path: "/home/student/Course clone", state: "existing", workingFolder: true }], checkComplete: true };
const reviewed: LocationReview = { reviewId: "native-choice", workspace: "/home/student/Chosen workspace", projects: initial.checks };
const saved: LocationResult = { ...initial, outcome: "committed", fingerprint: "new", current: { ...initial.current!, workspace: reviewed.workspace, revision: 3, fingerprint: "new" } };
const onWorking = vi.fn(); const onSaveStart = vi.fn(); const onSaved = vi.fn(async () => {}); const onSupport = vi.fn();
function mount(native = true) { return render(<ProjectLocationsCard native={native} busy={false} onWorking={onWorking} onSaveStart={onSaveStart} onSaved={onSaved} onSupport={onSupport} />); }
async function open() { fireEvent.click(screen.getByRole("button", { name: "Review project locations" })); await screen.findByLabelText("Workspace folder"); }
async function review() { fireEvent.change(screen.getByLabelText("Workspace folder"), { target: { value: reviewed.workspace } }); fireEvent.click(screen.getByRole("button", { name: "Review these locations" })); await screen.findByRole("button", { name: "Save these locations" }); }
beforeEach(() => {
  vi.mocked(inspectLocations).mockReset(); vi.mocked(reviewLocations).mockReset(); vi.mocked(saveLocations).mockReset();
  vi.mocked(inspectLocations).mockResolvedValue(initial); vi.mocked(reviewLocations).mockResolvedValue(reviewed); vi.mocked(saveLocations).mockResolvedValue(saved);
});
afterEach(cleanup);
describe("project location workflow", () => {
  it("reviews explicitly, saves only the native ID, checks automatically and opens without changing project files", async () => {
    mount(); await open(); await review();
    expect(saveLocations).not.toHaveBeenCalled();
    expect(reviewLocations).toHaveBeenCalledWith({ revision: 2, workspace: reviewed.workspace, projects: initial.current!.projects });
    expect(screen.getByRole("group", { name: "Location choice review" }).textContent).toContain("does not install tools");
    fireEvent.click(screen.getByRole("button", { name: "Save these locations" }));
    await screen.findByText(/Your location choice is saved/);
    expect(saveLocations).toHaveBeenCalledWith("native-choice");
    expect(onSaveStart).toHaveBeenCalledTimes(1); await waitFor(() => expect(onSaved).toHaveBeenCalledTimes(1));
    expect((screen.getByLabelText("Workspace folder") as HTMLInputElement).value).toBe(reviewed.workspace);
    fireEvent.click(screen.getByRole("button", { name: "Open saved workspace" })); await waitFor(() => expect(openSavedWorkspace).toHaveBeenCalledTimes(1));
    expect(screen.queryByRole("button", { name: "Save these locations" })).toBeNull();
  });
  it("discards a changed or cancelled review instead of reusing its Save decision", async () => {
    mount(); await open(); await review();
    fireEvent.change(screen.getByLabelText("Workspace folder"), { target: { value: "/home/student/Other" } });
    await waitFor(() => expect(discardLocations).toHaveBeenCalledWith("native-choice"));
    expect(screen.queryByRole("button", { name: "Save these locations" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Cancel location review" }));
    expect(screen.queryByLabelText("Workspace folder")).toBeNull(); expect(saveLocations).not.toHaveBeenCalled();
  });
  it("rejects late inspection results after navigation and discards the returned native context", async () => {
    let resolve!: (value: LocationReview) => void;
    vi.mocked(reviewLocations).mockImplementation(() => new Promise((done) => { resolve = done; }));
    const view = mount(); await open(); fireEvent.click(screen.getByRole("button", { name: "Review these locations" }));
    await waitFor(() => expect(reviewLocations).toHaveBeenCalledTimes(1)); view.unmount(); resolve(reviewed);
    await waitFor(() => expect(discardLocations).toHaveBeenCalledWith("native-choice")); expect(saveLocations).not.toHaveBeenCalled();
  });
  it("keeps a saved choice when follow-up is incomplete and rechecks it without another Save", async () => {
    vi.mocked(saveLocations).mockResolvedValue({ ...saved, checkComplete: false, checks: [{ ...initial.checks[0], workingFolder: false }] });
    mount(); await open(); await review(); fireEvent.click(screen.getByRole("button", { name: "Save these locations" }));
    await screen.findByText(/Some location checks are incomplete/);
    expect((screen.getByLabelText("Workspace folder") as HTMLInputElement).value).toBe(reviewed.workspace);
    vi.mocked(inspectLocations).mockResolvedValue(saved);
    fireEvent.click(screen.getByRole("button", { name: "Check current saved locations" }));
    await waitFor(() => expect(screen.queryByText(/Some location checks are incomplete/)).toBeNull());
    expect(saveLocations).toHaveBeenCalledTimes(1);
  });
  it("keeps Save failures in the card and never retries or restores an older reference automatically", async () => {
    vi.mocked(saveLocations).mockRejectedValue(new Error("Your saved choice changed. Review the current locations."));
    mount(); await open(); await review(); fireEvent.click(screen.getByRole("button", { name: "Save these locations" }));
    await screen.findByRole("alert"); await waitFor(() => expect(onSaved).toHaveBeenCalledTimes(1));
    expect((screen.getByRole("button", { name: "Check current saved locations" }) as HTMLButtonElement).disabled).toBe(false);
    expect(screen.queryByRole("button", { name: "Save these locations" })).toBeNull(); expect(saveLocations).toHaveBeenCalledTimes(1);
  });
  it("submits Save once even when the user clicks twice before it finishes", async () => {
    let resolve!: (value: LocationResult) => void;
    vi.mocked(saveLocations).mockImplementation(() => new Promise((done) => { resolve = done; }));
    mount(); await open(); await review(); const button = screen.getByRole("button", { name: "Save these locations" });
    fireEvent.click(button); fireEvent.click(button); expect(saveLocations).toHaveBeenCalledTimes(1);
    resolve(saved); await screen.findByText(/Your location choice is saved/);
  });
  it("reads persisted choices again after reopening instead of keeping browser-only preferences", async () => {
    const view = mount(); await open(); view.unmount(); vi.mocked(inspectLocations).mockResolvedValue(saved);
    mount(); await open(); expect((screen.getByLabelText("Workspace folder") as HTMLInputElement).value).toBe(reviewed.workspace);
    expect(inspectLocations).toHaveBeenCalledTimes(2); expect(saveLocations).not.toHaveBeenCalled();
  });
  it("keeps earlier paths visible when a read fails and does not replace them with defaults", async () => {
    mount(); await open(); vi.mocked(inspectLocations).mockRejectedValue(new Error("Access could not be checked."));
    fireEvent.click(screen.getByRole("button", { name: "Check current saved locations" })); await screen.findByRole("alert");
    expect((screen.getByLabelText("Workspace folder") as HTMLInputElement).value).toBe(initial.current!.workspace);
    expect(screen.getByText(/Saved workspace at last check/)).toBeTruthy(); expect(saveLocations).not.toHaveBeenCalled();
  });
  it("leaves native-only location decisions disabled in preview", () => {
    mount(false); expect((screen.getByRole("button", { name: "Review project locations" }) as HTMLButtonElement).disabled).toBe(true);
    expect(inspectLocations).not.toHaveBeenCalled(); expect(saveLocations).not.toHaveBeenCalled();
  });
  it("supports a workspace-only choice without inventing required projects", async () => {
    vi.mocked(inspectLocations).mockResolvedValue({ ...initial, current: { ...initial.current!, configuredProjects: [], projects: [] }, checks: [] });
    vi.mocked(reviewLocations).mockResolvedValue({ ...reviewed, projects: [] });
    vi.mocked(saveLocations).mockResolvedValue({ ...saved, current: { ...saved.current!, configuredProjects: [], projects: [] }, checks: [] });
    mount(); await open();
    expect(screen.getByText(/No projects are configured/)).toBeTruthy();
    expect(screen.queryByRole("combobox")).toBeNull();
    await review(); fireEvent.click(screen.getByRole("button", { name: "Save these locations" }));
    await screen.findByText(/Your location choice is saved/);
    expect(saveLocations).toHaveBeenCalledExactlyOnceWith("native-choice");
  });

});
