# Mint CI timing review and input-reuse proposal

Status: measured on 2026-12-11 (Pacific). **Proposal only; no ISO reuse is approved
or implemented.** This study is separate from the #161 feature batch. It changes
no workflow, validation scope, signing authority or release gate.

## Recommendation

Keep the current authenticated mirror download for now. If the owner approves a
reuse pilot, use one isolated, content-addressed input artifact/blob containing
the exact pinned raw ISO and its signed checksum pair. Do not put a roughly 3 GB
ISO into the shared dependency cache without resolving capacity and measuring
restore time first. Reverify all inputs and execute real Mint on every required
run. Use naturally required runs for the pilot, not benchmark-only native runs.

Clean ISO download is meaningful but is not the only bottleneck. After the mirror
fix, two clean downloads took 76 and 114 seconds. Warm restore/decompression has
not been measured; it could erase those savings. Extraction/import and compilation
remain, and Windows was the slower parallel native branch in every clean sample.
Input reuse alone therefore has no demonstrated reduction in release wall time.

## Sources and method

Five completed Linux native job attempts were sampled, including three successes
and two failures. Data comes from GitHub's run-attempt jobs API (including step
start/end times) and the original timestamped job logs. The in-progress #207 run
was excluded from completed timing statistics. No new native run was launched to
collect this study.

