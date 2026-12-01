//! Explicit per-account preference writes only. Not a GUI command or execution
//! permit. Future callers must separately inspect the reviewed project folders.
use super::*;
use std::{io::Write, path::PathBuf};

const GATE: &str = "save.gate";

/// Native-owned context. Deliberately neither deserializable nor clonable.
/// Holding it grants no authority over a project, package or interruption.
#[derive(Debug)]
pub struct Review {
    directory: PathBuf,
    directory_identity: String,
    fingerprint: Option<String>,
    next_revision: u64,
}

impl Review {
    /// Version for the native caller's proposed record; not a permission token.
    pub fn next_revision(&self) -> u64 {
        self.next_revision
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum SaveError {
    NormalUserRequired,
    Storage,
    InvalidRecord,
    Conflict,
    RevisionExhausted,
    Busy,
    Write,
}

#[derive(Debug)]
pub enum SaveOutcome {
    /// Preference committed and read back. Not project readiness or completion.
    Committed(Snapshot),
    /// Rename succeeded, but follow-up observation is unavailable or different.
    CommittedButObservationUnavailable,
    /// Rename succeeded, but the directory durability check failed. Do not undo
    /// or retry automatically; inspect the current record before another review.
    CommitDurabilityUncertain,
}

/// Capture an existing private store, without creating a gate or any file.
/// A missing/invalid directory or record cannot be turned into an empty review.
pub fn review(directory: &Path) -> Result<Review, SaveError> {
    require_normal_user()?;
    review_existing(directory)
}

fn require_normal_user() -> Result<(), SaveError> {
    if platform::ordinary_user() {
        Ok(())
    } else {
        Err(SaveError::NormalUserRequired)
    }
}

pub(super) fn review_existing(directory: &Path) -> Result<Review, SaveError> {
    let before = directory_identity(directory).map_err(|_| SaveError::Storage)?;
    let observation = read_existing(directory).map_err(|_| SaveError::Storage)?;
    if before != directory_identity(directory).map_err(|_| SaveError::Storage)? {
        return Err(SaveError::Conflict);
    }
    let (fingerprint, next_revision) = match observation {
        Observation::Absent => (None, 1),
        Observation::Saved(snapshot) => {
            let next = snapshot
                .references
                .revision()
                .checked_add(1)
                .ok_or(SaveError::RevisionExhausted)?;
            if next > super::super::MAX_REVISION {
                return Err(SaveError::RevisionExhausted);
            }
            (Some(snapshot.fingerprint), next)
        }
        Observation::Unavailable(_) => return Err(SaveError::Storage),
    };
    Ok(Review {
        directory: directory.to_path_buf(),
        directory_identity: before,
        fingerprint,
        next_revision,
    })
}

fn unchanged(review: &Review) -> Result<(), SaveError> {
    if directory_identity(&review.directory).map_err(|_| SaveError::Storage)?
        != review.directory_identity
    {
        return Err(SaveError::Conflict);
    }
    match (
        read_existing(&review.directory).map_err(|reason| {
            if reason == Unavailable::Changed {
                SaveError::Conflict
            } else {
                SaveError::Storage
            }
        })?,
        &review.fingerprint,
    ) {
        (Observation::Absent, None) => Ok(()),
        (Observation::Saved(snapshot), Some(expected)) if &snapshot.fingerprint == expected => {
            Ok(())
        }
        _ => Err(SaveError::Conflict),
    }
}

/// Consume a fresh native review after the user's explicit Save decision. Only
/// the private record changes; provisioning the directory is a separate step.
/// All SDE writers must use this same gate. This is not an atomic CAS against
/// arbitrary external programs that ignore the gate and edit user-owned files.
pub fn save(review: Review, bytes: &[u8]) -> Result<SaveOutcome, SaveError> {
    require_normal_user()?;
    save_existing(review, bytes)
}

fn acquire(directory: &Path) -> Result<File, SaveError> {
    let path = directory.join(GATE);
    let file = match platform::open_gate(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            match platform::create_private(&path) {
                Ok(file) => file,
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    platform::open_gate(&path).map_err(gate_error)?
                }
                Err(error) => return Err(gate_error(error)),
            }
        }
        Err(error) => return Err(gate_error(error)),
    };
    platform::private(&file).map_err(|_| SaveError::Storage)?;
    if !file.metadata().map_err(|_| SaveError::Storage)?.is_file() {
        return Err(SaveError::Storage);
    }
    platform::lock_gate(&file).map_err(gate_error)?;
    Ok(file)
}

