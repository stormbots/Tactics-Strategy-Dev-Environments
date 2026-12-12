import { invoke } from "@tauri-apps/api/core";
import { nativeRead, type ReadSequence } from "./nativeReadQueue";
import type { OperationKind } from "./safeOperations";

// This opaque ID resolves only a retained source context in the main window.
// It cannot authorize an operation or supply a workspace path to execution.
export type SetupProject = { id: string; path: string; state: "existing" | "absent" };
export type SetupReview = { reviewId: string; workspace: string; projectCount?: number; projects?: SetupProject[] };
export async function prepareSetupReview(operation: OperationKind, lease?: ReadSequence): Promise<SetupReview> {
  return nativeRead(() => invoke<SetupReview>("prepare_setup_review", { operation }), lease);
}

export async function discardSetupReview(reviewId: string): Promise<void> {
  await invoke("discard_setup_review", { reviewId });
}
