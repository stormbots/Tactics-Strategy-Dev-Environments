export function SetupScopeSummary({ workspace, projectCount }: { workspace: string | null; projectCount: number | null }) {
  if (!workspace) return null;
  return <>
    <p>Project workspace: <code>{workspace}</code></p>
    {projectCount !== null && <p>Projects listed for setup: {projectCount}.</p>}
  </>;
}
