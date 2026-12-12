//! Read-only workspace opening. Saved references never grant mutation or Git
//! authority; no folder or preference storage is created by this consumer.
use super::*;

#[derive(Debug)]
pub enum OpenError {
    Preference(Unavailable),
    FolderUnavailable,
    Changed,
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Preference(Unavailable::NormalUserRequired) =>
                "Open SDE without administrator privileges to open your workspace.",
            Self::Preference(Unavailable::InvalidRecord) =>
                "The saved workspace choice contains data SDE cannot read. Create a support report. The saved data has not been changed.",
            Self::Preference(Unavailable::Changed) | Self::Changed =>
                "Your workspace choice or folder changed while SDE was checking it. Try opening it again.",
            Self::Preference(_) =>
                "SDE could not read your saved workspace choice. Check access to your account's local data and try again. Your choice has not been changed.",
            Self::FolderUnavailable =>
                "SDE could not open your workspace folder. Check that the drive is connected and you can open the folder, then try again. Your saved choice has not been changed.",
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Selection {
    path: PathBuf,
    // None means confirmed first use; an unavailable record never reaches here.
    fingerprint: Option<String>,
}

fn select(roots: &Roots) -> Result<Selection, OpenError> {
    match observe_roots(roots) {
        preferences::State::Unavailable(reason) => Err(OpenError::Preference(reason)),
        preferences::State::NotSaved => Ok(Selection {
            path: default_workspace(roots).map_err(OpenError::Preference)?,
            fingerprint: None,
        }),
        preferences::State::Saved(snapshot) => Ok(Selection {
            path: PathBuf::from(snapshot.references().workspace()),
            fingerprint: Some(snapshot.fingerprint().into()),
        }),
    }
}

pub(super) fn plain_directories(path: &Path) -> Result<(), OpenError> {
    if !safe(path) {
        return Err(OpenError::FolderUnavailable);
    }
    for part in path.ancestors() {
        let metadata = fs::symlink_metadata(part).map_err(|_| OpenError::FolderUnavailable)?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() || platform::linked(&metadata) {
            return Err(OpenError::FolderUnavailable);
        }
    }
    Ok(())
}

pub(super) fn inspect(path: &Path) -> Result<(File, String), OpenError> {
    plain_directories(path)?;
    let file = platform::open(path, true).map_err(|_| OpenError::FolderUnavailable)?;
    let identity = platform::identity(&file).map_err(|_| OpenError::FolderUnavailable)?;
    // Opening a folder needs read access, not ownership or permission to change
    // it. In particular the original system-created C:\Development is supported.
    // Probe one directory entry at most: no drive scan or project code execution.
    if let Some(entry) = fs::read_dir(path)
        .map_err(|_| OpenError::FolderUnavailable)?
        .next()
    {
        entry.map_err(|_| OpenError::FolderUnavailable)?;
    }
    plain_directories(path)?;
    let fresh = platform::open(path, true).map_err(|_| OpenError::FolderUnavailable)?;
    if platform::identity(&fresh).map_err(|_| OpenError::FolderUnavailable)? != identity {
        return Err(OpenError::Changed);
    }
    Ok((file, identity))
}

/// Native-only, short-lived review. Keep this object alive through the OS open
/// request and call recheck immediately before it. Not a Save/operation permit.
/// The OS opener accepts a path, so this does not promise atomic folder identity
/// after handoff (especially on Unix, where open handles do not prevent rename).
#[derive(Debug)]
pub struct Review {
    roots: Roots,
    selection: Selection,
    folder: File,
    identity: String,
}

impl Review {
    pub fn path(&self) -> &Path {
        &self.selection.path
    }

    pub fn recheck(&self) -> Result<(), OpenError> {
        if !platform::ordinary_user() {
            return Err(OpenError::Preference(Unavailable::NormalUserRequired));
        }
        self.recheck_at(&roots().map_err(OpenError::Preference)?)
    }

