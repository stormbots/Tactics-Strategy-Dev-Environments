import { beforeEach, describe, expect, it, vi } from "../testing/unitApi";
import { invoke } from "@tauri-apps/api/core";
import { reviewLocations, saveLocations, discardLocations, openSavedWorkspace } from "./projectLocations";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => ({})), isTauri: () => true }));
beforeEach(() => { vi.mocked(invoke).mockClear(); });
describe("native location bridge", () => {
  it("sends candidate paths only to inspection and an opaque ID only to explicit Save", async () => {
    const draft = { revision: 2, workspace: "/home/student/Workspace", projects: [{ projectId: "Course", path: "/home/student/Existing clone" }] };
    await reviewLocations(draft); expect(invoke).toHaveBeenCalledWith("review_project_locations", { draft });
    vi.mocked(invoke).mockClear(); await saveLocations("native-review");
    expect(invoke).toHaveBeenCalledExactlyOnceWith("save_project_locations", { reviewId: "native-review" });
  });
  it("opens only the fixed current-workspace destination and discards only a native review ID", async () => {
    await openSavedWorkspace(); expect(invoke).toHaveBeenCalledWith("open_destination", { destination: "workspace" });
    await discardLocations("native-review"); expect(invoke).toHaveBeenCalledWith("discard_project_locations", { reviewId: "native-review" });
  });
});