- **A — clean, original mirror:** [main #205, 48718954043](https://github.com/stormbots/Tactics-Strategy-Dev-Environments/actions/runs/48718954043/job/149763322458).
- **B — ISO timeout plus mirror failover:** [#206, 48724215139 attempt 1](https://github.com/stormbots/Tactics-Strategy-Dev-Environments/actions/runs/48724215139/job/149780331250).
- **C — metadata connection retries exhausted:** [same source, attempt 2](https://github.com/stormbots/Tactics-Strategy-Dev-Environments/actions/runs/48724215139/job/149798304099).
- **D — clean, corrected transport:** [#206, 48809904252](https://github.com/stormbots/Tactics-Strategy-Dev-Environments/actions/runs/48809904252/job/150074602399).
- **E — clean, corrected transport:** [main #206, 48816954747](https://github.com/stormbots/Tactics-Strategy-Dev-Environments/actions/runs/48816954747/job/150100871539).

Queue is job `created_at` to `started_at`; it excludes time waiting for prerequisite
common checks. Runner setup sums the six steps for job initialization, checkout,
Node, Rust, Rust cache and Linux build dependencies. Other host work includes
coordination setup, packaging, application build/tests and host recovery probes.
The Mint step also compiles fixture binaries before fetching media. These phases
must not be misreported as ISO download or queue time.

API durations have one-second resolution. Media durations are observed log
intervals rounded below. Signature, hash and Mint-execution values marked `~` are
**envelopes**, not independently instrumented command durations: signature includes
key import/fingerprint and shell handoff; hash runs from final transfer progress
to checksum success; Mint runs from prepared-image OS-release output to the native
success marker, including container launch/handoff. Exact command starts, CPU time,
VM provisioning before GitHub's timestamps and billing minutes are not logged here.

## Job breakdown

Durations use minutes:seconds, except queue seconds. Queue is outside job total.

| Case | Result | Queue | Runner setup | Other host work before Mint | Linux job total |
| --- | --- | --- | --- | --- | --- |
| A | Clean success | 4s | 1:32 | 2:35 | 14:04 |
| B | ISO timeout/failover failure | 4s | 1:36 | 6:38 | 30:59 |
| C | Metadata retry failure | 3s | 1:00 | 2:23 | 6:15 |
| D | Clean success | 3s | 1:23 | 2:59 | 10:29 |
| E | Clean success | 3s | 1:09 | 6:43 | 16:15 |

## Mint phase breakdown

`Not reached` is not zero or success. Processing includes extraction-tool setup,
ISO/squashfs extraction and Docker image import; their internal costs are not fully
separated. Unlisted job tail time includes artifact/cache post-steps and teardown.

| Case | Fixture compile/pre-media | Metadata fetch | ISO transfer | Signature envelope | Hash envelope | Extract/import processing | Mint execution envelope |
| --- | --- | --- | --- | --- | --- | --- | --- |
| A | 1:44 | 1.6s | 5:46 | ~0.10s | ~1.9s | 1:53 | ~22s |
| B | 2:13 | 15.6s | 20:00, two failed 10:00 transfers | ~0.14s | Not reached | Not reached | Not reached |
| C | 1:47 | 1:03, three failed connections plus backoff | Not reached | Not reached | Not reached | Not reached | Not reached |
| D | 1:48 | 0.45s | 1:54 | ~0.13s | ~1.9s | 1:57 | ~22s |
| E | 2:17 | 0.40s | 1:16 | ~0.02s | ~1.9s | 3:53 | ~26s |

A, D and E have no observed transport retry/failover. B transferred partial data
from the primary and then the fallback, failing both; C retried metadata on the
same host before ISO transfer. There is no successful-failover sample in this
set. The corrected and original mirror samples have different source/build/cache
states, so these observations do not isolate a causal mirror speedup.

On successful runs, ISO transfer was approximately 8–41% of Linux job duration;
for the corrected transport alone it was 8–18%. It was 16–59% of the combined Mint
step, or 16–31% after the fix. The failed ISO transfers cost 20 Linux runner-minutes
without reaching Mint. These are elapsed runner durations, not billed minutes or
claimed dollar savings.

Windows native took 23:47 (A), 24:15 (D), and 35:26 (E), compared with Linux 14:04,
10:29 and 16:15. Improving ISO transfer would save Linux runner time and reduce one
source of failures, but does not shorten those observed parallel critical paths.

For example, D's raw log boundaries (UTC) are:

```text
15:20:11.936889  first metadata curl progress header
15:20:12.381038  final signature-file transfer progress
15:20:12.510137  Good signature, exact pinned signer
15:20:12.515116  ISO curl progress header
15:22:06.215341  ISO transfer complete
15:22:08.141819  exact pinned ISO hash OK
15:24:05.131168  prepared Mint image OS-release output complete
15:24:26.990858  SDE_NATIVE_MINT_UPGRADE_OK
```

## Storage and reuse tradeoffs

The repository cache-usage API reported **19 entries / 8,803,127,371 bytes** at
capture. The ISO is **3,033,710,592 bytes**, about 2.83 GiB. Adding its raw size would
bring the combined total to about **11.84 GB before cache compression**. Actual
cache compression, configured repository limit and billing/budget state were not
measured. The ISO's squashfs data is already compressed, so substantial additional
compression must not be assumed.

[GitHub's current cache documentation](https://docs.github.com/en/actions/using-workflows/caching-dependencies-to-speed-up-workflows)
states a default 10 GB repository limit, configurable additional storage, eviction
under storage pressure, and expiry after seven days without access. Additional
storage can be billed. It also describes read-only cache access and warns that
cache contents are not signed or verified. Do not increase storage budgets,
remove useful Rust caches or grant PR cache-write access as part of this proposal.

A shared Actions ISO cache is simpler, but could evict compilation caches and
increase total build time. An isolated artifact/blob avoids that competition but
adds storage/retention cost, access/lookup logic and another transport dependency.
Neither has measured restore cost here. That is why permanent reuse is not yet
recommended as an automatic workflow change.

## Proposed reuse contract, subject to owner approval

1. Store only the exact raw ISO and matching `sha256sum.txt` / detached signature.
   Use a versioned key containing platform, Mint version/edition, full ISO hash and
   pinned signer fingerprint. No prefix restore, alternate version or prebuilt
   Docker/squashfs image substitutes for those inputs.
2. Seed one immutable input from a trusted main run only after authentication and
   the required real Mint fixture pass. A future implementation must use explicit
   read-only access for PR consumers where supported; branch/cache scope is not
   cryptographic trust. Cache no credentials, keyrings or package-worker outputs.
3. On **every required run**, treat restored bytes as untrusted. Validate the
   bounded file set and regular-file layout, load the signing key from the current
   reviewed repository into a fresh keyring, require fingerprint
   `27DEB15644C6B3CF3BD7D291300F846BA25BAE09`, verify the signed checksum file, require
   the exact entry for `linuxmint-22.3-xfce-64bit.iso` with hash
   `45a835b5dddaf40e84d776549e0b19b3fbd49673b6cc6434ebddbfcd217df776`, and hash the
   entire restored ISO. A cache-hit flag is never evidence of authenticity.
4. A **miss, eviction, expired input or unavailable storage service** falls back to
   the existing bounded, fixed official mirror download and all the same checks.
   Only a verified complete input is eligible for saving; partial data is not.
5. A **signature, signer, signed-entry or ISO-hash failure** stops the required job
   before extraction, with diagnostics. Do not mask it by silently redownloading,
   promote the bad entry, execute it or weaken acceptance. Retire a poisoned entry
   through explicit diagnosis before a later run. A save failure may affect only
   the optimization after required checks passed, never skip verification.
6. Rebuild/extract the actual Mint environment and run all existing native,
   preservation, tamper/upgrade and acceptance checks on **every run**, including
   hits. Retain protected merge, exact-main checks, human signing, exact-candidate
   owner UAT and separate promotion approval. Cached media grants none of them.

If approved, measure lookup/restore/decompression, per-run signature/hash,
extraction/import, real Mint execution, cache hit/miss/failure, storage and total
parallel elapsed time on naturally required runs. Compare warm restore against
76–114 seconds of current clean download, not against the old failed transfers.
Keep reuse only if net time/reliability benefit outweighs storage and maintenance
cost. No warm restore measurements, paid-storage authorization or reuse approval
exist at this checkpoint.
