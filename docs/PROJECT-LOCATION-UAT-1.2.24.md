# Project-location flow 1.2.24 — owner UAT

Status: **Not run. Candidate preparation is in progress.** Do not install an
unsigned PR artifact or the rebuilt 1.2.23 fixture. Begin only after engineering
fills the candidate record and provides the authenticated installers.

## Candidate record

| Item | Record |
| --- | --- |
| Candidate | **1.2.24**, tag v1.2.24; not yet published or accepted |
| Implemented flow | #212; main `4c1da01b9ec4bf4c1ce2da11be5a86ee23146925`; [full exact-main passed](https://github.com/stormbots/Tactics-Strategy-Dev-Environments/actions/runs/48936608912) |
| Candidate preparation source | Pending protected PR merge and full exact-main verification |
| Rebuilt same-source pair | Unpublished 1.2.23 → 1.2.24 Windows SYSTEM / actual Mint results pending |
| Human signing approval | Pending existing sde-release-signing approval; engineering cannot approve for the owner |
| Published source and assets | Pending exact tag/source, prerelease URL and five immutable asset records below |
| Independent authentication | Pending pinned-key manifest signature, installer authentication and full hashes |
| Owner device/account | Not run; ordinary Windows 11 x64 and Linux Mint 22.x amd64 desktop accounts |

| Asset | Immutable asset ID | Bytes | SHA-256 |
| --- | --- | --- | --- |
| Skyview-Dev-Setup-Windows-x64.exe | Pending | Pending | Pending |
| Skyview-Dev-Setup-LinuxMint-amd64.deb | Pending | Pending | Pending |
| SHA256SUMS.txt | Pending | Pending | Pending |
| sde-update.json | Pending | Pending | Pending |
| sde-update.json.minisig | Pending | Pending | Pending |

Replacing an asset or its source makes a new candidate and requires affected
verification and scoped retesting. Preserve historical releases and test evidence.

## Test flow

Follow the [project-location Save runbook](PROJECT-LOCATION-SAVE-UAT.md). Expected
result: choose existing folders → review → explicit Save → automatic checks in
place → Open → reopen SDE and confirm the same saved choice. Only the reference
changes; no move, duplicate clone, Git/remote changes or unrelated dismissal.

If no course projects are configured, test the workspace-only path. Record the
explicit project-binding portion as **Not observed**, rather than inventing a
course or editing policy as a bypass. Save does not create an absent folder.

Record the candidate version in About before testing. Keep existing dirty work,
personal preferences and unrelated findings visible. Try Review then Cancel,
edit then re-review, Save once, and the ordinary success path. Check keyboard
focus, narrow/wide layout, light/dark theme and the earlier keyboard-focus finding.
A failed Save/check must offer a useful next step in the same flow; it must not
retry the write automatically or show an older default as the new saved choice.

Use naturally available failures. Do not kill workers, remove locks or journals,
create interruptions, weaken permissions or repair tools merely for test coverage.
If app updates or maintenance are deliberately paused, report that before the
app installer runs; this UAT sheet grants no policy-resumption authorization.

## Results and release limits

| Platform | Installed candidate confirmed | Flow / evidence | Findings / retest | Owner decision |
| --- | --- | --- | --- | --- |
| Windows 11 | Not run | Not run | Pending | Pending |
| Linux Mint | Not run | Not run | Pending | Pending |

Use Pass, Fail, Not observed or Blocked for each step. Record expected/actual
behavior, candidate/device and screenshots or sanitized support evidence. Report
unexpected project changes, repeated permission prompts or loops before continuing.

This scoped UAT does not close all #160/#161 acceptance. The original startup
failure's owner-device cause is still unconfirmed; source contention tests are not
that device's logs. Remaining project-identity/requirement findings and the
maintenance-restoration threshold stay open. Do not infer a completed restoration
flow, course identity or release acceptance from location Save.

Human signing approval allows the protected candidate step only. Owner acceptance
must name this exact authenticated candidate. Stable/latest promotion, fleet
rollout and policy changes require separate explicit authorization afterward.