    fn recheck_at(&self, roots: &Roots) -> Result<(), OpenError> {
        if roots != &self.roots || select(roots)? != self.selection {
            return Err(OpenError::Changed);
        }
        let (_fresh, identity) = inspect(self.path())?;
        if identity != self.identity
            || platform::identity(&self.folder).map_err(|_| OpenError::FolderUnavailable)?
                != self.identity
        {
            return Err(OpenError::Changed);
        }
        Ok(())
    }
}

fn review_at(roots: &Roots) -> Result<Review, OpenError> {
    let selection = select(roots)?;
    let (folder, identity) = inspect(&selection.path)?;
    let reviewed = Review {
        roots: roots.clone(),
        selection,
        folder,
        identity,
    };
    reviewed.recheck_at(roots)?;
    Ok(reviewed)
}

/// No IPC paths, alternate account roots, or preference overrides are accepted.
/// Fresh observation is required for every Open request; nothing is cached.
pub fn review() -> Result<Review, OpenError> {
    if !platform::ordinary_user() {
        return Err(OpenError::Preference(Unavailable::NormalUserRequired));
    }
    review_at(&roots().map_err(OpenError::Preference)?)
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Fixture;
    use super::super::tests::{fixture_roots, record_path};
    use super::*;

    fn fixture() -> (Fixture, Roots, PathBuf) {
        let f = Fixture::new();
        let roots = fixture_roots(&f);
        let folder = roots.profile.join("Chosen workspace 学生");
        platform::create_private_directory(&folder).unwrap();
        let mut value: serde_json::Value = serde_json::from_slice(&f.bytes()).unwrap();
        value["workspace"] = serde_json::json!(folder.to_str().unwrap());
        let bytes = serde_json::to_vec(&value).unwrap();
        let captured = review_roots(&roots).unwrap();
        assert!(matches!(
            save_review(captured, &bytes),
            Ok(SaveOutcome::Committed(_))
        ));
        (f, roots, folder)
    }

    #[test]
    fn folder_probe_checks_access_and_layout_without_creating_or_changing_files() {
        let f = Fixture::new();
        let folder = f.directory.join("Workspace 学生 with spaces");
        assert!(matches!(
            inspect(&folder),
            Err(OpenError::FolderUnavailable)
        ));
        assert!(!folder.exists());
        fs::write(&folder, b"keep existing file").unwrap();
        assert!(matches!(
            inspect(&folder),
            Err(OpenError::FolderUnavailable)
        ));
        assert_eq!(fs::read(&folder).unwrap(), b"keep existing file");
        fs::remove_file(&folder).unwrap();
        platform::create_private_directory(&folder).unwrap();
        fs::write(folder.join("student.txt"), b"keep work").unwrap();
        let (pinned, identity) = inspect(&folder).unwrap();
        assert_eq!(platform::identity(&pinned).unwrap(), identity);
        assert_eq!(fs::read(folder.join("student.txt")).unwrap(), b"keep work");
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn folder_probe_refuses_denied_access_and_links_without_repair() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let f = Fixture::new();
        let folder = f.directory.join("Workspace");
        platform::create_private_directory(&folder).unwrap();
        let link = f.directory.join("link");
        symlink(&folder, &link).unwrap();
        assert!(matches!(inspect(&link), Err(OpenError::FolderUnavailable)));
        let child = folder.join("child");
        platform::create_private_directory(&child).unwrap();
        assert!(matches!(
            inspect(&link.join("child")),
            Err(OpenError::FolderUnavailable)
        ));
        if platform::ordinary_user() {
            fs::set_permissions(&folder, fs::Permissions::from_mode(0o000)).unwrap();
            let result = inspect(&folder);
            // Restore only this test fixture for cleanup, never production paths.
            fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
            assert!(matches!(result, Err(OpenError::FolderUnavailable)));
        }
        assert!(fs::symlink_metadata(link).unwrap().file_type().is_symlink());
        assert!(child.is_dir());
    }

    #[test]
    fn saved_workspace_is_used_and_open_review_changes_no_project_or_preference_bytes() {
        let (_f, roots, folder) = fixture();
        fs::write(folder.join("student work.txt"), b"keep uncommitted work").unwrap();
        let before = fs::read(record_path(&roots)).unwrap();
        let reviewed = review_at(&roots).unwrap();
        assert_eq!(reviewed.path(), folder);
        assert!(reviewed.selection.fingerprint.is_some());
        reviewed.recheck_at(&roots).unwrap();
        assert_eq!(fs::read(record_path(&roots)).unwrap(), before);
        assert_eq!(
            fs::read(folder.join("student work.txt")).unwrap(),
            b"keep uncommitted work"
        );
    }

    #[test]
    fn absent_record_selects_only_original_default_without_creating_it_or_storage() {
        let f = Fixture::new();
        let roots = fixture_roots(&f);
        let selection = select(&roots).unwrap();
        let expected = if cfg!(windows) {
            PathBuf::from(r"C:\Development")
        } else {
            roots.profile.join("Development")
        };
        assert_eq!(selection.path, expected);
        assert!(selection.fingerprint.is_none());
        assert!(!roots.local_data.exists());
        assert_eq!(fs::read_dir(&roots.profile).unwrap().count(), 0);
    }

    #[test]
    fn disconnected_saved_folder_or_file_is_not_replaced_by_a_default() {
        let (_f, roots, folder) = fixture();
        fs::remove_dir(&folder).unwrap();
        let before = fs::read(record_path(&roots)).unwrap();
        assert!(matches!(
            review_at(&roots),
            Err(OpenError::FolderUnavailable)
        ));
        assert_eq!(select(&roots).unwrap().path, folder);
        assert!(!folder.exists());
        fs::write(&folder, b"this is a file, not a folder").unwrap();
        assert!(matches!(
            review_at(&roots),
            Err(OpenError::FolderUnavailable)
        ));
        assert_eq!(fs::read(&folder).unwrap(), b"this is a file, not a folder");
        assert_eq!(fs::read(record_path(&roots)).unwrap(), before);
    }

    #[test]
    fn invalid_record_never_falls_back_and_changed_revision_invalidates_open_review() {
        let (_f, roots, _folder) = fixture();
        let reviewed = review_at(&roots).unwrap();
        let path = record_path(&roots);
        let mut value: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        value["revision"] = serde_json::json!(2);
        let next = review_roots(&roots).unwrap();
        assert!(matches!(
            save_review(next, &serde_json::to_vec(&value).unwrap()),
            Ok(SaveOutcome::Committed(_))
        ));
        assert!(matches!(
            reviewed.recheck_at(&roots),
            Err(OpenError::Changed)
        ));
        fs::write(&path, b"invalid reference").unwrap();
        assert!(matches!(
            review_at(&roots),
            Err(OpenError::Preference(Unavailable::InvalidRecord))
        ));
        assert!(matches!(
            reviewed.recheck_at(&roots),
            Err(OpenError::Preference(Unavailable::InvalidRecord))
        ));
        assert_eq!(fs::read(path).unwrap(), b"invalid reference");
    }

    #[test]
    fn changed_account_data_root_does_not_reuse_an_earlier_open_review() {
        let (_f, roots, _folder) = fixture();
        let reviewed = review_at(&roots).unwrap();
        let other = Roots {
            profile: roots.profile.clone(),
            local_data: roots.profile.join("other data"),
        };
        assert!(matches!(
            reviewed.recheck_at(&other),
            Err(OpenError::Changed)
        ));
        assert!(!other.local_data.exists());
    }

    #[test]
    fn privileged_open_cannot_use_account_preferences() {
        if !platform::ordinary_user() {
            assert!(matches!(
                review(),
                Err(OpenError::Preference(Unavailable::NormalUserRequired))
            ));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn renamed_directory_and_linked_replacement_cannot_pass_final_open_check() {
        let (_f, roots, folder) = fixture();
        let reviewed = review_at(&roots).unwrap();
        let retained = folder.with_file_name("Retained workspace");
        fs::rename(&folder, &retained).unwrap();
        platform::create_private_directory(&folder).unwrap();
        assert!(matches!(
            reviewed.recheck_at(&roots),
            Err(OpenError::Changed)
        ));
        fs::remove_dir(&folder).unwrap();
        std::os::unix::fs::symlink(&retained, &folder).unwrap();
        assert!(matches!(
            review_at(&roots),
            Err(OpenError::FolderUnavailable)
        ));
        assert!(matches!(
            reviewed.recheck_at(&roots),
            Err(OpenError::FolderUnavailable)
        ));
    }

    #[cfg(windows)]
    #[test]
    fn reviewed_directory_stays_pinned_until_the_os_open_request() {
        let (_f, roots, folder) = fixture();
        let reviewed = review_at(&roots).unwrap();
        let retained = folder.with_file_name("Retained workspace");
        assert!(fs::rename(&folder, &retained).is_err());
        reviewed.recheck_at(&roots).unwrap();
        drop(reviewed);
        fs::rename(&folder, &retained).unwrap();
        assert!(matches!(
            review_at(&roots),
            Err(OpenError::FolderUnavailable)
        ));
    }
}
