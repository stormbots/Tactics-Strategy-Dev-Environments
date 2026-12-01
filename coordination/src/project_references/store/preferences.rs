//! One relative preference location for future native/script consumers.
//! Native code supplies an existing, verified per-account local application-data root.
//! Observations never create storage; provisioning requires an explicit save.
use super::{
    persistence::{self, SaveError, SaveOutcome},
    *,
};
use std::path::PathBuf;

pub const DIRECTORY_NAME: &str = "project-locations";

#[derive(Debug)]
pub enum State {
    /// Confirmed missing directory or record. A default is only a proposal;
    /// callers still need to inspect it before any readiness or Open claim.
    NotSaved,
    Saved(Snapshot),
    Unavailable(Unavailable),
}

#[derive(Debug)]
enum Basis {
    Existing(persistence::Review),
    FirstUse,
}

/// Native-owned state; not deserializable, clonable or an execution permit.
#[derive(Debug)]
pub struct Review {
    app_data: PathBuf,
    parent_identity: String,
    basis: Basis,
}

impl Review {
    pub fn next_revision(&self) -> u64 {
        match &self.basis {
            Basis::Existing(review) => review.next_revision(),
            Basis::FirstUse => 1,
        }
    }
}

pub(super) fn account_directory_identity(path: &Path) -> Result<String, Unavailable> {
    ancestors(path)?;
    let file = platform::open(path, true).map_err(|_| Unavailable::Storage)?;
    platform::account_directory(&file)?;
    platform::identity(&file)
}

