# Project-location flow 1.2.24 — owner UAT

Status: **Authenticated candidate ready; owner UAT not run.** Human signing
approval and independent authentication are complete for the exact assets below.
Use only these published 1.2.24 installers. The rebuilt 1.2.23 fixture remains
unpublished. This record does not supply owner acceptance or authorize promotion.

## Candidate record

| Item | Record |
| --- | --- |
| Candidate | **1.2.24**, [published prerelease](https://github.com/stormbots/Tactics-Strategy-Dev-Environments/releases/tag/v1.2.24), release ID 479998933; owner acceptance pending |
| Implemented flow | #212; main `4c1da01b9ec4bf4c1ce2da11be5a86ee23146925`; [full exact-main passed](https://github.com/stormbots/Tactics-Strategy-Dev-Environments/actions/runs/48936608912) |
| Candidate preparation source | #213 merged at `30d63e9e4b7c3b2b0b9946479318f0c3bb64a295`; [full exact-main 48952922608](https://github.com/stormbots/Tactics-Strategy-Dev-Environments/actions/runs/48952922608) passed, final logs reviewed |
| Rebuilt same-source pair | Unpublished 1.2.23 → 1.2.24 Windows SYSTEM / actual Mint passed in [protected candidate 48956027707](https://github.com/stormbots/Tactics-Strategy-Dev-Environments/actions/runs/48956027707); [release-branch full CI 48956027995](https://github.com/stormbots/Tactics-Strategy-Dev-Environments/actions/runs/48956027995) passed |
| Human signing approval | `rdpollard` approved sde-release-signing; protected sign/publish completed successfully. Approval history verified through GitHub API; no tool approval made |
| Published source and assets | v1.2.24 points directly to `30d63e9e4b7c3b2b0b9946479318f0c3bb64a295`; five exact asset records below, prerelease=true and draft=false |
| Independent authentication | Independently downloaded all five assets; verified exact-byte manifest with repository-pinned key and minisign 0.10.0 (legacy signatures refused), strict release/platform identity, signed sizes/full payload hashes and all GitHub asset digests; Linux package skyview-dev-setup 1.2.24 amd64; Windows PE/NSIS ProductVersion 1.2.24 agrees with protected native pair |
| Owner device/account | Not run; ordinary Windows 11 x64 and Linux Mint 22.x amd64 desktop accounts |

| Asset | Immutable asset ID | Bytes | SHA-256 |
| --- | --- | --- | --- |
| Skyview-Dev-Setup-Windows-x64.exe | 872564068 | 5709408 | `9224fd5741ae4b8f1698aaa45cca93422b0c518309cbd741ac9db7d7fa21f228` |
| Skyview-Dev-Setup-LinuxMint-amd64.deb | 872564069 | 8571236 | `d0975d943116d319c45f99365aecc7417dccff2ddcb9f282e1affa2f818113b7` |
| SHA256SUMS.txt | 872564070 | 204 | `f950bdc6d155166093fa7644835cc92ee35884514b43e15ec67f65b3f823bd9f` |
| sde-update.json | 872564071 | 625 | `e0c705fd15ccd94a37c56d65187af35ea9cf8cf5cf488d0961621bd1fd927a53` |
| sde-update.json.minisig | 872564074 | 288 | `d4cb6e52a327f54b7f05e534ebd7a0fb2b3592bff4ee2b4628b41ef2c45a01e8` |

Replacing an asset or its source makes a new candidate and requires affected
verification and scoped retesting. Preserve historical releases and test evidence.

## Install the authenticated app

Close SDE while it is idle. If app updates or maintenance are deliberately paused,
report that before installation; this test grants no policy-resumption permission.
Do not run tool Install/Repair or create an interruption for coverage.

- Windows: download [Skyview-Dev-Setup-Windows-x64.exe](https://github.com/stormbots/Tactics-Strategy-Dev-Environments/releases/download/v1.2.24/Skyview-Dev-Setup-Windows-x64.exe), compare its SHA-256 with the row above using `Get-FileHash`, then run the normal app installer. Its ordinary operating-system permission prompts remain required. Minisign authentication is separate from Windows Authenticode; no SmartScreen exemption is promised.
- Mint: download [Skyview-Dev-Setup-LinuxMint-amd64.deb](https://github.com/stormbots/Tactics-Strategy-Dev-Environments/releases/download/v1.2.24/Skyview-Dev-Setup-LinuxMint-amd64.deb), compare its SHA-256 with the row above using `sha256sum`, then install the app package through the normal package installer. From the download folder, the command is `sudo apt install ./Skyview-Dev-Setup-LinuxMint-amd64.deb`.

Open SDE from your normal desktop account. Confirm About shows **1.2.24** before
testing. Do not run the app as administrator/root. A hash mismatch or unexpected
version is a stop-and-report condition; do not use a different asset as a substitute.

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
