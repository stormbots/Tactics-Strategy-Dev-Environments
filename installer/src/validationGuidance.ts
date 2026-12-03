import { toolForCheck, type Check, type ToolRecord } from "./model";

export type Guidance = {
  title: string;
  impact: string;
  next: string;
  category: "Repair" | "Update" | "Manual step" | "Diagnostic review";
  operation?: "repair" | "update";
  destination?: "schedule";
};
export const operationScope = {
  repair:
    "Repair runs the full workflow for managed tools, workspace/editor configuration, and weekly maintenance. It can change settings for other checks as well.",
  update:
    "Update refreshes the managed development-tool set within the approved runtime families. SDE application updates have a separate maintenance policy.",
};
const repair = (title: string, impact: string): Guidance => ({
  title,
  impact,
  next: "Review Repair to restore the managed setup, then run validation again. If the check still fails, keep the diagnostic details and create a support report.",
  category: "Repair",
  operation: "repair",
});
const diagnostics = (
  title: string,
  impact: string,
  next: string,
): Guidance => ({
  title,
  impact,
  next,
  category: "Diagnostic review",
});
const manual = (title: string, impact: string, next: string): Guidance => ({
  title,
  impact,
  next,
  category: "Manual step",
});
const extensions = new Set([
  "dbaeumer.vscode-eslint",
  "esbenp.prettier-vscode",
  "editorconfig.editorconfig",
  "usernamehw.errorlens",
  "streetsidesoftware.code-spell-checker",
  "humao.rest-client",
  "mhutchie.git-graph",
  "vitest.explorer",
]);
const tools =
  "Git|GitHub CLI|Node\\.js|npm|Python(?: 3\\.14)?|pip|VSCodium|DBeaver|PyCharm|Chrome|Firefox|PowerShell 7|OpenSSH|7-Zip";
const missingTool = new RegExp(`^(${tools})(?:: not installed| not found)$`);
const runtimeFailure = new RegExp(
  `^(${tools}): expected runtime family or usable command; detected `,
);

