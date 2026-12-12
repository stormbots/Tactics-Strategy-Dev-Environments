# Project-location Save flow: owner UAT

Status: runbook prepared; **owner UAT not run**. Use the exact authenticated
candidate recorded at [#161](https://github.com/stormbots/Tactics-Strategy-Dev-Environments/issues/161).
Do not use an unsigned Actions build as this candidate. Human signing approval,
owner UAT and release promotion are separate gates; this document grants none.

## Candidate record

Before testing, record source/tag/version, full source and exact-main CI links,
signing approval, immutable asset ID/size/SHA-256, pinned-key signature/metadata
and installer authentication, OS/device and ordinary account. Take these from the
release checkpoint; they are pending until that candidate exists. Confirm About
shows the installed candidate version. Keep the earlier keyboard-focus observation
on the general owner UAT list.

## Flow and expected result

Choose existing workspace/project folders, review, explicitly Save, observe the
automatic checks in place, Open, close/reopen SDE and confirm the choice remains.
Only the reference changes. No project moves, duplicate clone, branch/remote or
personal-setting changes. Saving a location does not install a missing project,
fix a tool, acknowledge an interruption or enable maintenance. Other findings
remain independent. Git working-folder verification is not course identity.

A workspace-only choice is supported when no projects are configured. Do not
invent a course or treat the empty project list as failure. To cover an explicit
project binding, use an existing project already in the approved project list;
record its ID and existing Git clone/worktree path. If none is configured, record
that binding portion as Not observed and obtain the normal course policy through
its existing authorized configuration process, without editing it as a UAT bypass.

## Walkthrough on Windows and Mint

Use the normal desktop account, not an administrator/root launch. Choose existing
accessible folders, including a nondefault path with spaces or supported Unicode.
Keep a known uncommitted file in the existing project so preservation is visible.

1. On Overview, open **Review project locations**. Confirm it displays the actual
   saved workspace, or labels the native default as proposed and not saved.
2. Enter the existing workspace path. Where a project is configured, select it
   under **Use an existing folder for a project** and enter its existing working
   folder. An explicit folder outside the workspace must remain a distinct choice.
3. Choose **Review these locations**. Confirm exact displayed paths and clear
   existing/missing/unverified results. No folder or reference changes yet.
4. Change a path, or Cancel and reopen. Confirm the old Save decision disappears
   and the previous saved record/project files remain. Review the intended paths
   again; Save must require this fresh review.
5. Choose **Save these locations** once. Confirm saving and follow-up stay in the
   card. There is no return-and-scroll cycle or extra manual Check Again required
   after a successful collection. The Save button is consumed, not reused.
6. Check the result: the chosen reference is displayed; the known Git folder is
   verified; project/course identity is not overstated. A missing or unverified
   project keeps its own finding. The previous default must not gain a clone.
7. Choose **Open saved workspace**. Confirm the file browser opens the native
   saved workspace. An unavailable folder should yield a useful access/recheck
   action in this flow, not open an old default.
8. Close/reopen SDE. Review locations again and confirm the same saved workspace
   and explicit binding. Confirm the uncommitted file, branch/remotes and personal
   preferences are unchanged. Save alone must not perform the filename-visibility
   repair or waive its separate requirement.

## Failure and race observations

Use naturally available states; do not create an interruption, kill a worker,
remove locks/journals, weaken trust or permissions, or deliberately corrupt a live
record. Disposable automated fixtures cover those boundaries.

- If Save fails, the card should keep the failure and offer current-choice
  recheck/review/support. It must not retry, restore an older record or claim ready.
- If Save succeeds but follow-up fails, the choice remains saved and the check
  stays incomplete in place. **Check current saved locations** retries observation
  without another Save or installation.
- If another process changes the choice, stale review IDs must not overwrite it
  or consume a newer review. Review current choices before a new explicit Save.
- If a selected drive/folder becomes unavailable, keep the choice visible as last
  observed; do not silently create a default workspace or another clone.

Record Pass, Fail, Not observed or Blocked with candidate/device, expected and
actual behavior and screenshots/support evidence. Keep scope limits visible.
Owner acceptance of this flow does not close other #161 criteria or authorize
release promotion. Report unexpected data changes or repeated loops before
continuing on that test device.
