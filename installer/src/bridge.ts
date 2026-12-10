import { nativeRead, type ReadSequence } from "./nativeReadQueue";
import { invoke, isTauri } from "@tauri-apps/api/core";
import type { Mode, Report, Schedule } from "./model";
import type { OperationIncident } from "./safeOperations";
import type { SupportContext } from "./supportReport";
import { version } from "../package.json";
export const appVersion = version;
export type Destination =
  "editor" | "workspace" | "logs" | "maintenance" | "repository" | "skyview";
export const native = isTauri();
const sample = [
  "SKYVIEW_EVENT|validation|PASS|Git: git version 2.49.0",
  "SKYVIEW_EVENT|validation|PASS|GitHub CLI: 2.76.0",
  "SKYVIEW_EVENT|validation|PASS|Node.js: v24.10.0",
  "SKYVIEW_EVENT|validation|PASS|npm: 11.6.0",
  "SKYVIEW_EVENT|validation|FAIL|Python 3.14: not installed",
  "SKYVIEW_EVENT|validation|FAIL|VSCodium: not installed",
  "SKYVIEW_EVENT|validation|FAIL|DBeaver: not installed",
  "SKYVIEW_EVENT|validation|FAIL|PyCharm: not installed",
  "SKYVIEW_EVENT|validation|PASS|Firefox: installed",
  "SKYVIEW_EVENT|validation|FAIL|Chrome: not installed",
  "SKYVIEW_EVENT|validation|FAIL|Weekly maintenance enabled",
  "SKYVIEW_EVENT|validation|INFO|Git identity: not configured (optional)",
  "SKYVIEW_EVENT|validation|INFO|GitHub authentication: not configured (optional)",
  "SKYVIEW_EVENT|summary|6|Some components are missing",
];
const previewTools = [
  {
    tool: "Git",
    installedVersion: "2.49.0",
    availableVersion: "2.50.0",
    updateAvailable: true,
    updateCheck: "current",
  },
  {
    tool: "GitHub CLI",
    installedVersion: "2.76.0",
    availableVersion: null,
    updateAvailable: false,
    updateCheck: "current",
  },
  {
    tool: "Node.js",
    installedVersion: "24.10.0",
    availableVersion: "24.11.0",
    updateAvailable: true,
    updateCheck: "current",
  },
  {
    tool: "Firefox",
    installedVersion: "144.0",
    availableVersion: null,
    updateAvailable: false,
    updateCheck: "unavailable",
  },
];
const metadata = previewTools.map(
  (t) => `SKYVIEW_EVENT|tool|${t.tool}|${JSON.stringify(t)}`,
);
// Synthetic browser fixture only; native times come from the validator.
const previewReport: Report = {
  validation_collected_at: Math.floor(Date.now() / 1000),
  code: 1,
  success: false,
  lines: [...sample, ...metadata],
  log_path: "Preview — no files are written",
  platform: { label: "Linux Mint 22.2 · amd64", supported: true },
};
export async function inspect(lease?: ReadSequence): Promise<Report> {
  return native
    ? nativeRead(() => invoke("inspect_system"), lease)
    : previewReport;
}
export async function operate(
  mode: Mode,
  id: string,
  checkUpdates: boolean,
  acknowledgedUncertainty: boolean,
  emit: (line: string) => void,
  lease?: ReadSequence,
  setupReviewId?: string,
): Promise<Report> {
  if (native) {
    const run = () =>
      invoke<Report>("run_operation", {
        operation: mode,
        runId: id,
        checkUpdates,
        acknowledgedUncertainty,
        ...(setupReviewId === undefined ? {} : { setupReviewId }),
      });
    return mode === "validate" ? nativeRead(run, lease) : run();
  }
  const lines: string[] = [];
  for (const [percent, message] of [
    [5, "Checking system"],
    [20, "Configuring package sources"],
    [40, "Installing development tools"],
    [72, "Verifying PyCharm download"],
    [82, "Configuring your workspace"],
    [95, "Validating environment"],
  ] as const) {
    await new Promise((resolve) => setTimeout(resolve, 450));
    const line = `SKYVIEW_EVENT|progress|${percent}|${message}`;
    lines.push(line);
    emit(line);
  }
  const results =
    mode === "validate"
      ? sample
      : sample.map((s) =>
          s
            .replace("|FAIL|", "|PASS|")
            .replace(": not installed", ": installed")
            .replace(
              "|summary|6|Some components are missing",
              "|summary|0|All required checks passed",
            ),
        );
  const records = previewTools.map((t) => ({
    ...t,
    updateAvailable: checkUpdates && mode !== "update" && t.updateAvailable,
    availableVersion:
      checkUpdates && mode !== "update" ? t.availableVersion : null,
    installedVersion:
      mode === "update"
        ? t.availableVersion || t.installedVersion
        : t.installedVersion,
    updateCheck: checkUpdates ? t.updateCheck : "notChecked",
  }));
  [
    ...results,
    ...records.map((t) => `SKYVIEW_EVENT|tool|${t.tool}|${JSON.stringify(t)}`),
  ].forEach((line) => {
    lines.push(line);
    emit(line);
  });
  return {
    ...previewReport,
    validation_collected_at: Math.floor(Date.now() / 1000),
    lines,
    mutation_outcome: mode === "validate" ? "not_requested" : "completed",
    code: mode === "validate" ? 1 : 0,
    success: mode !== "validate",
  };
}
export async function inspectSchedule(): Promise<Schedule> {
  if (native) return invoke("inspect_schedule");
  return {
    inspectionScope: "schedule",
    inspectionReason: "verified",
    status: "enabled",
    active: true,
    identifier: "skyview-student-dev-update.timer",
    frequency: "Sunday at 03:00; randomized delay up to 1 hour (local time)",
    nextRun: "2026-10-11T10:40:00Z",
    lastRun: "2026-10-04T10:20:00Z",
    lastResult: "success",
    resultDetail: "Service result: success; exit status: 0",
    catchUp: true,
    logFolder: "/var/log/skyview-robotics/student-dev",
    logsAvailable: true,
    note: "",
    observedAt: new Date().toISOString(),
    createdAt: null,
    lastSuccess: "2026-10-04T10:20:00Z",
  };
}
export type IncidentObservation = {
  incident: OperationIncident | null;
  backendActive: boolean;
  backendInterrupted?: boolean;
};
export async function inspectOperationIncident(): Promise<IncidentObservation> {
  if (native) return nativeRead(() => invoke("inspect_operation_incident"));
  return { incident: null, backendActive: false };
}
export async function acknowledgeOperationIncident(id: string): Promise<void> {
  if (native) await invoke("acknowledge_operation_incident", { id });
}
export async function supportContext(
  includeLogs: boolean,
): Promise<SupportContext> {
  if (native)
    return nativeRead(() => invoke("support_context", { includeLogs }));
  return {
    deviceName: "STUDENT-LAPTOP",
    logs: includeLogs ? "Preview log: no workstation data was read." : null,
  };
}
export async function saveSupportReport(html: string): Promise<string | null> {
  if (native) return invoke("save_support_report", { html });
  return "Preview — no file was written";
}
export async function open(destination: Destination, selectionId?: string) {
  if (native) await invoke("open_destination", { destination, selectionId: selectionId ?? null });
}

let previewPaused = false;
export async function setSelfUpdatePaused(
  paused: boolean,
): Promise<import("./model").SelfUpdate> {
  if (native) return invoke("set_self_update_paused", { paused });
  previewPaused = paused;
  return {
    ...(await inspectSelfUpdate()),
    policyChangedAt: Math.floor(Date.now() / 1000),
  };
}
export async function inspectSelfUpdate(): Promise<
  import("./model").SelfUpdate
> {
  if (native) return nativeRead(() => invoke("inspect_self_update"));
  return {
    paused: previewPaused,
    policyChangedAt: null,
    outcome: "unavailable",
    phase: "unknown",
    checkedAt: null,
    completedAt: null,
    applicationVersion: null,
    candidateVersion: null,
    maintenanceEngineVersion: null,
    appliedBaselineVersion: null,
    toolExit: null,
    nativeExit: null,
    rebootRequired: false,
    recoveryAvailable: false,
    logReference: null,
    logFolder: "Preview — no workstation logs",
    coordination: "unavailable",
    action: "Preview mode cannot read workstation SDE update history.",
  };
}
