import { useEffect, useRef, useState } from "react";
import { inspectLocations, reviewLocations, saveLocations, discardLocations, openSavedWorkspace, type LocationDraft, type LocationResult, type LocationReview } from "./projectLocations";

export function ProjectLocationsCard({ native, busy, onWorking, onSaveStart, onSaved, onSupport }: {
  native: boolean; busy: boolean; onWorking: (value: boolean) => void; onSaveStart: () => void; onSaved: () => Promise<void>; onSupport: () => void;
}) {
  const [expanded, setExpanded] = useState(false);
  const [working, setWorking] = useState(false);
  const [result, setResult] = useState<LocationResult | null>(null);
  const [draft, setDraft] = useState<LocationDraft | null>(null);
  const [review, setReview] = useState<LocationReview | null>(null);
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");
  const mounted = useRef(true);
  const generation = useRef(0);
  const ticket = useRef<string | null>(null);
  const active = useRef(false);
  const status = useRef<HTMLHeadingElement>(null);
  const locked = busy || working;
  function invalidate() {
    generation.current++;
    const id = ticket.current; ticket.current = null;
    if (id) void discardLocations(id).catch(() => {});
    setReview(null);
  }
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false; generation.current++;
      const id = ticket.current; ticket.current = null;
      if (id) void discardLocations(id).catch(() => {});
    };
  }, []);
  async function task(action: (id: number) => Promise<void>) {
    if (active.current) return;
    active.current = true; setWorking(true); onWorking(true);
    const id = ++generation.current;
    try { await action(id); }
    catch (reason) { if (mounted.current && id === generation.current) { setMessage(""); setError(String(reason)); } }
    finally { active.current = false; if (mounted.current) setWorking(false); onWorking(false); }
  }
  const current = (id: number) => mounted.current && id === generation.current;
  async function load() {
    invalidate(); setExpanded(true); setError(""); setMessage("");
    await task(async (id) => {
      const value = await inspectLocations();
      if (!current(id)) return;
      if (!value?.current) throw new Error("SDE could not read the saved choice. Check access or create a support report.");
      setResult(value); setDraft({ revision: value.current.revision, workspace: value.current.workspace, projects: value.current.projects.map((p) => ({ ...p })) });
    });
  }
  function change(value: LocationDraft) { invalidate(); setDraft(value); setError(""); setMessage(""); }
  async function inspect() {
    if (!draft) return;
    invalidate(); setError(""); setMessage("");
    await task(async (id) => {
      const value = await reviewLocations(draft);
      if (!current(id)) { if (value?.reviewId) void discardLocations(value.reviewId).catch(() => {}); return; }
      if (!value?.reviewId) throw new Error("This review did not finish. Review the locations again.");
      ticket.current = value.reviewId; setReview(value);
      setMessage("Review these locations. Nothing has been saved yet.");
      status.current?.focus();
    });
  }
  async function save() {
    const chosen = ticket.current;
    if (!chosen) return;
    ticket.current = null; setReview(null); setError(""); setMessage("Saving your choice and checking the locations…");
    onSaveStart();
    await task(async (id) => {
      try {
        const value = await saveLocations(chosen);
        if (current(id)) {
          setResult(value);
          if (value.current) setDraft({ revision: value.current.revision, workspace: value.current.workspace, projects: value.current.projects.map((p) => ({ ...p })) });
          setMessage(value.outcome === "committed" && value.checkComplete
            ? "Your location choice is saved. The checks below show what still needs attention."
            : "SDE could not finish confirming the saved choice. Keep these findings and check the current saved locations before trying to save again.");
        }
      } finally {
        // The native Save already ran its project follow-up even if this card
        // unmounted. Refresh the app's separate validation observation as well.
        await onSaved();
      }
      if (current(id)) status.current?.focus();
    });
  }
  async function open() {
    setError("");
    await task(async () => { await openSavedWorkspace(); });
  }
  return <section className="information-card project-locations" aria-labelledby="project-locations-heading" aria-busy={working}>
    <p className="eyebrow">Project locations</p>
    <h2 id="project-locations-heading" tabIndex={-1} ref={status}>Choose where your projects are kept</h2>
    <p>SDE can remember your workspace and existing project folders. Reviewing or saving a location does not move or change your project files.</p>
    {!expanded && <button className="secondary" disabled={!native || locked} onClick={() => void load()}>Review project locations</button>}
    {expanded && <>
      {working && <p role="status">{message || "Checking your project locations…"}</p>}
      {!working && message && <p role="status">{message}</p>}
      {error && <p role="alert">{error}</p>}
      {result?.current && <p>{result.current.source === "saved" ? "Saved workspace at last check" : "Proposed workspace · not saved"}: <code>{result.current.workspace}</code></p>}
      {draft && <fieldset disabled={locked}>
        <legend>Locations to review</legend>
        <label htmlFor="project-workspace-path">Workspace folder</label>
        <input id="project-workspace-path" value={draft.workspace} maxLength={4096} onChange={(e) => change({ ...draft, workspace: e.target.value })} />
        <p>Copy the full path of an existing folder from your file browser, without quote marks around it. Saving this choice will not create or move that folder.</p>
        {draft.projects.map((binding, index) => <div key={binding.projectId}>
          <label htmlFor={`project-binding-${index}`}>Folder for {binding.projectId}</label>
          <input id={`project-binding-${index}`} value={binding.path} maxLength={4096} onChange={(e) => change({ ...draft, projects: draft.projects.map((p, i) => i === index ? { ...p, path: e.target.value } : p) })} />
          <button className="text-button" onClick={() => change({ ...draft, projects: draft.projects.filter((_, i) => i !== index) })}>Use workspace folder for {binding.projectId}</button>
        </div>)}
        {result?.current && draft.projects.length < 64 && result.current.configuredProjects.some((id) => !draft.projects.some((p) => p.projectId === id)) && <label>Use an existing folder for a project
          <select value="" onChange={(e) => {
            const name = e.target.value; if (name) change({ ...draft, projects: [...draft.projects, { projectId: name, path: "" }] });
          }}>
            <option value="">Choose a configured project</option>
            {result.current.configuredProjects.filter((id) => !draft.projects.some((p) => p.projectId === id)).map((id) => <option key={id} value={id}>{id}</option>)}
          </select>
        </label>}
        {result?.current?.configuredProjects.length === 0 && <p>No projects are configured for this setup. You can still save a workspace choice.</p>}
        <p>Projects without a separate folder choice use a folder with their name inside the workspace. Saving does not copy a missing project.</p>
        <button className="secondary" onClick={() => void inspect()}>Review these locations</button>
      </fieldset>}
      {review && <div role="group" aria-label="Location choice review">
        <p>Workspace: <code>{review.workspace}</code></p>
        <LocationChecks checks={review.projects} />
        <p>Save only remembers these locations. It does not install tools, copy projects or change Git settings.</p>
        <button disabled={locked} onClick={() => void save()}>Save these locations</button>
      </div>}
      {!review && result && <LocationChecks checks={result.checks} />}
      {result && !result.checkComplete && result.current?.source === "saved" && <p>Some location checks are incomplete. Your saved choice is kept. Check folder access and Git, then check the saved locations again.</p>}
      <div className="result-actions">
        <button className="secondary" disabled={locked} onClick={() => void load()}>Check current saved locations</button>
        {result?.current?.source === "saved" && <button className="secondary" disabled={locked} onClick={() => void open()}>Open saved workspace</button>}
        <button className="secondary" disabled={locked} onClick={() => { invalidate(); setExpanded(false); setError(""); }}>Cancel location review</button>
        <button className="secondary" disabled={locked} onClick={onSupport}>Create location support report</button>
      </div>
    </>}
  </section>;
}
function LocationChecks({ checks }: { checks: LocationResult["checks"] }) {
  if (!checks.length) return null;
  return <ul aria-label="Project folder checks">{checks.map((check) => <li key={check.id}>
    <strong>{check.id}</strong>: <code>{check.path}</code>
    <p>{check.state === "absent" ? "This project folder is missing. Saving a location does not install or copy it." : check.workingFolder
      ? "SDE verified a Git working folder here. This check does not prove which course project it contains."
      : "SDE could not verify this project folder. Check its location and Git access. Your files have not been changed."}</p>
  </li>)}</ul>;
}