fn gate_error(error: std::io::Error) -> SaveError {
    #[cfg(windows)]
    if matches!(error.raw_os_error(), Some(32 | 33)) {
        return SaveError::Busy;
    }
    if error.kind() == std::io::ErrorKind::WouldBlock {
        SaveError::Busy
    } else {
        SaveError::Storage
    }
}

// Only our own still-identical staging object may be cleaned up on refusal.
// Unknown/replaced paths remain evidence; never delete somebody else's file.
struct Pending {
    path: PathBuf,
    identity: String,
}
impl Drop for Pending {
    fn drop(&mut self) {
        if let Ok(file) = platform::open(&self.path, false) {
            if platform::private(&file).is_ok()
                && platform::identity(&file).ok().as_ref() == Some(&self.identity)
            {
                drop(file);
                let _ = fs::remove_file(&self.path);
            }
        }
    }
}

pub(super) fn save_existing(review: Review, bytes: &[u8]) -> Result<SaveOutcome, SaveError> {
    commit(review, bytes, platform::publish, platform::sync_directory)
}

fn commit(
    review: Review,
    bytes: &[u8],
    publish: impl FnOnce(&Path, &Path, bool) -> std::io::Result<()>,
    sync_directory: impl FnOnce(&File) -> std::io::Result<()>,
) -> Result<SaveOutcome, SaveError> {
    let record = decode(bytes, current_platform()).map_err(|_| SaveError::InvalidRecord)?;
    if record.revision() != review.next_revision {
        return Err(SaveError::Conflict);
    }
    unchanged(&review)?; // No gate is created for an already stale review.
    let directory = platform::open(&review.directory, true).map_err(|_| SaveError::Storage)?;
    platform::private(&directory).map_err(|_| SaveError::Storage)?;
    if platform::identity(&directory).map_err(|_| SaveError::Storage)? != review.directory_identity
    {
        return Err(SaveError::Conflict);
    }
    let _gate = acquire(&review.directory)?;
    unchanged(&review)?; // Cooperating processes must compare again under lock.
    let path = review
        .directory
        .join(format!("pending-{}.json", uuid::Uuid::new_v4()));
    let mut file = platform::create_private(&path).map_err(|_| SaveError::Write)?;
    platform::private(&file).map_err(|_| SaveError::Storage)?;
    // Keep partial writes on an I/O error as bounded private evidence. Cleanup is
    // enabled only after a fully synced stage has a known final generation.
    file.write_all(bytes).map_err(|_| SaveError::Write)?;
    file.sync_all().map_err(|_| SaveError::Write)?;
    let object = platform::object_identity(&file).map_err(|_| SaveError::Storage)?;
    // Windows cannot rename an object held without delete sharing, and can
    // finalize write timestamps on close. Compare object identity first, then
    // capture the fully closed stage's change metadata.
    drop(file);
    let stage = platform::open(&path, false).map_err(|_| SaveError::Storage)?;
    platform::private(&stage).map_err(|_| SaveError::Storage)?;
    if platform::object_identity(&stage).map_err(|_| SaveError::Storage)? != object {
        return Err(SaveError::Conflict);
    }
    let mut staged_bytes = Vec::new();
    (&stage)
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut staged_bytes)
        .map_err(|_| SaveError::Storage)?;
    if staged_bytes != bytes {
        return Err(SaveError::Conflict);
    }
    let pending = Pending {
        path,
        identity: platform::identity(&stage).map_err(|_| SaveError::Storage)?,
    };
    drop(stage);
    unchanged(&review)?;
    {
        let stage = platform::open(&pending.path, false).map_err(|_| SaveError::Storage)?;
        platform::private(&stage).map_err(|_| SaveError::Storage)?;
        if platform::identity(&stage).map_err(|_| SaveError::Storage)? != pending.identity {
            return Err(SaveError::Conflict);
        }
    }
    publish(
        &pending.path,
        &review.directory.join(FILE_NAME),
        review.fingerprint.is_some(),
    )
    .map_err(|error| {
        if error.kind() == std::io::ErrorKind::AlreadyExists {
            SaveError::Conflict
        } else {
            SaveError::Write
        }
    })?;
    // The source name is now gone; Pending's cleanup never touches references.json.
    drop(pending);
    if sync_directory(&directory).is_err() {
        return Ok(SaveOutcome::CommitDurabilityUncertain);
    }
    match read_existing(&review.directory) {
        Ok(Observation::Saved(snapshot))
            if snapshot.content_hash == <[u8; 32]>::from(Sha256::digest(bytes)) =>
        {
            Ok(SaveOutcome::Committed(snapshot))
        }
        _ => Ok(SaveOutcome::CommittedButObservationUnavailable),
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Fixture;
    use super::*;

    fn revision(f: &Fixture, revision: u64) -> Vec<u8> {
        let mut value: serde_json::Value = serde_json::from_slice(&f.bytes()).unwrap();
        value["revision"] = serde_json::json!(revision);
        serde_json::to_vec(&value).unwrap()
    }

    fn no_pending(f: &Fixture) {
        assert!(fs::read_dir(&f.directory).unwrap().all(|entry| !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("pending-")));
    }

    #[test]
    fn review_and_cancel_create_no_files_and_cannot_overwrite_invalid_storage() {
        let f = Fixture::new();
        drop(review_existing(&f.directory).unwrap());
        assert_eq!(fs::read_dir(&f.directory).unwrap().count(), 0);
        f.write(b"not json");
        assert!(matches!(
            review_existing(&f.directory),
            Err(SaveError::Storage)
        ));
        assert_eq!(fs::read(f.directory.join(FILE_NAME)).unwrap(), b"not json");
        assert_eq!(fs::read_dir(&f.directory).unwrap().count(), 1);
    }

    #[test]
    fn explicit_first_save_commits_private_record_and_update_increments_revision() {
        let f = Fixture::new();
        let sentinel = f.directory.parent().unwrap().join("student-work.txt");
        fs::write(&sentinel, b"do not change my project").unwrap();
        let context = review_existing(&f.directory).unwrap();
        assert_eq!(context.next_revision(), 1);
        let outcome = save_existing(context, &f.bytes()).unwrap();
        assert!(matches!(outcome, SaveOutcome::Committed(_)));
        assert_eq!(f.saved().references().revision(), 1);
        let context = review_existing(&f.directory).unwrap();
        assert_eq!(context.next_revision(), 2);
        let updated = revision(&f, 2);
        let outcome = save_existing(context, &updated).unwrap();
        match outcome {
            SaveOutcome::Committed(snapshot) => assert_eq!(snapshot.references().revision(), 2),
            other => panic!("Expected committed read-back, got {other:?}"),
        }
        assert_eq!(fs::read(f.directory.join(FILE_NAME)).unwrap(), updated);
        assert_eq!(fs::read(sentinel).unwrap(), b"do not change my project");
        assert_eq!(fs::read_dir(&f.directory).unwrap().count(), 2); // record + user-only gate
        no_pending(&f);
    }

    #[test]
    fn public_review_and_save_refuse_elevation_before_creating_a_gate() {
        let f = Fixture::new();
        if !platform::ordinary_user() {
            assert!(matches!(
                review(&f.directory),
                Err(SaveError::NormalUserRequired)
            ));
            let context = review_existing(&f.directory).unwrap();
            assert!(matches!(
                save(context, &f.bytes()),
                Err(SaveError::NormalUserRequired)
            ));
            assert_eq!(fs::read_dir(&f.directory).unwrap().count(), 0);
        } else {
            let context = review(&f.directory).unwrap();
            assert!(matches!(
                save(context, &f.bytes()),
                Ok(SaveOutcome::Committed(_))
            ));
        }
    }

    #[test]
    fn malformed_or_wrong_revision_payload_changes_no_record_or_gate() {
        let f = Fixture::new();
        let original = f.bytes();
        f.write(&original);
        for bytes in [
            b"not json".to_vec(),
            vec![b' '; MAX_BYTES + 1],
            revision(&f, 1),
            revision(&f, 3),
        ] {
            let context = review_existing(&f.directory).unwrap();
            assert!(matches!(
                save_existing(context, &bytes),
                Err(SaveError::InvalidRecord | SaveError::Conflict)
            ));
            assert_eq!(fs::read(f.directory.join(FILE_NAME)).unwrap(), original);
            assert_eq!(fs::read_dir(&f.directory).unwrap().count(), 1);
        }
    }

    #[test]
    fn recreated_identical_record_and_replaced_directory_invalidate_old_reviews() {
        let f = Fixture::new();
        let bytes = f.bytes();
        f.write(&bytes);
        let context = review_existing(&f.directory).unwrap();
        fs::rename(
            f.directory.join(FILE_NAME),
            f.directory.join("retained.json"),
        )
        .unwrap();
        f.write(&bytes);
        assert!(matches!(
            save_existing(context, &revision(&f, 2)),
            Err(SaveError::Conflict)
        ));
        assert!(!f.directory.join(GATE).exists());
        let context = review_existing(&f.directory).unwrap();
        let retained = f.directory.with_file_name("retained-directory");
        fs::rename(&f.directory, &retained).unwrap();
        fs::create_dir(&f.directory).unwrap();
        // The fixture's helper applies the exact platform-private ACL/mode.
        super::super::tests::secure(&f.directory, true, false);
        f.write(&bytes);
        assert!(matches!(
            save_existing(context, &revision(&f, 2)),
            Err(SaveError::Conflict)
        ));
        assert_eq!(fs::read(retained.join(FILE_NAME)).unwrap(), bytes);
        assert!(!f.directory.join(GATE).exists());
    }

    #[test]
    fn held_gate_returns_busy_and_unsafe_gate_is_never_repaired() {
        let f = Fixture::new();
        let context = review_existing(&f.directory).unwrap();
        let gate = acquire(&f.directory).unwrap();
        assert!(matches!(
            save_existing(context, &f.bytes()),
            Err(SaveError::Busy)
        ));
        assert!(!f.directory.join(FILE_NAME).exists());
        drop(gate);
        fs::remove_file(f.directory.join(GATE)).unwrap();
        fs::create_dir(f.directory.join(GATE)).unwrap();
        let context = review_existing(&f.directory).unwrap();
        assert!(matches!(
            save_existing(context, &f.bytes()),
            Err(SaveError::Storage)
        ));
        assert!(f.directory.join(GATE).is_dir());
        assert!(!f.directory.join(FILE_NAME).exists());
    }

    #[test]
    fn two_reviews_cannot_both_commit_the_same_initial_revision() {
        use std::sync::{Arc, Barrier};
        let f = Fixture::new();
        let a = review_existing(&f.directory).unwrap();
        let b = review_existing(&f.directory).unwrap();
        let barrier = Arc::new(Barrier::new(2));
        let workers = [a, b]
            .into_iter()
            .map(|context| {
                let bytes = f.bytes();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    save_existing(context, &bytes)
                })
            })
            .collect::<Vec<_>>();
        let results = workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            results
                .iter()
                .filter(|r| matches!(r, Ok(SaveOutcome::Committed(_))))
                .count(),
            1,
            "{results:?}"
        );
        assert_eq!(
            results
                .iter()
                .filter(|r| matches!(r, Err(SaveError::Busy | SaveError::Conflict)))
                .count(),
            1,
            "{results:?}"
        );
        assert_eq!(f.saved().references().revision(), 1);
        no_pending(&f);
    }

    #[test]
    fn failed_publication_preserves_original_record_and_cleans_only_own_stage() {
        let f = Fixture::new();
        let original = f.bytes();
        f.write(&original);
        let context = review_existing(&f.directory).unwrap();
        let attempted = std::cell::Cell::new(false);
        let result = commit(
            context,
            &revision(&f, 2),
            |_, _, _| {
                attempted.set(true);
                Err(std::io::ErrorKind::PermissionDenied.into())
            },
            platform::sync_directory,
        );
        assert!(
            attempted.get(),
            "the injected publication failure must actually be reached"
        );
        assert!(matches!(result, Err(SaveError::Write)));
        assert_eq!(fs::read(f.directory.join(FILE_NAME)).unwrap(), original);
        assert_eq!(fs::read_dir(&f.directory).unwrap().count(), 2);
        no_pending(&f);
    }

    #[test]
    fn postcommit_durability_and_collection_failures_are_not_reported_as_failed_writes() {
        let f = Fixture::new();
        let context = review_existing(&f.directory).unwrap();
        let outcome = commit(context, &f.bytes(), platform::publish, |_| {
            Err(std::io::ErrorKind::Other.into())
        })
        .unwrap();
        assert!(matches!(outcome, SaveOutcome::CommitDurabilityUncertain));
        assert_eq!(f.saved().references().revision(), 1);
        let context = review_existing(&f.directory).unwrap();
        let outcome = commit(context, &revision(&f, 2), platform::publish, |_| {
            // Simulate failed later observation without changing the committed file.
            super::super::tests::secure(&f.directory, true, true);
            Ok(())
        })
        .unwrap();
        assert!(matches!(
            outcome,
            SaveOutcome::CommittedButObservationUnavailable
        ));
        assert_eq!(
            fs::read(f.directory.join(FILE_NAME)).unwrap(),
            revision(&f, 2)
        );
        super::super::tests::secure(&f.directory, true, false);
        no_pending(&f);
    }

    #[test]
    fn exhausted_revision_requires_review_without_wrapping_or_resetting() {
        let f = Fixture::new();
        let bytes = revision(&f, super::super::super::MAX_REVISION);
        f.write(&bytes);
        assert!(matches!(
            review_existing(&f.directory),
            Err(SaveError::RevisionExhausted)
        ));
        assert_eq!(fs::read(f.directory.join(FILE_NAME)).unwrap(), bytes);
        assert!(!f.directory.join(GATE).exists());
    }
}
