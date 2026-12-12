# Refine UX project-location UAT candidate 1.2.24

Status: preparation only. This candidate has not been signed, published,
authenticated or accepted by the owner. Stable 1.2.22 and the existing 1.2.23
prerelease stay unchanged. This is a scoped test candidate for #160/#161, not a
claim that every accepted follow-up requirement is complete.

## What to try

On Overview, review an existing workspace and any configured project folders.
Save the reviewed choice explicitly. SDE checks it automatically, lets you open
the saved workspace, and remembers the choice after you reopen the app. Saving
changes only the location reference. It does not move projects, copy another
clone, change Git settings, install tools or clear a safety finding.

The candidate includes the follow-up startup, tool checks and preference-
preservation increments already merged into main. Check the current findings
and their own review paths during ordinary use. A newer default Python or Node
installation is separate from whether the required compatible installation works.
Windows file-name extensions remain required; a later approved full operation
may enable them as disclosed in its review. Location Save does not do so.

## Scope and evidence limits

The location flow is implemented through #212; its full source and exact-main
[verification](https://github.com/stormbots/Tactics-Strategy-Dev-Environments/actions/runs/48936608912)
passed at `4c1da01b9ec4bf4c1ce2da11be5a86ee23146925`. Candidate preparation changes
need their own required PR and exact-main checks, plus rebuilt same-source
1.2.23 → 1.2.24 Windows SYSTEM and actual Mint upgrade evidence.

Git working-folder checks do not prove course identity. No configured projects
means a workspace-only test is valid; do not invent a required project. Remaining
project-identity/requirement and maintenance-restoration acceptance stays tracked
in #161. No new selective repair or maintenance Enable action is promised. Keep
unsupported routes unavailable and retain all existing approval and safety gates.

Only 1.2.24 may be published by the protected candidate workflow. Its rebuilt
1.2.23 baseline is an unpublished test fixture, not a replacement for the existing
release. The tool baseline and dependency versions do not change.

Use [the candidate UAT sheet](PROJECT-LOCATION-UAT-1.2.24.md) only after its exact
asset record and independent authentication are complete. Do not install unsigned
Actions artifacts. Human signing approval, owner UAT of this exact candidate and
stable promotion are separate decisions. No fleet or policy-resumption action is
authorized by this candidate.
