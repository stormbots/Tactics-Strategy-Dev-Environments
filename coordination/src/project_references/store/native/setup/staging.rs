//! Private ordinary-user staging; frozen-input Git work and publication are
//! isolated in `execution`. Neither is a Save or operation permit. Callers must
//! retain approved scope, frozen configuration and normal coordination/safety
//! and journal guards. There is no GUI/CLI entry point.
use super::*;

pub mod execution;

#[derive(Debug)]
pub enum Kind {
    NormalUserRequired,
    Review(ReviewError),
    UnknownProject,
    ExistingDestination,
    Storage,
    Changed,
}

#[derive(Debug)]
pub struct Error {
    kind: Kind,
    // Intended diagnostic location only; a changed namespace may make it
    // inaccessible. Never delete or recreate something at this path on failure.
    staging_path: Option<PathBuf>,
}
impl Error {
    pub fn kind(&self) -> &Kind {
        &self.kind
    }
    pub fn staging_path(&self) -> Option<&Path> {
        self.staging_path.as_deref()
    }
    fn new(kind: Kind) -> Self {
        Self {
            kind,
            staging_path: None,
        }
    }
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Kind::Review(reason) = &self.kind {
            write!(f, "{reason}")?;
            if self.staging_path.is_some() {
                f.write_str(" Any temporary project files have been kept.")?;
            }
            return Ok(());
        }
        f.write_str(match self.kind {
            Kind::NormalUserRequired => "Open SDE without administrator privileges to prepare project files.",
            Kind::ExistingDestination => "This project folder already exists. SDE will keep its files. Review the current project locations before continuing.",
            Kind::UnknownProject => "This project was not included in the setup review. Review setup again.",
            Kind::Changed => "A project location or saved choice changed. Review setup again. Any temporary project files have been kept; the final project folder has not been replaced.",
            Kind::Storage => "SDE could not prepare temporary project files. Save a support report before trying again. Existing projects and saved choices have not been changed.",
            Kind::Review(_) => unreachable!("Review errors are formatted above"),
        })
    }
}

#[derive(Debug)]
struct Owned {
    parent: Folder,
    container: Folder,
    payload: Folder,
}

impl Owned {
    fn create(parent: &Folder) -> Result<Self, Error> {
        parent.recheck().map_err(|e| Error::new(Kind::Review(e)))?;
        let leaf = OsString::from(format!(".sde-project-stage-{}", uuid::Uuid::new_v4()));
        let path = parent.path.join(&leaf);
        let create = || -> Result<Self, Kind> {
            let parent = Folder {
                path: parent.path.clone(),
                file: parent.file.try_clone().map_err(|_| Kind::Storage)?,
                identity: parent.identity.clone(),
            };
            let container = private_child(&parent, &leaf)?;
            let payload = private_child(&container, OsStr::new("payload"))?;
            let owned = Self {
                parent,
                container,
                payload,
            };
            owned.recheck()?;
            Ok(owned)
        };
        create().map_err(|kind| Error {
            kind,
            staging_path: Some(path),
        })
    }

    fn recheck(&self) -> Result<(), Kind> {
        self.parent.recheck().map_err(|_| Kind::Changed)?;
        platform::private(&self.container.file).map_err(|_| Kind::Changed)?;
        self.container.recheck().map_err(|_| Kind::Changed)?;
        platform::private(&self.payload.file).map_err(|_| Kind::Changed)?;
        execution::check_payload(&self.payload, &self.payload.path).map_err(|_| Kind::Changed)?;
        self.parent.recheck().map_err(|_| Kind::Changed)
    }
}

fn private_child(parent: &Folder, name: &OsStr) -> Result<Folder, Kind> {
    // Only the generated UUID leaf and fixed "payload" reach this helper.
    let path = parent.path.join(name);
    let file = create_directory(parent, name).map_err(|_| Kind::Storage)?;
    platform::private(&file).map_err(|_| Kind::Storage)?;
    let identity = platform::identity(&file).map_err(|_| Kind::Storage)?;
    Ok(Folder {
        path,
        file,
        identity,
    })
}

