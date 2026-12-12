# Saved workspace and project locations: implementation contract

Part of [#161](https://github.com/stormbots/Tactics-Strategy-Dev-Environments/issues/161).
The owner approved this workflow. Implementation is authorized; this contract
requires no new design-approval pause. Source reviewed: main
`4f3aa40d22fec43a2a88059417c18c8ee29d524d`, whose
[full exact-main CI passed](https://github.com/stormbots/Tactics-Strategy-Dev-Environments/actions/runs/45709011070).
Implementation checkpoints below distinguish completed consumers from remaining work.

## The problem to solve together

[Validation](../linux/Validate-SkyviewStudentDev.sh) and
[Open workspace](../installer/src-tauri/src/main.rs) now use the native preference
source, as described in the consumer checkpoints below.
[Profile setup](../linux/Configure-SkyviewUser.sh) and Windows
[repository setup](../windows/chocolatey/tools/Setup-SkyviewRepositories.ps1) now
retain default-only guards on their direct legacy entry points. Those entry
points refuse saved or unavailable references. The GUI saved-reference operation
now connects native project work as described in
[the operation integration checkpoint](#saved-reference-gui-operation-integration).
The existing-folder inspection, explicit Save and automatic follow-up route is
now connected below. Native/runtime, exact-main, signing and owner UAT evidence
remain separate; implementation alone does not satisfy them.

The [working-folder verification](PROJECT-LOCATIONS.md) now recognizes real Git
repositories and linked worktrees. That establishes folder structure, not course-
project identity, persistence, or a shared location used by all operations.

The completed flow must let the student review an existing folder, explicitly
save its reference, automatically check the result, and keep the finding in place
until the relevant evidence resolves it. Save changes only the reference.

## One reference, several consumers

Use one bounded, versioned, per-user location record. All consumers must resolve
it through the same contract; avoid independent preferences in the browser,
validation scripts and native Open handler.

The record distinguishes a workspace container from individual project bindings.
An existing workspace need not itself be a Git repository. A project binding
identifies one configured project and one explicitly selected working folder.
It must not merge different clones or infer a binding from a familiar name.

Persist only schema version, revision, explicit paths/binding IDs and the bounded
identity information needed to recognize changed selections. Do not store
credentials, commands, scripts or a package-maintenance grant. Define the concrete
format and storage path once and test agreement between Windows/Mint/native
consumers before exposing Save. Bound record size, binding count and path lengths;
reject malformed UTF-8, duplicate/unknown fields and unsupported schema versions.

| Reference state | Required behavior |
| --- | --- |
| No saved record | Use the current platform default as the proposed workspace; inspect it before claiming it is available. |
| Saved record and current folder verified | Use that explicit reference in validation and Open; later approved setup must use its reviewed snapshot. |
| Saved folder unavailable or drive disconnected | Keep the saved reference visible and offer access review/reselection. Do not fall back to the old default. |
| Record unreadable, malformed or unsupported | Report an unavailable reference. Do not replace the record, clear the finding or clone at a default. |
| Selected folder or record changed since review | Require a fresh review before Save or a modifying operation uses the changed context. |
| Another clone or fork found | Keep it distinct and show its evidence. Never rewrite remotes or silently replace a saved binding. |

A location record supplies data only. It cannot certify required tools, retire an
incident, acknowledge an interruption, enable maintenance or authorize package
changes. Invalid or missing identity evidence is uncertainty, not permission.

## Review, Save and follow-up

1. **Choose an existing folder.** Accept a literal folder path using a bounded,
   ordinary-user inspector. Do not create the folder, search drives or run code
   from it. Reuse the fixed Git working-folder query where a project is expected.
2. **Show the result.** Distinguish an available workspace container, a verified
   working folder, uncertain project identity, unavailable access and unsupported
   layout. Show which configured project would use the selected folder.
3. **Save explicitly.** Recheck the folder and reference revision. Save only when
   the reviewed selection is still current. Write only the private user record;
   no move, clone, fetch, pull, branch switch, remote rewrite or trust change.
4. **Recheck automatically.** Resolve the saved reference and run the applicable
   permitted project checks. Update the existing finding and summary in place.
   A successful preference write alone cannot become a readiness pass.
5. **Keep failures in the flow.** A failed Save preserves the previous record.
   A failed follow-up retains the saved choice but keeps its unresolved finding
   visible, with retry, access review or support-report actions as appropriate.

Cancel and review-only navigation preserve the previous reference and project
bytes. Prevent duplicate submissions and reject late results after navigation or
a newer selection. Keep keyboard focus at the current result, with no return-and-
scroll cycle. A changed folder needs fresh review rather than automatic retry.

Native Save must validate its arguments and current context independently of the
page. Use an atomic private-file replacement with compare-and-swap revision
semantics, appropriate user ownership/permissions, and checks against links or
foreign replacement. Define recovery for an interrupted write. Keep the old
record on refusal or failure; a malformed existing record is not an empty record.
Cross-process changes and stale UI tickets must be covered explicitly.

## Version 1 format foundation

The native [format module](../coordination/src/project_references.rs) defines the
bounded data format below. It is a parser only. It reads no files, writes no
preferences and adds no application command or completed Save flow. Connecting
the user-owned file reader, every consumer and the reviewed operation snapshot
remains required before Save becomes available.

```json
{
  "schema": 1,
  "platform": "linux",
  "revision": 1,
  "workspace": "/home/student/Development",
  "projects": [
    {
      "projectId": "robot-code",
      "path": "/media/student/School/robot"
    }
  ]
}
```

Every field is required. The platform is `linux` or `windows` and must match the
consumer. The revision is an integer from 1 through 9007199254740991, so readers
using JavaScript numbers can represent it exactly. Later persistence must compare
the expected revision and handle exhaustion without wrapping or silently resetting.
The complete UTF-8 JSON record is at most 16384 bytes. Unknown fields, duplicate
keys, unsupported schemas, invalid UTF-8 and trailing JSON are errors.

`projects` holds at most 64 bindings; an empty list is valid. Each `projectId` is
unique and case-sensitive, with 1–128 ASCII letters, digits, underscores, hyphens
or dots. Its first character cannot be a dot. A binding uses an explicit path;
it need not live inside the workspace. Names, nearby folders and common Git
metadata do not imply that two bindings or clones are interchangeable.

Paths contain at most 4096 UTF-8 bytes and use an explicit absolute spelling.
Linux uses `/`; Windows uses a local drive and backslashes, such as
`C:\Development`. Reject relative paths, empty or dot segments, trailing
separators except filesystem roots, controls, bidirectional override/isolate
characters and `|`. Windows also rejects UNC/device forms, forward slashes,
alternate-stream colons, wildcard characters, ordinary DOS device names and
trailing dots/spaces. Supported Unicode and spaces remain literal data. There
is no shell expansion, home expansion, path normalization or filesystem lookup.

A decoded record is only syntactically acceptable data. It is not proof of
existence, access, ownership, current folder identity, Git trust, project identity
or readiness. In particular, an unmounted drive can have a valid saved path.
Keep that reference visible after an access failure; never decode failure into an
empty/default record. Secure file ownership, link defenses, atomic persistence,
fresh inspection and shared-consumer integration are separate implementation
requirements. The public decoded types expose read-only accessors, and callers
cannot deserialize directly into them to skip validation.

## Read-only file observation foundation

The [file observer](../coordination/src/project_references/store.rs) reads only
`references.json` inside an existing directory supplied by trusted native code.
The caller must choose its fixed per-account application storage directory;
never accept this directory from IPC, project content or a saved preference.
The file observer itself grants no application action. The Open consumer below
uses the native account layer; validator adapters also consume its fixed CLI.
Setup still needs approved operation-context integration.
It adds no Save, provisioning, repair or default-location behavior.

The public observer requires an ordinary account. It distinguishes:

| Observation | Meaning |
| --- | --- |
| Absent | The fixed record was not found inside a checked, existing private directory. |
| Saved | Bounded bytes decoded and the private file/directory identities remained consistent during observation. |
| Unavailable | Storage, ownership, permissions, links, file identity or record contents could not be accepted. |

An absent storage directory is **Unavailable** in this low-level API. It is not
proof of an absent record. The future fixed-path resolver must handle a genuine
first-use directory separately, without treating denied access or malformed state
as permission to use an old default. Observing creates no directory, marker or
lock file, changes no ACL or mode, and never repairs a rejected record.

Linux requires ordinary effective/real user identity, account-owned private
storage and a singly linked regular record. Ancestors must be plain directories
owned by this account or root; other writable ancestors are refused except
root-owned sticky directories. The file is opened without following its final
link and in nonblocking mode, so a FIFO cannot stall the reader. Windows requires
a non-administrator token, current-account ownership, a checked DACL, ordinary
directories without reparse points and a singly linked record. Record handles
deny concurrent write/delete sharing. Directory handles permit write sharing for
child-file publication while still denying deletion or rename of the directory.
Trusted system/administrator access is retained;
foreign read/write grants on private storage are refused. Ancestor checks retain
the system servicing identity without granting it ownership of a user's record.

Reads stop at the record byte bound. Invalid, oversized, linked or unavailable
records remain unresolved and unchanged. File and directory object identities
are checked again before Saved is returned. A local SHA-256 fingerprint includes
those identities and the exact record bytes; replacing a record with identical
bytes/revision must produce different comparison evidence. This is observation
data, not a Save ticket, project inspection or operation permit. Future consumers
must read again, check folder identity and retain their own fresh native gates.
These checks do not provide an atomic filesystem snapshot or an execution lock.

Tests exercise absent versus unavailable storage, preserved disconnected paths,
malformed/oversized bytes, private permissions, hard links, replacement records
and directories, Linux links/FIFOs and root-only foreign ownership, and Windows
junction/ACL handling. The production ordinary-account guard is tested separately
from low-level file fixtures on privileged CI hosts. Actual Windows execution
and supported Mint ownership remain required native evidence. A managed local
workspace with foreign-owned namespace ancestors is intentionally refused; do
not relax the production owner checks to make such a fixture pass. The persistence
and native-account layers below implement writes and bootstrap. Approved setup
integration and the connected Save UI remain open implementation work. The Open
consumer is described below.

## Internal preference-save foundation

The [persistence layer](../coordination/src/project_references/store/persistence.rs)
adds explicit, ordinary-account writes to an **existing** private store. It adds
no GUI command, folder installation, storage-directory provisioning or shared
consumer behavior. Do not expose Save until the remaining native folder review,
fixed storage location and validation/Open/setup integration are complete.

Read-only review captures the storage-directory generation and current record
fingerprint, or a confirmed absent record. The native-owned review cannot be
deserialized or cloned. Dropping it changes nothing. Invalid or unavailable
storage cannot become an empty review. Saving consumes the review after the
explicit user decision; the caller must separately check the reviewed folders.
This context grants no package, interruption, project-write or execution authority.

Before writing, check the strict payload and exact next revision. Revision 1 is
required for first use; later saves increment by one. Exhaustion needs review,
not wraparound or reset. A changed record or replaced directory invalidates the
review even when its bytes and revision are identical to the earlier record.

All SDE preference writers must use the same private `save.gate`. Unix uses a
nonblocking advisory lock; Windows uses an exclusive read/write handle. A busy,
linked, foreign-owned or otherwise unsafe gate is refused, without repair.
Recheck the review under that gate and immediately before publication. This
coordinates cooperating SDE processes; it is not an atomic compare-and-swap
against arbitrary programs that ignore the gate and edit user-owned files.

Write a unique private staging file in the same directory, sync it, close its
write handle, and check its object identity and exact bytes. Windows can finalize
write timestamps when the write handle closes, so a pre-close timestamp alone
cannot identify the completed stage. Publish by a single native rename; first
use forbids replacing an unexpected existing record. Unix syncs the directory;
Windows requests write-through replacement. No project folder or Git data changes.

The API distinguishes outcomes that the future in-place workflow must explain:

| Outcome | Required handling |
| --- | --- |
| Refused or failed before publication | Keep the previous reference. Show a useful access, busy or fresh-review action. |
| Committed and read back | The reference was saved. Automatically run the permitted project checks; this is not readiness. |
| Committed but read-back unavailable/different | Keep the saved-choice result distinct from the failed follow-up. Offer an in-place recheck/access review. |
| Publication succeeded but durability check failed | Explain uncertainty and inspect the current reference before another review. Do not roll back or retry automatically. |

Cleanup removes only the writer's still-identical completed staging object.
Partial writes or unknown/replaced staging paths remain private evidence; there
is no broad temporary-file sweep or deletion of another process's files. The
private gate is coordination metadata, never a machine-operation permission.

Ten new cases cover review/Cancel, private first-save/update, role refusal,
invalid payloads/revisions, identical-record and directory replacements, busy and
unsafe gates, competing reviews, failed publication, post-commit uncertainty and
revision exhaustion. Native Windows/Linux execution is required. Protected/root
fixtures test file mechanics separately from the public ordinary-account guard;
the managed local namespace's foreign-owned ancestors are still refused.

Windows publication retains its pinned directory handle throughout saving.
Directory write sharing is required for child publication, and is separate from
an ACL grant: it gives no additional account permission. The directory's owner,
DACL, reparse-point and identity checks remain required, as do the exclusive Save
gate and read-only record handles. A native regression test requires successful
child publication while the parent remains pinned, refused parent-directory
rename, and refused write/rename access through an open record handle. Native
execution must confirm the publication fix; cross-compilation alone cannot.
See Microsoft's [CreateFile sharing rules](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew).

## Fixed local path and first use

The [preference facade](../coordination/src/project_references/store/preferences.rs)
uses the fixed relative path `project-locations/references.json`. All consumers
must use this contract; do not maintain independent browser or script roots.
Native code resolves the account's **local** application-data base for SDE's
existing identifier, `org.skyviewrobotics.devsetup`. With the standard OS roots,
the resulting paths are:

- Windows: `%LOCALAPPDATA%\org.skyviewrobotics.devsetup\project-locations\references.json`.
- Mint: `${XDG_DATA_HOME:-$HOME/.local/share}/org.skyviewrobotics.devsetup/project-locations/references.json`.

These spellings explain the location; they are not instructions to expand shell
commands or trust an arbitrary Windows environment override. Native callers must
use the account's OS local-data resolver, verify the resulting existing base,
and pass it as literal data. Do not use roaming storage for machine-local folder
paths. Never accept the base from IPC, project files or a preference record.
The facade itself grants no application action. Native Open now consumes it
through the account resolver; validators use its fixed CLI. Approved setup
integration remains open.

The application-data base must already exist, be owned by this account and deny
foreign modification. It can allow read-only access; the preference child must
be private. The native-account layer below establishes that fixed base separately
when it is genuinely absent. This low-level facade never creates or repairs an OS/application base,
changes its permissions, or treats an unavailable base as first use.

Read-only observation returns **Not saved** only after checking the base and
confirming the fixed child or its record is absent. Access refusal, unknown
ownership, links, malformed records and unsupported layouts remain
**Unavailable**. A default location is still only a proposal, never a readiness
pass or authorization to clone. Merely reading or reviewing creates no folder,
record or gate. Cancel changes nothing.

An explicit save consumes a native-owned review of the base generation and the
existing record, or confirmed first use. Validate the payload and revision before
creating anything. First use creates exactly one private child with current-user
ownership, using mode 0700 on Mint and a protected current-user/system/admin DACL
on Windows. Never create recursively or adopt a child that appeared after review;
that is a conflict needing fresh review. Existing children still require all
strict record and Save-gate checks. Subsequent reads and updates resolve the same
fixed path. If creation succeeds but later saving fails, retain the private child
for inspection rather than deleting potentially new evidence or another save.

Parent generation and permission checks remain required. A changed base before
saving is a conflict; uncertainty after record publication stays a post-commit
outcome, with no rollback or automatic retry. First-use directory durability is
checked as well as record durability. This preference context never grants
authority over packages, projects or interruption acknowledgment.

Eight new cases cover read/review/Cancel without provisioning, unavailable bases,
invalid existing stores, private first-save/update under a readable base,
invalid payloads without creation, competing first-use reviews, replaced bases,
unsafe child permissions and public elevation refusal. Native execution remains
required; the local workspace's foreign-owned namespace restriction is unchanged.
The native-account layer below adds base bootstrap. Validation and Open consumers
are described below. Approved setup, fresh Save inspection and the connected UI
remain open. Expose no Save before those are ready.

## Native account resolver, bootstrap and read-only command

The [native account layer](../coordination/src/project_references/store/native.rs)
resolves the current account's storage root. Public entry points take no root,
account-token or path override. Windows uses `SHGetKnownFolderPath` for the
current token's Profile and LocalAppData with `KF_FLAG_DONT_VERIFY`; it does not
create directories or request another user's token. Returned strings are freed
with `CoTaskMemFree`, including error paths. Linux uses the process's configured
HOME and XDG data location as literal paths, then verifies filesystem ownership.
As required by the XDG specification, unset/empty/relative XDG data values use
`$HOME/.local/share`. An unavailable absolute override is not permission to
fall back. Redundant trailing separators in Linux OS directory variables are
removed; dot segments and saved reference paths are never normalized. No process,
shell expansion, profile script or directory search runs.

The OS-reported profile and existing local-data anchor use separate checks.
On Windows, the profile anchor may be owned by this account, SYSTEM or
Administrators. It must still be a plain directory with no untrusted modification
rights. Native Windows CI observed an Administrators-owned profile with a
current-account-owned LocalAppData directory; requiring direct account ownership
of both incorrectly produced `storageUnavailable` before first-use validation.
This profile exception applies only to the current token's OS-known-folder path.
The local-data base, SDE application directory, private preference directory and
record still require current-account ownership. No ownership or ACL repair occurs.
Linux HOME retains its existing account-ownership rule.

A native review records whether its existing anchor is the OS profile or account
data, and retains that distinction through fresh checks and explicit Save.
Every created child uses the strict private/current-account policy. Resolving
the OS target again must match both the captured profile path and local-data
target; an old review cannot switch to a different profile with the same data root.
If the intended root is absent under the verified profile,
capture a bounded chain of missing components, including SDE's fixed identifier.
Reads and review report first use without creating that chain. A missing
redirected root outside the profile is unavailable; an existing, verified
redirected root is supported. Unsupported paths, links and denied access remain
unavailable. At most 16 pending components are accepted.

Only explicit Save can create the reviewed missing chain. Validate the payload
first; resolve the OS storage target again and refuse a changed target instead
of silently switching; recheck the native-owned anchor generation; hold/check each directory;
create private children one at a time without recursion, repair or adoption of
another creation. Then use the same preference facade and locked persistence
contract. A changed anchor or competing creation needs fresh review. Keep partial
private hierarchy as evidence after a failure. Sync the created hierarchy and
report later uncertainty as post-commit, without rollback or automatic retry.
This adds no project-write, package or interruption authority, and no Save UI.

The installed application adds a headless read-only command:

```text
skyview-dev-setup --project-preferences-json
```

It accepts no path or other arguments and runs before GUI/session initialization.
Recognized malformed invocations exit 64 with usage text, rather than starting
the GUI. A valid invocation emits one bounded JSON line, at most 32768 bytes:
`schema`, `status`, `source`, `reason`, `revision`, `fingerprint`, `workspace` and
`projects`. Each project has `projectId` and `path`. The schema is 1.

| Status/source | Exit | Interpretation |
| --- | --- | --- |
| `notSaved` / `defaultProposal` | 0 | No saved reference was found after verified first-use checks. The workspace is the existing platform default proposal, not proof that the folder exists or is ready. |
| `saved` / `savedReference` | 0 | Use the explicit saved workspace/bindings and retain revision/fingerprint for fresh native comparison. Inspect the actual folders separately. |
| `unavailable` / `unavailable` | 75 | Do not choose a default. Workspace/revision/fingerprint are null and projects is empty. Preserve the unresolved access/state finding. |

The fixed reason values are `notSaved`, `saved`, `normalUserRequired`,
`unsupportedPath`, `storageUnavailable`, `invalidRecord` and `changed`. Exit 0
means only that a usable preference observation was returned, never that project
or tool checks passed. Consumers must validate the full schema and status/source
combination, bound/parse stdout as data, and reject unavailable, malformed or
inconsistent output without fallback. No invocation writes a reference, creates
the bootstrap chain, starts maintenance or acknowledges an interruption.

Library cases cover bootstrap without writes, private explicit Save, stale and
competing reviews, redirected roots, malformed/unavailable projections, bounded
depth, argument routing, native OS roots and identifier agreement. Windows
regressions cover an Administrators-owned profile through read/review/Cancel and
explicit first Save; the same owner remains refused for local-data/application/
private directories. Foreign-writable profiles stay unavailable, replaced profile
anchors invalidate reviews, and a changed OS profile cannot reuse a review. Existing
installed Windows/Linux recovery fixtures additionally invoke the real command
while holding the operation gate, require elevated refusal with no workspace,
reject extra arguments and retain original journal assertions. Timeouts apply
only to those diagnostic children, never package/maintenance processes.

This establishes the shared native source for future consumers. Validation,
Open, reviewed setup and the connected Save/follow-up UI still require integration
and actual standard-user workflow evidence before Save is exposed.

References: [Windows known folders](https://learn.microsoft.com/en-us/windows/win32/api/shlobj_core/nf-shlobj_core-shgetknownfolderpath)
and [XDG base directories](https://specifications.freedesktop.org/basedir-spec/latest/).

## Open workspace consumer

The existing Open workspace action now resolves this account's native preference
source for every request. A confirmed **Not saved** result proposes the original
platform default. A **Saved** result selects its explicit workspace. An
**Unavailable** result stops the request; it never chooses the old default.
The CLI and Open share the same native default resolver and stored observations.
No new path, account or storage-root argument is accepted from the frontend.

Before opening, native code verifies that the literal path and its ancestors are
plain directories, checks read access, and captures folder identity with an open
handle. A workspace container need not be a Git repository. Read-only Open does
not require ownership or write access: this preserves support for an accessible,
system-created `C:\Development`. This check grants no permission to Save a new
choice, modify that folder, install software or clone a project.

Immediately before starting the fixed operating-system file browser, re-read the
native source and compare its fingerprint, selected path, account roots and folder
identity. Hold the reviewed folder handle through launch. Windows prevents rename
of that directory while the handle is held. Unix handles do not prevent rename;
the final comparison detects replacement before handoff, but the file browser
accepts a path and cannot guarantee unchanged identity after handoff. This
read-only boundary must not be reused as a modifying-operation snapshot.

Disconnected folders, unreadable storage, invalid records, replaced directories,
changed preferences, unsupported links and denied access leave the choice and
student files unchanged. The action reports a useful access/retry message instead
of recommending installation or silently creating another folder. Starting the
file browser is not a readiness result or proof that it displayed the folder.

Native cases cover confirmed defaults without provisioning, saved locations with
spaces and Unicode, unchanged project/record bytes, absent folders and ordinary
files, denied access and links, changed revisions/account roots, Unix replacement,
Windows pinning, and elevated-account refusal. These tests need the native CI
filesystem for store integration; this managed workspace correctly refuses its
foreign-owned filesystem ancestors. The independent read-only folder probes run
locally without relaxing the preference-store policy.

Validators now consume the common reference as described below. Setup still
needs approved operation-context binding. Save remains unavailable in the UI
until every consumer is safe. This
increment does not complete the connected location workflow or its UAT criteria.

## Validator consumers

Windows and Linux validators now collect the native account source through the
fixed installed application's `--project-preferences-json` command. They do not
read the saved file themselves, reconstruct its storage root, expand a command
from a reference, or select a different account. The existing bounded diagnostic
runner enforces six seconds, strict UTF-8 and 32 KiB output. A missing/older app,
failed command, unavailable result or unsupported protocol cannot select a default.

Both adapters validate the eight-field protocol, source/status/exit-code pairing,
revision and fingerprint, literal platform paths and unique case-sensitive project
IDs. The CLI's canonical compact JSON is part of this internal protocol: require
its exact field order, escaping and representation after decoding. This catches
unknown or duplicate fields even on Windows PowerShell, whose JSON reader can
otherwise discard duplicates. Shared positive/negative vectors are checked by
both adapters, and a native Rust test asserts that the producer still emits the
accepted representation. A future wire-format change must update all consumers.

A confirmed unsaved state selects the native default proposal; a saved state
selects its workspace and explicit project bindings. A configured project without
an explicit binding uses its name beneath that selected workspace. Reject unsafe
IDs and joined paths. A bound project may be outside the workspace. Do not check a
similarly named default folder when that binding is disconnected or unreadable.

Check workspace access without writing or scanning recursively. Project locations
also need plain-directory access before the Git query. Project checks still use
the existing actual-Git-root verifier, including linked worktrees and
Git's ordinary ownership/trust policy. A stored path alone cannot pass a check.
Keep the existing configured-project requiredness policy for this increment;
course identity, optional project classification and separate readiness cards
remain outstanding. Configuration reads are bounded; unreadable or unsupported
lists add a failed required check rather than implying that every project passed.

Collect the related findings before emitting them, then observe the preference
source again. If it changed, replace these results with incomplete-check findings
in the same output. Unavailable evidence stays failed/incomplete; it cannot become
an absence, a readiness pass or permission to install software. Other validation
results and their required failure counts remain intact. The GUI explains these
access, source-change and project-list findings as diagnostic review, with no
package-repair action inferred from the location message. New guidance cases are
registered separately; original assertion fingerprints remain unchanged.

The Windows package and Mint installer ship the new adapters; integrity coverage
is retained. Disposable ordinary-account fixtures exercise the actual installed
native command and validator adapter for first use, an explicit saved worktree,
and a disconnected binding without creating another clone or changing student
work. Local fixtures cover protocol rejection, exact-case binding, real Git,
changed-source results and configuration/access failures. Windows and real Mint
execution must still pass native CI; these checks are not owner desktop UAT.

The legacy guards below refuse unsupported setup. Consuming saved locations in
setup still needs approved-operation snapshots, destination identity checks and
duplicate-clone prevention across every entry point. No Save UI is
exposed by this increment, and no selective install or repair authority is added.

## Default-only setup guards

The GUI checks the native reference source before starting a modifying operation,
before creating an operation journal or requesting privilege. Validation remains
read-only and continues to use saved references. A saved or unavailable reference
stops the default-only setup path with an explanation; it cannot authorize a
fallback, clear an interruption, or imply that changes completed. This guard is
a read-only prerequisite, not a frozen approval ticket or execution permit.

Profile scripts independently require a fresh **Not saved / default proposal**
result before changing workspace/editor settings. Resolve the default through the
same native source used by validation and Open. Recheck before extension work and
before each intended clone. Windows repository setup also applies this guard when
invoked directly, and a `-Root` argument must match the native default; it cannot
select an independent location. Capture the requested root before entering the
coordinator and use a distinct repository-workspace variable so PowerShell's
case-insensitive `$root` scope cannot mix project and coordination paths.

The full Linux manual workflow performs the read-only guard before requesting
sudo. Machine-only package operations keep their existing protected interfaces
and safety gates. The Windows machine baseline retains its existing fixed shared
`C:\Development` directory policy; these guards grant it no access to a saved
user-selected path and no project-cloning authority. No selective installer or
maintenance engine is introduced.

If a choice becomes saved/unavailable after system work already started, profile
and clone checks stop affected work. Existing package outcomes and journals remain
truthful; there is no rollback, automatic reinstall or false completion. Initial
profile refusal preserves editor/workspace settings. The required filename-
visibility setting still applies in a normally admitted Windows profile phase;
refusing an unsupported phase is not an acceptance waiver for hidden extensions.

The adapter's internal `--setup-default` mode returns one literal default path
only after the native source confirms first use. Saved/unavailable results exit
75 with a plain explanation. No additional path argument, storage-root override,
shell evaluation or saved-path forwarding into privileged code is accepted.
Native and adapter tests cover default-only admission, saved/unavailable refusal,
unchanged evidence and root mismatch. Inert boundary tests verify early script
refusal; actual Windows/Mint ordinary-account fixtures must prove it with the
installed native source, preserved work, and no alternate/default clone. The
Linux manual-workflow fixture records any unexpected sudo attempt without running
privileged work. Installer/profile processes are not killed to enforce deadlines.

These checkpoints do not make preference reads atomic with a later clone. A
reviewed saved-location snapshot, destination identity and change checks, actor-
appropriate admission, and connected in-place follow-up remain required before
Save is exposed. Unsupported saved-location setup deliberately stays unavailable.

## Identity and requirement policy

Extend read-only observations only as needed to show bounded repository/worktree
identity and remote evidence. Keep fork remotes, credentials and configuration
bytes intact. A common Git directory can identify related worktrees; it does not
make independent clones interchangeable. An unfamiliar origin alone is not
permission to change it or evidence that the folder is the wrong project.

Do not infer requiredness from a saved location. Keep existing configured-project
requirements until their explicit optional/required classification is implemented
and tested. Missing optional projects must become information; an explicit course
requirement still needs its own truthful finding. Project availability must not
be presented as broken Python, Node or editor functionality.

A required project that is confirmed absent needs a separate, fully scoped
clone/setup review. Selecting or saving a location does not approve that work.

## Native setup-location review foundation

`store::native::setup::review` captures a read-only planning context for project
IDs from trusted setup configuration. The IDs are bounded and matched exactly,
including case. An explicit saved binding wins; only an unbound ID uses the
selected workspace plus its configured ID. An unreadable source never selects a
default. No caller paths, account roots, CLI or IPC token are accepted.

The context retains the current account roots, saved record generation, profile
and preference-source anchor, workspace and project folder handles. Each missing
project leaf instead retains its accessible existing parent. Rechecking rejects
a changed source, replaced folder or source anchor, a newly occupied destination,
or an unavailable folder. Existing plain directories are layout observations,
not proof of a valid Git project. Unrelated directory contents are not scanned.
Review, recheck and cancellation create, clone, modify and repair nothing.

The workspace and project parents must already exist. Missing parents or a
disconnected location are incomplete checks, not empty destinations. First-use
workspace creation still needs its own reviewed creation boundary. Windows
handles retain the existing no-delete sharing rule; Unix checks detect replacement
at observation time, but cannot prevent a later rename.

This SDK foundation is not connected to a modifying consumer and is not user
approval, a Save ticket, an operation permit or an atomic filesystem snapshot.
In particular, observing an absent destination does not authorize a later plain
`git clone` into it. The future executor must bind explicit user approval and its
configuration to this context, retain native safety/journal/privilege gates, and
use destination-safe creation and fresh checks at the write boundary. Duplicate
bindings, project identity and first-use creation still need execution policy.
The legacy refusal path remains active and Save stays unavailable.

Native tests cover exact binding selection, unchanged student/Git/reference bytes,
newly occupied leaves, changed revision and identical-byte record replacement,
invalid/unavailable sources, changed account roots, missing parents/workspace,
configuration bounds, privileged public-call refusal, Unix replacement/link/access
cases and Windows retained-handle sharing. They establish SDK observation behavior;
they do not establish an approved saved-location setup workflow or owner UAT.

## Default-only GUI review binding

The existing Install, Repair and Update review now requests a retained native
source context before showing confirmation. It displays that context's default
workspace. The main-window API accepts only the operation, not a caller path,
account root, configuration source or privilege override. Saved/unavailable
references still refuse the legacy setup path rather than falling back.

An opaque one-use ID resolves the native context for that exact operation.
Preparing a new review replaces the old context; cancellation drops only its
matching ID. A stale cancellation cannot discard a newer review. Missing,
superseded, replayed or wrong-operation IDs cannot start a change. Navigating away
from a native review discards it; a late preparation response is discarded too.
Validation needs no setup review and cannot consume one as execution authority.
The shared application busy guard prevents preparing a new context during work.

The native runner consumes the context, checks its current account roots,
confirmed-default source and retained profile/source-anchor identities before
journaling or requesting privileges, and rechecks the same context after system
work immediately before the profile phase. A refusal before work remains
not-started. If package work already occurred, a later refusal preserves its
journal and real outcome; it does not claim that the whole operation never ran.
Original native admission, recovery, package, trust and authorization gates apply.

This connects reference-source review for the current default-only GUI path. It
does not authorize saved-location setup, execute frozen project configuration or
pin all project destinations. The default workspace may be absent at review because the
original full setup creates it under its existing approval. Safe reviewed
creation, destination races/duplicate clones and the approved saved-location
modifying consumer remain separate required work. A source-context ID is not a
native execution permit. The full SDK destination review remains read-only, and
Save remains unavailable.

## Project configuration bound to the GUI review

The default-only GUI context now also retains the exact bytes and decoded project
list from its existing fixed configuration sources. Windows uses
`C:\ProgramData\SkyviewRobotics\repositories.csv`, with the bundled
`chocolatey/tools/repositories.csv` as first-use fallback. Mint uses
`/etc/skyview-robotics/student-dev/repositories.csv`, with bundled
`linux/repositories.csv` as fallback. Only confirmed primary absence permits that
fallback. An unreadable, linked, non-file, malformed, oversized or changing primary
is unavailable; it never turns into an empty list or selects the fallback.

Native decoding preserves the current platform schemas: Windows `Name,Url,Folder`
and Linux `name,url,branch,enabled`. Files are at most 64 KiB and 256 data rows.
Configured IDs are bounded and exact; duplicate IDs and unsupported/malformed
active rows stop review. Linux activation values and Windows Folder/Name precedence
remain as before. No project binding is inferred from a URL. Windows quoted commas
and escaped quotes are data, never commands. Quoted Linux rows remain unavailable
because the existing Bash profile reader cannot interpret general CSV correctly;
the future frozen native executor must replace that reader before supporting them.
URL/branch values stay literal data; existing platform-specific URL-prefix matching
is retained. Decoding does not certify Git branch validity, remote identity or
credentials. No optional/required classification is added by this decoder.

The native context rechecks configuration alongside its reference source at the
existing preflight/journal and system-to-profile boundaries. A changed current
list, including a byte change with the same project count, requires fresh review.
An identical bundled-to-installed copy is permitted for first-use setup. This is
content binding, not the stronger generation identity of saved user references;
an identical configuration-file replacement supplies the same frozen data. Stable
bounded reads check file and parent identity while reading, and snapshots create
or modify nothing. They do not attest machine ownership, package trust or approval.

The review shows its captured project count as setup scope; it is not readiness
or project-identity evidence. No URL, credential, configuration path or new
execution token is sent by the browser. The debug backend root uses native parent
components rather than `..`, preserving the literal-path boundary.

The GUI now sends its retained decoded list directly to the ordinary-user profile
worker through standard input. The bounded schema-1 message contains only project
IDs, URLs and branches (at most 256 projects and 256 KiB). It contains no workspace,
path, executable, authority or new approval token. The fixed worker flag selects
this data source; existing account, coordination and default-reference checks still
run before parsing or writes. Both workers validate the entire message before
making profile changes. They do not reopen repositories.csv in this mode. No
snapshot file is written.

Standalone legacy file mode still reads its mutable configuration. Its Linux
reader now removes only a trailing carriage return, preserving literal `r` in
names, URLs, branches and activation values. Git clone receives closed standard
input so Git or a hook cannot consume subsequent project records. Quoted Linux
CSV remains unsupported by the native review while that legacy reader remains.

After a successful profile stage, the GUI rechecks the retained source context.
If it changed, SDE still collects fresh validation but cannot report the operation
as successfully validated against that newer context. Completed package/profile
work remains recorded; it is not described as never started or rolled back.

Frozen input closes the GUI configuration reread gap. It does not make path-based
clone safe, pin destinations or authorize saved-location setup. Destination-safe
creation and change checks remain required. Independent scripts must honor the
same destination contract or remain unavailable for saved locations. Save remains
unavailable. Normal operation authority, signing and acceptance gates remain
required.

## Conflicting project destinations

The read-only native setup review now checks all requested project destinations
together. It refuses two IDs that resolve to the same existing native folder,
two missing leaves with the same parent and name, or one project destination
inside another project's existing folder. Parent folder identities, not string
prefixes or Git metadata, establish nesting. Related worktrees and separate clones
at distinct, non-nested locations stay distinct, even when their Git metadata
refers to a common location. A folder named `Course-other` is not inside `Course`.

Existing folders are compared by native file identity. Missing Windows names are
compared using the operating system's ordinal case-insensitive comparison,
including Unicode. The review conservatively refuses those name aliases even
when a Windows directory opts into case sensitivity. Linux missing names remain
case-sensitive. Configured IDs and saved binding lookup remain exact on both
platforms; name comparison never changes or merges bindings.

The review retains and rechecks ancestor folder handles, sharing common parent
observations with at most 512 additional handles across the whole layout.
Unavailable ancestors or an exceeded bound keep the review unavailable. A
replaced intermediate ancestor invalidates the review even if a project leaf
was moved back and still has its original native identity. Windows handles keep
the existing no-delete sharing policy. Unix checks still cannot lock a namespace
against a later rename. No ownership, permission, trust or Git-policy repair is
attempted.

A conflict refuses setup review without changing saved choices, folders, dirty
work, Git metadata or remotes. This review check creates and clones nothing and
does not decide course identity or project requiredness. The GUI remains confirmed-default-only; application actor
integration is unfinished. Private staging and publication are described below;
first-use workspace creation and every modifying consumer still need their
accepted integration. Save stays unavailable; a successful review is not user
approval or an execution permit.

## Native private project staging

The separate native [staging module](../coordination/src/project_references/store/native/setup/staging.rs)
prepares temporary files without creating or replacing the final project folder.
Its public factory consumes a native setup review and an exact configured project
ID. It accepts no caller path, account root, URL, command or serialized permission.
It requires an ordinary account and freshly checks the current reference and
whole reviewed layout. An unknown ID, existing destination, changed choice or
unavailable parent refuses preparation.

Preparation creates only a random `.sde-project-stage-<UUID>` sibling container
and an empty `payload` directory inside it. Both use private account permissions:
mode 0700 on Linux, the existing protected current-account ACL on Windows. Creation
is exclusive; an existing file, directory or link is never reused or repaired.
Linux uses mkdirat/openat against retained directory handles, with no-follow
opening, so a changed parent pathname cannot redirect creation. Windows retains
the reviewed ancestor chain without delete sharing and uses exclusive directory
creation with the private ACL. Folder identities and private permissions are
checked after creation and on every recheck, together with the unchanged source
and still-absent final destination.

The retained object is native-only, non-cloneable and non-serializable. Dropping it
closes handles but keeps temporary data. Failures neither delete partial files
nor restore an old preference record; an error after creation carries the intended
staging path for diagnosis. Namespace changes can make that path unavailable, so
it is never a cleanup or recreate instruction. A future caller must preserve
these diagnostics in its operation/report flow. No recursive cleanup, retry,
permission repair or automatic rollback exists in preparation; Git execution and
publication are isolated in the separate frozen-input interface described below.

This is a filesystem preparation prerequisite, not an operation or clone permit.
It is not called by the GUI or legacy scripts. The future application consumer
must bind explicit full-scope approval and hold normal coordination/safety/journal
guards. The separate backend below pairs frozen configuration with handle-bound
Git work and no-overwrite publication. A diagnostic payload path cannot be passed
to a plain path-based clone and treated as safe. Unix handles still do not lock
the namespace against later rename; this does not promise an atomic snapshot.
Missing workspace/parent creation and saved-location actor integration remain
unfinished. Save stays unavailable.

## Frozen-input clone and no-overwrite publication

The native [execution module](../coordination/src/project_references/store/native/setup/staging/execution.rs)
consumes private staging plus the retained configuration snapshot. It rechecks
the complete exact ID order, source bytes, location/reference generation, private
folders and absent final leaf before Git, after clone/root verification and before
publication. An unknown or changed context keeps the new data unpublished. A
nonempty payload is refused rather than reused as a retry destination.

The public entry requires an ordinary account and accepts no caller URL, branch,
executable or path. It resolves Git from absolute ordinary-user PATH entries,
preserving nondefault installations. Fixed clone arguments use only the frozen
URL/branch and `.`; no shell is invoked. Ambient Git repository/config-injection
variables are removed while the existing global/system configuration choices are
preserved. SDK code does not edit those preferences or waive safe.directory.
User-configured Git helpers remain ordinary Git behavior, not a filesystem sandbox
or permission for package changes.

Linux binds the child working directory with fchdir on the retained payload
handle; a replaced pathname cannot redirect the command. Windows keeps the native
ancestor/payload pins through child launch and wait. Both output pipes are drained
with bounded capture, stdin is closed, and the child is waited without a package
worker timeout or kill. Raw Git output, which can contain remote credentials, is
not emitted. A failed exit, incomplete capture or unverified fresh Git root refuses
publication. An unconfirmed child completion has its own failure reason and must
remain uncertain in the caller's journal; it is never global not-started evidence.

Publication never replaces an existing file, folder or link. Linux uses
renameat2/RENAME_NOREPLACE between retained source-container and destination-parent
handles, without a path-based fallback. Windows uses
[FILE_RENAME_INFORMATION](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntifs/ns-ntifs-_file_rename_information)
with ReplaceIfExists false and a retained parent directory handle through the
user-mode [NtSetInformationFile](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntifs/nf-ntifs-ntsetinformationfile)
entry point on a synchronous handle. Its buffer includes the full native structure
plus UTF-16 name storage, including for a one-character destination. The earlier
Win32 relative-rename call was rejected with error 87 in native CI; there is no
pathname-based fallback, replacement permission or relaxed identity check.
The Windows access transition retains an independent handle to the original
payload, verifies any newly opened handle against that identity, and obtains a
normal no-delete pin on the final object before confirming it. There are no
additional path-based writes during that transition.

Once publication is attempted, any syscall or postcondition failure is unconfirmed.
There is no retry, rollback or deletion of a competing target or newer reference.
A success advances only the published project's expected native identity in the
retained review. Other projects and the original configuration/reference remain
bound, allowing the next project in the same scope to be checked without a generic
rebind-from-path API. This is known filesystem publication, not project/course
identity, tool readiness, durable working-tree contents after power loss, completion
of package work or owner UAT. Normal fresh validation remains mandatory.

SDE performs no recursive cleanup. Git may clean its own newly created files on
failure; any remaining staging data is retained. Empty staging containers are also
kept, and diagnostic paths do not authorize cleanup or reconstruction. Existing
project data, remotes, references and personal settings are not rewritten.

Configured setup scope remains at most 256 IDs, matching the existing decoder;
the saved-reference format still allows at most 64 explicit bindings. Extra
configured projects use the selected workspace, not truncated bindings. Ancestor
handle limits and exact/case-sensitive ID lookup remain required.

The backend capability itself grants no operation, elevation, Save or maintenance
authority. Its GUI saved-reference consumer is connected below, with explicit
full-scope approval and native safety/lease/journal guards. Publication alone
cannot complete an operation or clear an unknown incident. Native first-use
workspace/parent creation remains unfinished; legacy first-use/default behavior
retains its existing guards. Direct legacy consumers continue to refuse saved
locations. Save stays unavailable until all consumer and inspection/follow-up
requirements are complete. Signing, exact-candidate owner UAT and promotion remain
separate approvals. ISO reuse is not part of this change.

## Saved-reference GUI operation integration

The existing one-use, main-window setup ticket now distinguishes a confirmed
unsaved legacy context from an existing saved native location review. Frozen
configuration is captured before preparation, and the saved review must match the
observed reference fingerprint. An unavailable, changed or unreadable source
cannot select the legacy default route. Retain the native folder/ancestor handles
and frozen configuration through confirmation, system work, profile and projects.
No workspace, URL, branch or executable argument is accepted from the browser.
The ticket's project destinations and existing/missing states are display data
for approval; they are not mutation permits or course-identity evidence.

The approval summary names each saved project destination, including explicit
bindings outside the workspace. Existing folders are kept and their readiness is
checked afterward; only missing configured projects are eligible for the frozen
clone/publication path. Normal full Install/Repair/Update scope, separate install
confirmation, safety checks, Busy guard, user journal, privilege prompts and all
prior consent boundaries remain intact. A location review does not turn this
into a selective project/package repair.

After system work, recheck the same reference/configuration. The ordinary profile
script uses a fixed `--profile-only` / `-ProfileOnly` mode for saved locations.
It configures required editor extensions and the existing Windows filename-
visibility exception, while preserving personal settings. It does not inspect,
create or clone a workspace/project, read a project list, receive selected paths
or request elevation. Its existing operation coordination and normal-account
guard remain mandatory. The GUI supplies empty stdin in this mode; frozen project
input remains private to the native caller, avoiding a second project writer or
an unread input pipe. Direct no-argument and frozen-input profile modes retain
their existing default-only guards and behavior.

The GUI then consumes its saved native review in the ordinary project phase.
Acquire the existing operation lease, refuse a retained machine interruption,
and apply fresh native activity/package-health policy before each project and
at final verification. Unknown or active activity and incomplete package health
block; unknown health alone follows the existing warning/allow policy. Recheck
reference/configuration and the whole layout at each boundary. Skip existing
folders without modifying or certifying them; prepare/clone/publish missing
projects in frozen order and carry forward only each actual published object.
Never fall back to path-based script clone after a native error.

The caller retains its user operation journal. Failure after system/profile work
cannot become whole-operation not-started. An unconfirmed Git wait retains its
operation lease until process exit, with no UI unlock or automatic retry; the
user journal remains interrupted. Known child exit or publication is still not
whole-operation completion. Run normal fresh validation afterward, and never
certify an old operation against changed scope. Retain failures, temporary data,
newer references and useful logs; no rollback, cleanup or repair inference.

Regression coverage pairs real native private-source/multiple-project clone
fixtures with actual Windows and host/Mint ordinary-user settings-only workers.
Existing dirty data, explicit bindings, no default clone, source change and safety
refusal remain required. New frontend cases verify the approval destinations and
preserved-folder uncertainty; all original assertion fingerprints and registered
cases remain intact. Local account-bound fixtures remain refused by this managed
workspace's foreign-owned ancestors; authoritative native CI is required.

This does not enable Save, add a standalone CLI path, complete missing-parent
creation or establish project/course identity. The next owner-facing milestone
remains existing folders -> review -> explicit Save -> automatic checks in place
-> Open -> retained choice after restart. Inspection/Save UI, remaining accepted
consumer/first-use/identity acceptance, exact-head/main validation, human signing
and an authenticated candidate still block owner UAT. Promotion requires separate
authorization. No version or ISO reuse change is included.

## Existing-folder inspection, explicit Save and follow-up

The Project locations card now connects the accepted existing-folder flow:
review the current native choice, edit literal folder paths, inspect the proposed
selection, explicitly Save its native review ID, automatically recheck, Open the
saved workspace, and reread that same source after reopening. A workspace-only
choice is valid when no projects are configured; do not invent a required project
or a failure to make a demonstration work. Configured project IDs come from the
frozen native catalog. Keep inactive saved bindings as data and preserve them
without new requiredness/access findings when unchanged. New or changed explicit
folder choices must be inspected; a saved path is never proof of course identity.

`setup::selection::Choice` binds the existing strict record format, exact next
revision, native private-store review, frozen configuration, selected directory
identities and their ancestor handles. Inspection and Cancel create nothing.
Save consumes that object and writes only the reference through the existing
private atomic CAS/Save gate, including confirmed first-use record storage.
It does not create the selected workspace/project folders, copy a repository,
change Git/editor settings, run course code or authorize a modifying operation.
Missing/unreadable selected folders and changed contexts require fresh review;
no old default, ACL repair or automatic retry is inferred.

The ordinary main-window commands are `inspect_project_locations`,
`review_project_locations`, `discard_project_locations` and
`save_project_locations`. Candidate paths are bounded data for inspection only;
Save accepts just a retained opaque review ID. Real generated Tauri permissions
and strict input decoding are tested. Failed/newer inspections replace old
reviews, Cancel discards only its matching ID, and stale Save IDs cannot consume
a newer pending review. The shared native Busy guard prevents overlapping GUI
operations. A same-window read queue schedules observations; writes never enter
that queue. Saving invalidates any old setup approval without granting a new one.

Working-folder checks reuse the existing fixed read-only Git verifier with normal
global/system trust, six-second inner query and bounded output. The Windows
[fixed wrapper](../windows/chocolatey/tools/Inspect-SkyviewProjectLocation.ps1)
uses UTF-8 for Unicode paths; the existing Linux helper retains its JSON mode.
Compare reported roots with held native directory identity, not string spelling
or a common Git directory. Keep Git-root evidence distinct from course identity.
These diagnostic bounds never apply to package/install workers.

After a commit, automatically reread the native source and run the applicable
working-folder checks even if the card closes while Save is completing. Verify
source/configuration/folder consistency before returning complete results. A
late source/folder/configuration change cannot become an unchanged-write error:
retain committed/observation-unavailable/durability-uncertain distinctions and
never roll back or repeat Save automatically. An existing folder whose Git check
is unavailable remains unverified; do not turn that into missing software or an
install/repair instruction. The app separately refreshes normal validation so
its previous readiness observation cannot certify the changed context.

Keep failed collection or Save in the same card with current-choice recheck,
access review and support actions. Show earlier paths as last observed when a
new read fails. Reject late local results after cancellation/navigation or a
newer inspection. Duplicate Save clicks submit once. Native Open resolves and
rechecks the current authoritative saved reference through the fixed OS handler;
no browser-selected opener or command is accepted.

Consumer gate before exposing this route: native reader/private-store CAS,
validators and read-only Open were already connected; #211 connected saved GUI
full-operation work and its retained native project phase, with full exact-main
[48925183673](https://github.com/stormbots/Tactics-Strategy-Dev-Environments/actions/runs/48925183673)
green. Unsupported direct legacy actions still refuse saved/unavailable references
before writes, and scheduled machine work gains no user-project authority. All
normal approval, safety, journal, privilege, preservation and required filename-
visibility behavior remains. The existing guarded default/first-use provisioning
path remains separate; no missing selected folder is silently created by Save.

Regression evidence pairs the candidate/explicit-Save native cases, stale/native
IPC gates, actual Windows/Mint fixed inspectors, frontend state/cancellation/
failure cases and responsive browser accessibility. Every original assertion and
case registration remains intact. Authoritative full native/trust/acceptance and
exact-main checks still must pass on the final commit. The focused owner runbook
is [PROJECT-LOCATION-SAVE-UAT.md](PROJECT-LOCATION-SAVE-UAT.md); signing and an
exact authenticated candidate are prerequisites, owner UAT has not run, and
release promotion remains separately authorized. Keep #161 open for its remaining
accepted evidence; do not equate this flow to whole-release completion.

## Native boundaries and operation snapshots

Add only narrow, main-window commands for inspection and explicit user-reference
Save. Register and test their arguments/permissions and use the existing
[read sequence](../installer/src/nativeReadQueue.ts) for serialized observations.
A queue ticket, saved revision or inspection fingerprint is never a native
execution permit. Read/Save must use the ordinary account, without elevation.

Open workspace must resolve the current reference and open a freshly verified
folder with the existing fixed operating-system handler. Paths remain literal
data, with no shell evaluation or project-supplied executable. Keep editor
selection and project-location identities separate.

Before operation approval, include the reviewed workspace/project reference in
its context. Invalidate an old review when a selection changes. Native execution
must freeze and recheck that context at the appropriate boundary, including
before the profile phase writes or clones. A changed record or replaced directory
must stop the affected work safely; do not read a new path silently after approval.
Retain normal journals, permission prompts and fresh native safety checks.

Keep selected paths out of privileged command/script sources. Machine package
work must not obtain authority over a user-selected project folder. The profile
phase remains ordinary-user work. Legacy setup must either honor the same safe
reference contract or refuse the affected project step with useful guidance;
it cannot ignore a saved choice and clone at the old default. Audit every entry
point rather than updating only the GUI.

Provisioning must preserve existing work, Git metadata, branches and settings.
Check each intended destination immediately before a separately approved clone;
an existing or changed destination is not permission to overwrite it. Scheduled
machine maintenance gains no user-project or location-selection authority.

## Implementation order and completion evidence

1. **Reference contract and readers.** Implement bounded state parsing,
   unavailable/default distinctions and shared consumers. Add no Save UI while
   another consumer can still silently use the old default.
2. **Inspection and explicit Save.** Connect normal-user review, native argument
   checks, atomic persistence, revision conflicts, cancellation and in-place
   permitted follow-up. Preserve unavailable evidence after failed collection.
3. **Open and operation integration.** Bind Open and reviewed normal-user profile
   work to the same reference. Verify changed-selection and destination races;
   remove default-clone fallbacks. Keep unsupported legacy actions unavailable.
4. **Project identity and requirement findings.** Cover forks, multiple clones,
   worktrees, explicit course requirements and optional projects without changing
   tool readiness from unrelated project availability.

These are verifiable engineering increments, not permission to publish an
incomplete workflow as finished. Keep #161 open until all accepted criteria and
exact-candidate owner UAT are satisfied.

Required tests include absent/default/saved/malformed records; missing and denied
access; disconnected drives; changed records and folder identity; spaces and
supported Unicode paths; worktrees, forks and multiple clones; no project byte or
remote changes on review/Save/Cancel; failed write and failed follow-up; concurrent
Save and stale results; native argument/window restrictions; and actual Windows/
Mint standard-user validation, Open and approved setup using the saved location.
Show no duplicate clone or overwrite at the previous default.

Implementation retains full Windows/Mint, trust, integrity, acceptance and exact-
main gates. Human signing, authenticated exact-candidate owner UAT and separately
authorized promotion remain required. The Windows filename-extension exception
in the [preservation audit](MAINTENANCE-RESTORATION-SCOPE.md#windows-file-name-visibility-exception)
also remains in force. This reference itself needs only lightweight documentation
checks; it starts no new native or release validation.