fn existing(app_data: &Path) -> Result<Option<Observation>, Unavailable> {
    let before = account_directory_identity(app_data)?;
    let directory = app_data.join(DIRECTORY_NAME);
    let value = match fs::symlink_metadata(&directory) {
        Ok(_) => Some(read_existing(&directory)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return Err(Unavailable::Storage),
    };
    if account_directory_identity(app_data)? != before {
        return Err(Unavailable::Changed);
    }
    Ok(value)
}

/// Only native code may choose app_data from the account's fixed OS local
/// application-data location. Do not accept it from IPC, project contents or a
/// preference record. Roaming data is inappropriate for machine-local paths.
/// A missing/unreadable base is unavailable, not a first-use shortcut. Creating
/// that OS/application base remains a separate, explicitly scoped prerequisite.
pub fn observe(app_data: &Path) -> State {
    if !platform::ordinary_user() {
        return State::Unavailable(Unavailable::NormalUserRequired);
    }
    observe_existing(app_data)
}

pub(super) fn observe_existing(app_data: &Path) -> State {
    match existing(app_data) {
        Ok(None | Some(Observation::Absent)) => State::NotSaved,
        Ok(Some(Observation::Saved(snapshot))) => State::Saved(snapshot),
        Ok(Some(Observation::Unavailable(reason))) | Err(reason) => State::Unavailable(reason),
    }
}

/// Review is read-only, including confirmed first use. Cancel creates nothing.
pub fn review(app_data: &Path) -> Result<Review, SaveError> {
    if !platform::ordinary_user() {
        return Err(SaveError::NormalUserRequired);
    }
    review_existing(app_data)
}

pub(super) fn review_existing(app_data: &Path) -> Result<Review, SaveError> {
    let parent_identity = account_directory_identity(app_data).map_err(|_| SaveError::Storage)?;
    let basis = match existing(app_data).map_err(|_| SaveError::Storage)? {
        None => Basis::FirstUse,
        Some(_) => Basis::Existing(persistence::review_existing(
            &app_data.join(DIRECTORY_NAME),
        )?),
    };
    if account_directory_identity(app_data).map_err(|_| SaveError::Storage)? != parent_identity {
        return Err(SaveError::Conflict);
    }
    Ok(Review {
        app_data: app_data.to_path_buf(),
        parent_identity,
        basis,
    })
}

/// Explicitly save only the user reference. Consumers must separately verify
/// selected folders and approvals; this never grants authority over a project.
pub fn save(review: Review, bytes: &[u8]) -> Result<SaveOutcome, SaveError> {
    if !platform::ordinary_user() {
        return Err(SaveError::NormalUserRequired);
    }
    save_existing(review, bytes)
}

pub(super) fn save_existing(review: Review, bytes: &[u8]) -> Result<SaveOutcome, SaveError> {
    let record = decode(bytes, current_platform()).map_err(|_| SaveError::InvalidRecord)?;
    if record.revision() != review.next_revision() {
        return Err(SaveError::Conflict);
    }
    let parent = platform::open(&review.app_data, true).map_err(|_| SaveError::Storage)?;
    platform::account_directory(&parent).map_err(|_| SaveError::Storage)?;
    if platform::identity(&parent).map_err(|_| SaveError::Storage)? != review.parent_identity
        || account_directory_identity(&review.app_data).map_err(|_| SaveError::Storage)?
            != review.parent_identity
    {
        return Err(SaveError::Conflict);
    }
    let outcome = match review.basis {
        Basis::Existing(existing) => persistence::save_existing(existing, bytes)?,
        Basis::FirstUse => {
            let directory = review.app_data.join(DIRECTORY_NAME);
            // No recursive creation, adoption of a race winner or ACL repair.
            platform::create_private_directory(&directory).map_err(|error| {
                if error.kind() == std::io::ErrorKind::AlreadyExists {
                    SaveError::Conflict
                } else {
                    SaveError::Write
                }
            })?;
            let created = directory_identity(&directory).map_err(|_| SaveError::Storage)?;
            if account_directory_identity(&review.app_data).map_err(|_| SaveError::Storage)?
                != review.parent_identity
            {
                return Err(SaveError::Conflict);
            }
            let existing = persistence::review_existing(&directory)?;
            if existing.next_revision() != 1
                || directory_identity(&directory).map_err(|_| SaveError::Storage)? != created
            {
                return Err(SaveError::Conflict);
            }
            persistence::save_existing(existing, bytes)?
        }
    };
    if account_directory_identity(&review.app_data).ok().as_ref() != Some(&review.parent_identity) {
        return Ok(SaveOutcome::CommittedButObservationUnavailable);
    }
    // The record may already be committed. A parent durability error must never
    // be presented as a failed pre-publication write or trigger rollback/retry.
    if platform::sync_directory(&parent).is_err() {
        return Ok(SaveOutcome::CommitDurabilityUncertain);
    }
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::super::tests::{secure, Fixture};
    use super::*;

    fn revision(f: &Fixture, revision: u64) -> Vec<u8> {
        let mut value: serde_json::Value = serde_json::from_slice(&f.bytes()).unwrap();
        value["revision"] = serde_json::json!(revision);
        serde_json::to_vec(&value).unwrap()
    }

    fn app_data(f: &Fixture) -> &Path {
        // Use the existing fixture's private directory as application data;
        // the facade's own fixed child has not been created.
        &f.directory
    }

    #[test]
    fn missing_child_is_not_saved_and_read_review_cancel_create_nothing() {
        let f = Fixture::new();
        let base = app_data(&f);
        assert!(matches!(observe_existing(base), State::NotSaved));
        let review = review_existing(base).unwrap();
        assert_eq!(review.next_revision(), 1);
        drop(review);
        assert_eq!(fs::read_dir(base).unwrap().count(), 0);
        assert!(!base.join(DIRECTORY_NAME).exists());
    }

    #[test]
    fn missing_or_unreadable_base_and_invalid_existing_store_are_not_first_use() {
        let f = Fixture::new();
        let missing = app_data(&f).join("missing-base");
        assert!(matches!(observe_existing(&missing), State::Unavailable(_)));
        assert!(review_existing(&missing).is_err());
        assert!(!missing.exists());
        let store = app_data(&f).join(DIRECTORY_NAME);
        fs::write(&store, b"this is not a storage directory").unwrap();
        assert!(matches!(
            observe_existing(app_data(&f)),
            State::Unavailable(_)
        ));
        assert!(review_existing(app_data(&f)).is_err());
        assert_eq!(
            fs::read(&store).unwrap(),
            b"this is not a storage directory"
        );
        fs::remove_file(&store).unwrap();
        platform::create_private_directory(&store).unwrap();
        fs::write(store.join(FILE_NAME), b"invalid record").unwrap();
        secure(&store.join(FILE_NAME), false, false);
        assert!(matches!(
            observe_existing(app_data(&f)),
            State::Unavailable(_)
        ));
        assert!(review_existing(app_data(&f)).is_err());
        assert_eq!(fs::read(store.join(FILE_NAME)).unwrap(), b"invalid record");
    }

    #[test]
    fn explicit_save_creates_only_fixed_private_child_and_routes_later_reads_and_updates() {
        let f = Fixture::new();
        let base = app_data(&f);
        // An application-data base may be readable by others, but the new store
        // must have its own strict private owner/ACL/mode from creation onward.
        secure(base, true, true);
        let review = review_existing(base).unwrap();
        let outcome = save_existing(review, &f.bytes()).unwrap();
        assert!(matches!(outcome, SaveOutcome::Committed(_)));
        let store = base.join(DIRECTORY_NAME);
        assert!(directory_identity(&store).is_ok());
        let snapshot = match observe_existing(base) {
            State::Saved(value) => value,
            other => panic!("Expected saved, got {other:?}"),
        };
        assert_eq!(snapshot.references().revision(), 1);
        assert_eq!(fs::read_dir(base).unwrap().count(), 1);
        let review = review_existing(base).unwrap();
        assert_eq!(review.next_revision(), 2);
        assert!(matches!(
            save_existing(review, &revision(&f, 2)),
            Ok(SaveOutcome::Committed(_))
        ));
        assert_eq!(fs::read(store.join(FILE_NAME)).unwrap(), revision(&f, 2));
        assert_eq!(fs::read_dir(&store).unwrap().count(), 2); // reference + private gate
    }

    #[test]
    fn invalid_first_save_payload_does_not_provision_a_directory() {
        let f = Fixture::new();
        for bytes in [
            b"not JSON".to_vec(),
            revision(&f, 2),
            vec![b' '; MAX_BYTES + 1],
        ] {
            let review = review_existing(app_data(&f)).unwrap();
            assert!(matches!(
                save_existing(review, &bytes),
                Err(SaveError::InvalidRecord | SaveError::Conflict)
            ));
            assert_eq!(fs::read_dir(app_data(&f)).unwrap().count(), 0);
        }
    }

    #[test]
    fn competing_first_use_reviews_never_adopt_or_overwrite_the_winning_save() {
        let f = Fixture::new();
        let base = app_data(&f);
        let a = review_existing(base).unwrap();
        let b = review_existing(base).unwrap();
        assert!(matches!(
            save_existing(a, &f.bytes()),
            Ok(SaveOutcome::Committed(_))
        ));
        assert!(matches!(
            save_existing(b, &f.bytes()),
            Err(SaveError::Conflict)
        ));
        assert_eq!(
            fs::read(base.join(DIRECTORY_NAME).join(FILE_NAME)).unwrap(),
            f.bytes()
        );
    }

    #[test]
    fn replaced_application_data_directory_invalidates_first_use_review() {
        let f = Fixture::new();
        let base = app_data(&f);
        let review = review_existing(base).unwrap();
        let retained = base.with_file_name("retained-app-data");
        fs::rename(base, &retained).unwrap();
        platform::create_private_directory(base).unwrap();
        assert!(matches!(
            save_existing(review, &f.bytes()),
            Err(SaveError::Conflict)
        ));
        assert!(!base.join(DIRECTORY_NAME).exists());
        assert!(retained.is_dir());
    }

    #[test]
    fn unsafe_existing_store_permissions_are_never_repaired_or_treated_as_empty() {
        let f = Fixture::new();
        let store = app_data(&f).join(DIRECTORY_NAME);
        platform::create_private_directory(&store).unwrap();
        secure(&store, true, true);
        assert!(matches!(
            observe_existing(app_data(&f)),
            State::Unavailable(_)
        ));
        assert!(review_existing(app_data(&f)).is_err());
        assert!(directory_identity(&store).is_err());
        assert_eq!(fs::read_dir(&store).unwrap().count(), 0);
    }

    #[test]
    fn public_facade_refuses_elevation_without_creating_private_storage() {
        let f = Fixture::new();
        let base = app_data(&f);
        if platform::ordinary_user() {
            assert!(matches!(observe(base), State::NotSaved));
            drop(review(base).unwrap());
        } else {
            assert!(matches!(
                observe(base),
                State::Unavailable(Unavailable::NormalUserRequired)
            ));
            assert!(matches!(review(base), Err(SaveError::NormalUserRequired)));
            let captured = review_existing(base).unwrap();
            assert!(matches!(
                save(captured, &f.bytes()),
                Err(SaveError::NormalUserRequired)
            ));
        }
        assert_eq!(fs::read_dir(base).unwrap().count(), 0);
    }
}