#[cfg(target_os = "linux")]
fn create_directory(parent: &Folder, name: &OsStr) -> std::io::Result<File> {
    use std::{
        ffi::CString,
        os::{
            fd::{AsRawFd, FromRawFd},
            unix::ffi::OsStrExt,
        },
    };
    let name = CString::new(name.as_bytes())?;
    if unsafe { libc::mkdirat(parent.file.as_raw_fd(), name.as_ptr(), 0o700) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    let fd = unsafe {
        libc::openat(
            parent.file.as_raw_fd(),
            name.as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(unsafe { File::from_raw_fd(fd) })
}

#[cfg(windows)]
fn create_directory(parent: &Folder, name: &OsStr) -> std::io::Result<File> {
    // The full reviewed ancestor chain and parent remain pinned without delete
    // sharing. CreateDirectoryW uses the existing protected account-local ACL.
    let path = parent.path.join(name);
    platform::create_private_directory(&path)?;
    platform::open(&path, true)
}

/// Consumes the read-only review and retains it for subsequent checks. No paths
/// or root overrides enter the constructor. Preparation creates only an owned
/// private sibling container plus an empty payload. The final leaf stays absent.
/// This is not an operation permit: callers still need explicit approval and all
/// normal guards. Call only after approval and lease acquisition, never during
/// read-only location review or Save. Not connected to GUI/legacy setup yet.
pub fn prepare(review: Review, project_id: &str) -> Result<Stage, Error> {
    if !platform::ordinary_user() {
        return Err(Error::new(Kind::NormalUserRequired));
    }
    let current = roots().map_err(|e| Error::new(Kind::Review(ReviewError::Preference(e))))?;
    prepare_at(review, project_id, &current)
}

fn prepare_at(review: Review, project_id: &str, current: &Roots) -> Result<Stage, Error> {
    review
        .recheck_at(current)
        .map_err(|e| Error::new(Kind::Review(e)))?;
    let index = review
        .projects
        .iter()
        .position(|p| p.id == project_id)
        .ok_or_else(|| Error::new(Kind::UnknownProject))?;
    let parent = match &review.projects[index].destination {
        Destination::Absent(parent) => parent,
        Destination::Existing(_) => return Err(Error::new(Kind::ExistingDestination)),
    };
    let owned = Owned::create(parent)?;
    let stage = Stage {
        review,
        index,
        owned,
    };
    stage.recheck_at(current)?;
    Ok(stage)
}

/// Non-cloneable/non-serializable, native-only retained files. Dropping a Stage
/// closes handles and keeps its temporary data. There is deliberately no cleanup,
/// rollback or retry. A path getter is diagnostic data, not a safe Git working
/// directory or overwrite permit. Only the separate execution interface consumes
/// this object with its frozen configuration for clone/publication.
#[derive(Debug)]
pub struct Stage {
    review: Review,
    index: usize,
    owned: Owned,
}
impl Stage {
    pub fn project_id(&self) -> &str {
        &self.review.projects[self.index].id
    }
    pub fn destination(&self) -> &Path {
        &self.review.projects[self.index].path
    }
    pub fn staging_path(&self) -> &Path {
        &self.owned.container.path
    }
    pub fn payload_path(&self) -> &Path {
        &self.owned.payload.path
    }
    pub fn recheck(&self) -> Result<(), Error> {
        if !platform::ordinary_user() {
            return Err(self.error(Kind::NormalUserRequired));
        }
        let current = roots().map_err(|e| self.error(Kind::Review(ReviewError::Preference(e))))?;
        self.recheck_at(&current)
    }
    fn error(&self, kind: Kind) -> Error {
        Error {
            kind,
            staging_path: Some(self.owned.container.path.clone()),
        }
    }
    fn recheck_at(&self, current: &Roots) -> Result<(), Error> {
        self.review
            .recheck_at(current)
            .map_err(|e| self.error(Kind::Review(e)))?;
        self.owned.recheck().map_err(|kind| self.error(kind))?;
        self.review
            .recheck_at(current)
            .map_err(|e| self.error(Kind::Review(e)))
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::record_path;
    use super::super::tests::fixture;
    use super::*;

    #[test]
    fn private_staging_retains_unique_owned_data_without_touching_final_or_student_files() {
        let f = tempfile::tempdir().unwrap();
        let parent = Folder::inspect(f.path()).unwrap();
        fs::write(f.path().join("student.txt"), b"keep work").unwrap();
        let one = Owned::create(&parent).unwrap();
        let two = Owned::create(&parent).unwrap();
        assert_ne!(one.container.path, two.container.path);
        assert_eq!(fs::read_dir(&one.payload.path).unwrap().count(), 0);
        for folder in [&one.container, &one.payload, &two.container, &two.payload] {
            platform::private(&folder.file).unwrap();
        }
        let payload = one.payload.path.clone();
        fs::write(payload.join("partial.txt"), b"keep partial data").unwrap();
        one.recheck().unwrap();
        drop(one);
        drop(two);
        assert_eq!(
            fs::read(payload.join("partial.txt")).unwrap(),
            b"keep partial data"
        );
        assert_eq!(
            fs::read(f.path().join("student.txt")).unwrap(),
            b"keep work"
        );
        assert!(!f.path().join("Course").exists());
    }

    #[test]
    fn private_staging_creation_never_reuses_existing_directory_or_file() {
        let f = tempfile::tempdir().unwrap();
        let parent = Folder::inspect(f.path()).unwrap();
        let directory = f.path().join("existing");
        fs::create_dir(&directory).unwrap();
        fs::write(directory.join("keep.txt"), b"keep work").unwrap();
        assert!(create_directory(&parent, OsStr::new("existing")).is_err());
        assert_eq!(fs::read(directory.join("keep.txt")).unwrap(), b"keep work");
        fs::write(f.path().join("existing-file"), b"keep file").unwrap();
        assert!(create_directory(&parent, OsStr::new("existing-file")).is_err());
        assert_eq!(
            fs::read(f.path().join("existing-file")).unwrap(),
            b"keep file"
        );
        #[cfg(target_os = "linux")]
        {
            std::os::unix::fs::symlink(&directory, f.path().join("existing-link")).unwrap();
            assert!(create_directory(&parent, OsStr::new("existing-link")).is_err());
            assert_eq!(fs::read(directory.join("keep.txt")).unwrap(), b"keep work");
        }
    }

    #[cfg(windows)]
    #[test]
    fn private_staging_windows_handles_block_rename_until_they_are_closed() {
        let f = tempfile::tempdir().unwrap();
        let parent_path = f.path().join("Parent");
        fs::create_dir(&parent_path).unwrap();
        let parent = Folder::inspect(&parent_path).unwrap();
        let owned = Owned::create(&parent).unwrap();
        fs::write(owned.payload.path.join("keep.txt"), b"keep partial work").unwrap();
        let renamed_stage = parent_path.join("Renamed stage");
        let renamed_parent = f.path().join("Renamed parent");
        for (source, destination) in [
            (&owned.container.path, &renamed_stage),
            (&parent_path, &renamed_parent),
        ] {
            let error = fs::rename(source, destination).unwrap_err();
            assert!(matches!(error.raw_os_error(), Some(5 | 32)), "{error}");
            assert!(!destination.exists());
            owned.recheck().unwrap();
            assert_eq!(
                fs::read(owned.payload.path.join("keep.txt")).unwrap(),
                b"keep partial work"
            );
        }
        let container_path = owned.container.path.clone();
        drop(owned);
        drop(parent);
        // The same renames succeed after the pinned handles close. This rules
        // out a permissions failure or invalid path masquerading as protection.
        fs::rename(container_path, &renamed_stage).unwrap();
        fs::rename(&parent_path, &renamed_parent).unwrap();
        assert_eq!(
            fs::read(renamed_parent.join("Renamed stage/payload/keep.txt")).unwrap(),
            b"keep partial work"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn private_staging_refuses_known_parent_replacement_before_creation() {
        let f = tempfile::tempdir().unwrap();
        let path = f.path().join("Parent");
        fs::create_dir(&path).unwrap();
        let parent = Folder::inspect(&path).unwrap();
        let old = f.path().join("Old parent");
        fs::rename(&path, &old).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(Owned::create(&parent).is_err());
        assert_eq!(fs::read_dir(&old).unwrap().count(), 0);
        assert_eq!(fs::read_dir(&path).unwrap().count(), 0);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn private_staging_relative_primitive_cannot_follow_replacement_parent_path() {
        let f = tempfile::tempdir().unwrap();
        let path = f.path().join("Parent");
        fs::create_dir(&path).unwrap();
        let parent = Folder::inspect(&path).unwrap();
        let old = f.path().join("Old parent");
        fs::rename(&path, &old).unwrap();
        fs::create_dir(&path).unwrap();
        // Exercise the syscall primitive after namespace replacement. Public
        // preparation also rechecks before/after and refuses this changed state.
        let created = create_directory(&parent, OsStr::new("relative")).unwrap();
        platform::private(&created).unwrap();
        assert!(old.join("relative").is_dir());
        assert!(!path.join("relative").exists());
        assert!(parent.recheck().is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn private_staging_detects_changed_private_permissions_without_repair() {
        use std::os::unix::fs::PermissionsExt;
        let f = tempfile::tempdir().unwrap();
        let parent = Folder::inspect(f.path()).unwrap();
        let owned = Owned::create(&parent).unwrap();
        fs::write(owned.payload.path.join("keep.txt"), b"keep data").unwrap();
        fs::set_permissions(&owned.container.path, fs::Permissions::from_mode(0o777)).unwrap();
        assert!(owned.recheck().is_err());
        assert_eq!(
            fs::metadata(&owned.container.path)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o777
        );
        assert_eq!(
            fs::read(owned.payload.path.join("keep.txt")).unwrap(),
            b"keep data"
        );
        // Restore only this test's own permissions for fixture cleanup.
        fs::set_permissions(&owned.container.path, fs::Permissions::from_mode(0o700)).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn private_staging_keeps_original_bytes_when_container_path_is_replaced() {
        let f = tempfile::tempdir().unwrap();
        let parent = Folder::inspect(f.path()).unwrap();
        let owned = Owned::create(&parent).unwrap();
        fs::write(owned.payload.path.join("keep.txt"), b"keep data").unwrap();
        let old = f.path().join("Retained stage");
        fs::rename(&owned.container.path, &old).unwrap();
        fs::create_dir(&owned.container.path).unwrap();
        assert!(owned.recheck().is_err());
        assert_eq!(
            fs::read(old.join("payload/keep.txt")).unwrap(),
            b"keep data"
        );
        assert_eq!(fs::read_dir(&owned.container.path).unwrap().count(), 0);
    }

    #[test]
    fn staging_review_prepares_only_missing_exact_project_and_keeps_original_bytes() {
        let (_f, roots, workspace, bound) = fixture();
        let before = fs::read(record_path(&roots)).unwrap();
        let review = review_at(&roots, &["Course", "New"]).unwrap();
        let stage = prepare_at(review, "New", &roots).unwrap();
        assert_eq!(stage.project_id(), "New");
        assert_eq!(stage.destination(), workspace.join("New"));
        assert!(!stage.destination().exists());
        assert!(stage.staging_path().starts_with(&workspace));
        assert_eq!(stage.payload_path().parent(), Some(stage.staging_path()));
        stage.recheck_at(&roots).unwrap();
        assert_eq!(fs::read(record_path(&roots)).unwrap(), before);
        assert_eq!(
            fs::read(bound.join("student work.txt")).unwrap(),
            b"keep dirty work"
        );
        assert_eq!(
            fs::read(bound.join(".git")).unwrap(),
            b"gitdir: retained-worktree-metadata"
        );
        fs::write(stage.destination(), b"another writer's file").unwrap();
        let error = stage.recheck_at(&roots).unwrap_err();
        assert!(matches!(error.kind(), Kind::Review(ReviewError::Changed)));
        assert_eq!(error.staging_path(), Some(stage.staging_path()));
        assert_eq!(
            fs::read(stage.destination()).unwrap(),
            b"another writer's file"
        );
        let path = stage.staging_path().to_path_buf();
        drop(stage);
        assert!(path.join("payload").is_dir());
    }

    #[test]
    fn staging_review_refuses_unknown_or_existing_project_before_creating_anything() {
        let (_f, roots, workspace, bound) = fixture();
        let before = fs::read(record_path(&roots)).unwrap();
        let error = prepare_at(
            review_at(&roots, &["Course", "New"]).unwrap(),
            "course",
            &roots,
        )
        .unwrap_err();
        assert!(matches!(error.kind(), Kind::UnknownProject));
        assert!(error.staging_path().is_none());
        let error =
            prepare_at(review_at(&roots, &["Course"]).unwrap(), "Course", &roots).unwrap_err();
        assert!(matches!(error.kind(), Kind::ExistingDestination));
        assert_eq!(fs::read_dir(&workspace).unwrap().count(), 0);
        assert_eq!(fs::read(record_path(&roots)).unwrap(), before);
        assert_eq!(
            fs::read(bound.join("student work.txt")).unwrap(),
            b"keep dirty work"
        );
    }

    fn change_revision(roots: &Roots) -> Vec<u8> {
        let mut record: serde_json::Value =
            serde_json::from_slice(&fs::read(record_path(roots)).unwrap()).unwrap();
        record["revision"] = serde_json::json!(2);
        let bytes = serde_json::to_vec(&record).unwrap();
        assert!(matches!(
            save_review(review_roots(roots).unwrap(), &bytes),
            Ok(SaveOutcome::Committed(_))
        ));
        bytes
    }

    #[test]
    fn staging_review_refuses_changed_source_before_creating_private_folders() {
        let (_f, roots, workspace, _bound) = fixture();
        let review = review_at(&roots, &["New"]).unwrap();
        let bytes = change_revision(&roots);
        assert!(matches!(
            prepare_at(review, "New", &roots).unwrap_err().kind(),
            Kind::Review(ReviewError::Changed)
        ));
        assert_eq!(fs::read_dir(&workspace).unwrap().count(), 0);
        assert_eq!(fs::read(record_path(&roots)).unwrap(), bytes);
    }

    #[test]
    fn staging_review_keeps_partial_data_and_new_reference_after_late_source_change() {
        let (_f, roots, workspace, _bound) = fixture();
        let stage = prepare_at(review_at(&roots, &["New"]).unwrap(), "New", &roots).unwrap();
        fs::write(
            stage.payload_path().join("partial.txt"),
            b"keep partial work",
        )
        .unwrap();
        let payload = stage.payload_path().to_path_buf();
        let bytes = change_revision(&roots);
        assert!(matches!(
            stage.recheck_at(&roots).unwrap_err().kind(),
            Kind::Review(ReviewError::Changed)
        ));
        drop(stage);
        assert_eq!(fs::read(record_path(&roots)).unwrap(), bytes);
        assert_eq!(
            fs::read(payload.join("partial.txt")).unwrap(),
            b"keep partial work"
        );
        assert!(!workspace.join("New").exists());
    }

    #[test]
    fn staging_review_public_factory_refuses_elevated_account_without_override() {
        if !platform::ordinary_user() {
            let (_f, roots, workspace, _bound) = fixture();
            let error = prepare(review_at(&roots, &["New"]).unwrap(), "New").unwrap_err();
            assert!(matches!(error.kind(), Kind::NormalUserRequired));
            assert_eq!(fs::read_dir(workspace).unwrap().count(), 0);
        }
    }
}