/** Recognize messages narrowly; unknown checks offer diagnostics, not inferred repairs. */
export function validationGuidance(
  check: Check,
  record?: ToolRecord,
  supported = true,
): Guidance | undefined {
  if (/^Weekly maintenance/.test(check.message))
    return {
      ...diagnostics(
        "Maintenance schedule",
        check.status === "INFO"
          ? check.message
          : "This earlier result needs a fresh schedule check.",
        "Open Schedule to read the current state, next run and earlier results. Refreshing the schedule does not start maintenance or change its settings.",
      ),
      destination: "schedule",
    };
  if (check.status === "INFO") return;
  if (check.status === "PASS") {
    if (
      supported &&
      record?.updateAvailable &&
      record.updateCheck === "current" &&
      record.tool === toolForCheck(check)
    ) {
      return {
        title: `Managed update available for ${record.tool}`,
        impact:
          "This tool passed validation. A newer managed version is available.",
        next: "Review Update if you want to refresh the managed tools, then validate again.",
        category: "Update",
        operation: "update",
      };
    }
    return;
  }
  if (!supported)
    return diagnostics(
      "This platform needs verification",
      "SDE has not confirmed a supported workstation platform.",
      "Check the operating-system information against SDE's supported platforms before setup or maintenance. Keep the details in a support report if it cannot be verified.",
    );
  const message = check.message;
  const oldApplication =
    /^(DBeaver|Chrome|Firefox)(?:: not installed| not found)$/.exec(
      message,
    )?.[1] ?? (message === "Google Chrome not found" ? "Chrome" : undefined);
  if (check.status === "FAIL" && oldApplication)
    return diagnostics(
      `${oldApplication} needs a fresh check`,
      `This older check looked only in a few places. ${oldApplication} may already be installed somewhere else.`,
      "Check again to look for supported installations. This message alone does not mean you need to reinstall or move the app.",
    );
  const match = missingTool.exec(message);
  if (
    check.status === "FAIL" &&
    (match || message === "Google Chrome not found")
  ) {
    const name = match?.[1] ?? "Chrome";
    return repair(
      `${name} could not be found`,
      `The ${name} check did not find the required managed tool. Work that depends on it may be blocked.`,
    );
  }
  if (
    check.status === "FAIL" &&
    (runtimeFailure.test(message) ||
      /^Node\.js must remain on 24\.x; detected /.test(message) ||
      /^Expected Python 3\.14\.x; detected /.test(message))
  ) {
    return diagnostics(
      "A required command or runtime could not be verified",
      "The command did not run as expected or the required runtime family was not detected. Managed projects may not run correctly.",
      "Review the detected version and command path in Technical details. Preserve Linux system Python and existing project environments. Keep a support report before choosing a repair; do not infer a package change from this message alone.",
    );
  }
  if (
    check.status === "FAIL" &&
    message === "Python 3.14 could not create a venv with pip"
  )
    return repair(
      "Python project environments are not ready",
      "SDE could not create an isolated Python environment with pip. Python projects may be unable to install their dependencies.",
    );
  if (
    check.status === "FAIL" &&
    message === "SDE could not check your workspace folder. Check the drive and folder access. Your saved choice has not been changed."
  )
    return diagnostics(
      "We couldn’t check your workspace folder",
      "SDE could not confirm access to the folder you use for projects. Your files and saved choice have not been changed.",
      "Check that the drive is connected and you can open the folder. Check again after access is restored. Create a support report if the check still fails.",
    );
  if (
    check.status === "FAIL" &&
    message === "Your workspace choice changed during the check. Check again to get current results."
  )
    return diagnostics(
      "Your folder choice changed during the check",
      "These results do not confirm the current workspace or project folders.",
      "Check again to get results for your current choice. Your files have not been changed.",
    );
  if (
    check.status === "FAIL" &&
    (/^SDE could not check the project folder for [A-Za-z0-9_-][A-Za-z0-9._-]{0,127}\. Review its saved location and Git access\. Your files have not been changed\.$/.test(message) ||
      message === "SDE could not read a configured project name. Create a support report." ||
      message === "SDE could not read the configured project list. Create a support report.")
  )
    return diagnostics(
      "We couldn’t finish checking a project folder",
      "SDE could not confirm a required project folder. This does not mean your work is missing.",
      "Review the project name and saved location in the check details. Confirm the drive and folder are available, then Check again. Create a support report if the problem continues.",
    );
  if (
    check.status === "FAIL" &&
    (message === "Development folder" ||
      /^Development workspace missing: .+/.test(message))
  )
    return repair(
      "The development workspace could not be found",
      "The standard location for student projects was not found. Existing projects may be stored elsewhere.",
    );
  if (
    check.status === "FAIL" &&
    (message === "VSCodium settings present" ||
      /^VSCodium settings file missing: .+/.test(message))
  )
    return diagnostics(
      "VSCodium may be using its defaults",
      "A missing preferences file does not mean VSCodium is broken.",
      "Run a fresh check. SDE checks required editor features separately and preserves your preferences.",
    );
  const extension =
    /^(?:Editor extension: |VSCodium extension missing: )(.+)$/.exec(
      message,
    )?.[1];
  if (
    check.status === "FAIL" &&
    extension &&
    extensions.has(extension.toLowerCase())
  )
    return repair(
      `An editor extension is missing: ${extension}`,
      "A standard editor feature may be unavailable until the extension is installed.",
    );
  if (
    check.status === "FAIL" &&
    message === "Managed PyCharm installation/symlink is missing"
  )
    return diagnostics(
      "PyCharm needs a fresh check",
      "This older check looked only in SDE's usual folder. PyCharm may be installed somewhere else.",
      "Check again to look for supported PyCharm installations. This message alone does not mean you need to reinstall or move PyCharm.",
    );
  if (
    check.status === "FAIL" &&
    ["Windows long paths enabled", "Windows developer mode enabled"].includes(
      message,
    )
  )
    return repair(
      "A Windows development setting needs attention",
      "A required Windows or File Explorer setting did not match the development baseline.",
    );
  if (check.status === "FAIL" && message === "File extensions visible")
    return manual(
      "File-name visibility could not be verified",
      "Hidden file extensions can make it difficult to recognize project file types.",
      "In File Explorer, choose View > Show > File name extensions, then validate again.",
    );
  const gitDefaults: Record<string, string> = {
    "Git default init.defaultBranch = main":
      "SDE suggests main as the first branch name for new repositories.",
    "Git init.defaultBranch is not main":
      "SDE suggests main as the first branch name for new repositories.",
    "Git default fetch.prune = true":
      "SDE suggests removing outdated remote branch references during fetch.",
    "Git fetch.prune is not true":
      "SDE suggests removing outdated remote branch references during fetch.",
    "Git default pull.ff = only":
      "SDE suggests fast-forward-only pulls to avoid unexpected merge commits.",
    "Git pull.ff is not only":
      "SDE suggests fast-forward-only pulls to avoid unexpected merge commits.",
  };
  if (check.status === "FAIL" && Object.hasOwn(gitDefaults, message))
    return manual(
      "A Git preference differs from a recommendation",
      "Git may still work normally. A different preference alone does not mean it needs repair.",
      `${gitDefaults[message]} You can keep an intentional choice. Run a fresh check to replace this older result. Git identity is optional.`,
    );
  if (
    /^(?:Configured repository: |Configured repository missing: )/.test(
      message,
    ) &&
    check.status === "FAIL"
  )
    return diagnostics(
      "A configured project could not be verified",
      "The configured project folder was not recognized as a Git repository. This check does not establish whether your work is missing.",
      "Confirm the configured repository, its location, and your access against the project setup instructions. Preserve existing folders and keep the diagnostic details if access remains unavailable.",
    );
  if (
    message.startsWith("Expected Linux Mint; detected ") ||
    message === "/etc/os-release is unavailable"
  )
    return diagnostics(
      "The supported Linux platform could not be confirmed",
      "SDE could not verify Linux Mint. Provisioning on an unsupported system may be unsafe.",
      "Confirm the operating system against SDE's supported-platform requirements before changing packages or system settings. Save a support report if it cannot be verified.",
    );
  if (
    check.status === "WARNING" &&
    message === "Cinnamon desktop session not detected in this shell"
  )
    return manual(
      "The desktop session could not be confirmed",
      "This warning does not count as a failed check. Desktop-specific behavior has not been verified in this session.",
      "Open SDE from your Cinnamon desktop and validate again. If you are already using Cinnamon, keep the session details in a support report.",
    );
  if (
    check.status === "WARNING" &&
    message ===
      "Could not verify all VSCodium baseline settings (file may contain JSONC or user customizations)"
  )
    return manual(
      "An older VSCodium settings check needs a refresh",
      "Comments and personal preferences are supported. They do not mean VSCodium needs repair.",
      "Run a fresh check. Keep your intentional preferences.",
    );
  if (
    check.status === "WARNING" &&
    message === "Tool version and update metadata is unavailable"
  )
    return manual(
      "Tool update availability could not be checked",
      "Installed-tool checks still apply, but this attempt did not establish which managed updates are available.",
      "Check your connection and try validation with managed package update inspection enabled under Advanced. Keep the details in a support report if the warning persists.",
    );
  return diagnostics(
    "This check needs diagnostic review",
    check.status === "FAIL"
      ? "SDE could not confirm this requirement. Workstation readiness cannot be fully verified."
      : "A validation warning needs review. It does not count as a failed check.",
    "Expand Technical details and save a support report. Do not treat unknown diagnostic text as a command or infer a repair from it. Recheck after reviewing the documented setup requirements.",
  );
}
