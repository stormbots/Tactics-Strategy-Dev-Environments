import type { SetupProject } from "./setupReview";

export function SetupScopeSummary({ workspace, projectCount, projects = [] }: { workspace: string | null; projectCount: number | null; projects?: SetupProject[] }) {
  if (!workspace) return null;
  return <>
    <p>Project workspace: <code>{workspace}</code></p>
    {projectCount !== null && <p>Projects listed for setup: {projectCount}.</p>}
    {projects.length > 0 && <div role="group" aria-label="Reviewed project locations">
      <p>Review where each project will be kept:</p>
      <ul>{projects.map((project) => <li key={project.id}>
        <strong>{project.id}</strong>: <code>{project.path}</code>
        <p>{project.state === "existing" ? "This folder already exists. Its files will be kept; checks will confirm whether it is ready." : "This folder is missing. Setup will copy the reviewed project here."}</p>
      </li>)}</ul>
    </div>}
  </>;
}
