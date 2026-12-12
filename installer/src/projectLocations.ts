import { invoke } from "@tauri-apps/api/core";
import { nativeRead } from "./nativeReadQueue";
export type ProjectBinding = { projectId: string; path: string };
export type LocationDraft = { revision: number; workspace: string; projects: ProjectBinding[] };
export type CurrentLocations = LocationDraft & { configuredProjects: string[]; source: "saved" | "default"; fingerprint: string | null };
export type LocationCheck = { id: string; path: string; state: "existing" | "absent"; workingFolder: boolean };
export type LocationReview = { reviewId: string; workspace: string; projects: LocationCheck[] };
export type LocationResult = { outcome: "notRequested" | "committed" | "observationUnavailable" | "durabilityUncertain"; fingerprint: string | null; current: CurrentLocations | null; checks: LocationCheck[]; checkComplete: boolean };
export const inspectLocations = () => nativeRead(() => invoke<LocationResult>("inspect_project_locations"));
export const reviewLocations = (draft: LocationDraft) => nativeRead(() => invoke<LocationReview>("review_project_locations", { draft }));
// Explicit reference writes do not enter the read-only queue. No path payload
// can be substituted at Save: the native one-use context owns that decision.
export const saveLocations = (reviewId: string) => invoke<LocationResult>("save_project_locations", { reviewId });
export const discardLocations = (reviewId: string) => invoke<void>("discard_project_locations", { reviewId });
export const openSavedWorkspace = () => nativeRead(() => invoke<void>("open_destination", { destination: "workspace" }));
