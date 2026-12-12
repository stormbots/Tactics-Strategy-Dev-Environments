//! Read-only setup planning context; private staging is isolated in `staging`.
//! Neither interface is user approval, a Save ticket,
//! an execution permit, a Git check, or an atomic clone/create interface.
//! No caller paths or account roots are accepted by the public constructor.
use super::*;

pub mod selection;
pub mod staging;

#[derive(Debug)]
pub enum ReviewError {
    Preference(Unavailable),
    InvalidProjects,
    FolderUnavailable,
    ConflictingProjects,
    Changed,
}

impl std::fmt::Display for ReviewError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Preference(Unavailable::NormalUserRequired) =>
                "Open SDE without administrator privileges to review project locations.",
            Self::Preference(_) =>
                "SDE could not read your saved project locations. Create a support report before trying setup again. Your saved choices have not been changed.",
            Self::InvalidProjects =>
                "SDE could not read the project list for this setup. Create a support report. No project files have been changed.",
            Self::FolderUnavailable =>
                "SDE could not check a project location. Check that the drive is connected and you can open the folder, then review setup again. No project files have been changed.",
            Self::ConflictingProjects =>
                "Two projects use the same folder, or one project folder is inside another. Review the project locations before setup. Your folders and saved choices have not been changed.",
            Self::Changed =>
                "A project location changed after it was reviewed. Review the current locations before continuing setup. No new project work was started by this check.",
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Selection {
    workspace: PathBuf,
    fingerprint: Option<String>,
    projects: Vec<(String, PathBuf)>,
}

fn select(roots: &Roots, ids: &[&str]) -> Result<Selection, ReviewError> {
    let snapshot = match observe_roots(roots) {
        preferences::State::Unavailable(reason) => return Err(ReviewError::Preference(reason)),
        preferences::State::NotSaved => None,
        preferences::State::Saved(snapshot) => Some(snapshot),
    };
    let (workspace, fingerprint) = match &snapshot {
        None => (
            default_workspace(roots).map_err(ReviewError::Preference)?,
            None,
        ),
        Some(snapshot) => (
            PathBuf::from(snapshot.references().workspace()),
            Some(snapshot.fingerprint().into()),
        ),
    };
    let saved = snapshot.as_ref().map(|snapshot| snapshot.references());
    let projects = ids
        .iter()
        .map(|id| {
            let path = saved
                .and_then(|record| {
                    record
                        .projects()
                        .iter()
                        .find(|binding| binding.project_id() == *id)
                })
                .map(|binding| PathBuf::from(binding.path()))
                .unwrap_or_else(|| workspace.join(id));
            ((*id).to_string(), path)
        })
        .collect();
    Ok(Selection {
        workspace,
        fingerprint,
        projects,
    })
}

#[derive(Debug)]
struct Folder {
    path: PathBuf,
    file: File,
    identity: String,
}

impl Folder {
    fn inspect(path: &Path) -> Result<Self, ReviewError> {
        let (file, identity) =
            workspace::inspect(path).map_err(|_| ReviewError::FolderUnavailable)?;
        Ok(Self {
            path: path.into(),
            file,
            identity,
        })
    }

    fn recheck(&self) -> Result<(), ReviewError> {
        let fresh = Self::inspect(&self.path)?;
        if fresh.identity != self.identity
            || platform::identity(&self.file).map_err(|_| ReviewError::FolderUnavailable)?
                != self.identity
        {
            return Err(ReviewError::Changed);
        }
        Ok(())
    }
}

// Retain real parent identities: lexical path prefixes cannot distinguish
// aliases, mount points or Windows case variants. These remain observations on
// Unix; retained handles do not prevent rename there.
#[derive(Debug)]
struct Ancestry(Vec<std::sync::Arc<Folder>>);
// Bound the additional live native handles across the whole review.
const MAX_LAYOUT_ANCESTORS: usize = 512;
type Ancestors = std::collections::HashMap<PathBuf, std::sync::Arc<Folder>>;
impl Ancestry {
    fn inspect(path: &Path, cache: &mut Ancestors) -> Result<Self, ReviewError> {
        let mut folders = Vec::new();
        for parent in path.ancestors().skip(1) {
            let folder = if let Some(folder) = cache.get(parent) {
                std::sync::Arc::clone(folder)
            } else {
                if cache.len() >= MAX_LAYOUT_ANCESTORS {
                    return Err(ReviewError::FolderUnavailable);
                }
                let folder = std::sync::Arc::new(Folder::inspect(parent)?);
                cache.insert(parent.into(), std::sync::Arc::clone(&folder));
                folder
            };
            folders.push(folder);
        }
        Ok(Self(folders))
    }
    fn recheck(&self) -> Result<(), ReviewError> {
        for folder in &self.0 {
            folder.recheck()?;
        }
        Ok(())
    }
    fn contains(&self, identity: &str) -> bool {
        self.0.iter().any(|folder| folder.identity == identity)
    }
}

// Only absent leaves need name comparison; existing leaves are compared by
// actual native identity. Conservatively refuse Windows ordinal case aliases,
// including on volumes that opt into case-sensitive directories. IDs themselves
// remain exact and case-sensitive; this does not change binding selection.
fn same_leaf(first: &OsStr, second: &OsStr) -> Result<bool, ReviewError> {
    #[cfg(not(windows))]
    {
        Ok(first == second)
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Globalization::{CompareStringOrdinal, CSTR_EQUAL};
        let first: Vec<u16> = first.encode_wide().collect();
        let second: Vec<u16> = second.encode_wide().collect();
        let compared = unsafe {
            CompareStringOrdinal(
                first.as_ptr(),
                first.len() as i32,
                second.as_ptr(),
                second.len() as i32,
                1,
            )
        };
        if compared == 0 {
            return Err(ReviewError::FolderUnavailable);
        }
        Ok(compared == CSTR_EQUAL)
    }
}

#[derive(Debug)]
enum Destination {
    Existing(Folder),
    // Only a missing leaf under an accessible, retained existing parent. A
    // disconnected drive or missing parent is not an empty clone destination.
    Absent(Folder),
}

/// Observed layout only. Existing does not mean a valid Git repository, and
/// Absent does not authorize mkdir, clone, install, overwrite or repair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DestinationState {
    Existing,
    Absent,
}

#[derive(Debug)]
pub struct Project {
    id: String,
    path: PathBuf,
    destination: Destination,
    ancestry: Ancestry,
}

impl Project {
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn state(&self) -> DestinationState {
        match self.destination {
            Destination::Existing(_) => DestinationState::Existing,
            Destination::Absent(_) => DestinationState::Absent,
        }
    }

    /// Read-only identity comparison for fixed working-root verifier output.
    pub fn matches_working_root(&self, reported: &Path) -> bool {
        match &self.destination {
            Destination::Existing(selected) => Folder::inspect(reported).is_ok_and(|fresh| {
                fresh.identity == selected.identity
                    && platform::identity(&selected.file).ok().as_ref() == Some(&selected.identity)
            }),
            _ => false,
        }
    }

    fn inspect(id: &str, path: &Path, cache: &mut Ancestors) -> Result<Self, ReviewError> {
        if !safe(path) {
            return Err(ReviewError::FolderUnavailable);
        }
        let destination = match fs::symlink_metadata(path) {
            Ok(_) => Destination::Existing(Folder::inspect(path)?),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let parent = path.parent().ok_or(ReviewError::FolderUnavailable)?;
                Destination::Absent(Folder::inspect(parent)?)
            }
            Err(_) => return Err(ReviewError::FolderUnavailable),
        };
        Ok(Self {
            id: id.into(),
            path: path.into(),
            destination,
            ancestry: Ancestry::inspect(path, cache)?,
        })
    }

    fn recheck(&self) -> Result<(), ReviewError> {
        self.ancestry.recheck()?;
        match &self.destination {
            Destination::Existing(folder) => folder.recheck(),
            Destination::Absent(parent) => {
                parent.recheck()?;
                match fs::symlink_metadata(&self.path) {
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                    Ok(_) => Err(ReviewError::Changed),
                    Err(_) => Err(ReviewError::FolderUnavailable),
                }
            }
        }
    }
}

// Check the whole frozen layout. A common Git directory is deliberately not
// inspected: related worktrees at distinct, non-nested locations stay distinct.
fn distinct_projects(projects: &[Project]) -> Result<(), ReviewError> {
    for (index, first) in projects.iter().enumerate() {
        for second in &projects[index + 1..] {
            let nested = match (&first.destination, &second.destination) {
                (Destination::Existing(a), Destination::Existing(b)) => {
                    a.identity == b.identity
                        || first.ancestry.contains(&b.identity)
                        || second.ancestry.contains(&a.identity)
                }
                (Destination::Existing(a), Destination::Absent(_)) => {
                    second.ancestry.contains(&a.identity)
                }
                (Destination::Absent(_), Destination::Existing(b)) => {
                    first.ancestry.contains(&b.identity)
                }
                (Destination::Absent(a), Destination::Absent(b)) => {
                    a.identity == b.identity
                        && same_leaf(
                            first
                                .path
                                .file_name()
                                .ok_or(ReviewError::FolderUnavailable)?,
                            second
                                .path
                                .file_name()
                                .ok_or(ReviewError::FolderUnavailable)?,
                        )?
                }
            };
            if nested {
                return Err(ReviewError::ConflictingProjects);
            }
        }
    }
    Ok(())
}

/// Native-only context: non-serializable, non-cloneable, and contains retained
/// folder handles. Caller must still obtain explicit approval, acquire normal
/// execution/safety guards, and use a destination-safe modifying interface.
/// Recheck is an observation, not an atomic filesystem lock on Unix; no caller
/// may turn `Absent` followed by ordinary `git clone` into an overwrite permit.
#[derive(Debug)]
pub struct Review {
    roots: Roots,
    selection: Selection,
    profile: Folder,
    source_anchor: Folder,
    workspace: Folder,
    projects: Vec<Project>,
}

impl Review {
    pub fn workspace(&self) -> &Path {
        &self.selection.workspace
    }
    pub fn projects(&self) -> &[Project] {
        &self.projects
    }
    /// Content binding only, never an execution or Save permit.
    pub fn reference_fingerprint(&self) -> Option<&str> {
        self.selection.fingerprint.as_deref()
    }

    pub fn recheck(&self) -> Result<(), ReviewError> {
        if !platform::ordinary_user() {
            return Err(ReviewError::Preference(Unavailable::NormalUserRequired));
        }
        self.recheck_at(&roots().map_err(ReviewError::Preference)?)
    }

    fn recheck_at(&self, roots: &Roots) -> Result<(), ReviewError> {
        let ids: Vec<&str> = self
            .projects
            .iter()
            .map(|project| project.id.as_str())
            .collect();
        if roots != &self.roots || select(roots, &ids)? != self.selection {
            return Err(ReviewError::Changed);
        }
        self.profile.recheck()?;
        self.source_anchor.recheck()?;
        self.workspace.recheck()?;
        for project in &self.projects {
            project.recheck()?;
        }
        distinct_projects(&self.projects)?;
        // Do not return a coherent review from independently stale observations.
        if select(roots, &ids)? != self.selection {
            return Err(ReviewError::Changed);
        }
        Ok(())
    }
}

fn review_at(roots: &Roots, ids: &[&str]) -> Result<Review, ReviewError> {
    let mut unique = std::collections::HashSet::new();
    if ids.len() > crate::project_references::configuration::MAX_ROWS
        || ids
            .iter()
            .any(|id| !crate::project_references::project_id(id) || !unique.insert(*id))
    {
        return Err(ReviewError::InvalidProjects);
    }
    let selection = select(roots, ids)?;
    let profile = Folder::inspect(&roots.profile)?;
    let source_anchor = Folder::inspect(&plan(roots).map_err(ReviewError::Preference)?.anchor)?;
    let workspace = Folder::inspect(&selection.workspace)?;
    let mut ancestors = Ancestors::new();
    let projects = selection
        .projects
        .iter()
        .map(|(id, path)| Project::inspect(id, path, &mut ancestors))
        .collect::<Result<Vec<_>, _>>()?;
    let reviewed = Review {
        roots: roots.clone(),
        selection,
        profile,
        source_anchor,
        workspace,
        projects,
    };
    reviewed.recheck_at(roots)?;
    Ok(reviewed)
}

/// IDs come from the trusted setup configuration and match saved bindings
/// exactly, including case. Unbound IDs resolve only beneath the selected
/// workspace. No source/default fallback is allowed after a read failure.
/// Workspace and parents must already exist; creation is a separate operation.
/// This API has no CLI, IPC command, serialized token, root or path override.
pub fn review(project_ids: &[&str]) -> Result<Review, ReviewError> {
    if !platform::ordinary_user() {
        return Err(ReviewError::Preference(Unavailable::NormalUserRequired));
    }
    review_at(&roots().map_err(ReviewError::Preference)?, project_ids)
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Fixture;
    use super::super::tests::{fixture_roots, record_path};
    use super::*;

    // These are real filesystem layout observations, not preference-source or
    // operation-admission proofs. Existing review_at tests cover those gates.
    fn projects(paths: &[(&str, &Path)]) -> Vec<Project> {
        let mut cache = Ancestors::new();
        paths
            .iter()
            .map(|(id, path)| Project::inspect(id, path, &mut cache).unwrap())
            .collect()
    }

    #[test]
    fn destination_layout_refuses_two_ids_for_one_existing_or_absent_folder() {
        let f = tempfile::tempdir().unwrap();
        let existing = f.path().join("Existing 学生");
        fs::create_dir(&existing).unwrap();
        let sentinel = existing.join("dirty work.txt");
        fs::write(&sentinel, b"keep dirty work").unwrap();
        let git = existing.join(".git");
        fs::write(&git, b"gitdir: unchanged worktree metadata").unwrap();
        for path in [&existing, &f.path().join("Not created")] {
            assert!(matches!(
                distinct_projects(&projects(&[("Course", path), ("Other", path)])),
                Err(ReviewError::ConflictingProjects)
            ));
        }
        assert_eq!(fs::read(sentinel).unwrap(), b"keep dirty work");
        assert_eq!(
            fs::read(git).unwrap(),
            b"gitdir: unchanged worktree metadata"
        );
        assert!(!f.path().join("Not created").exists());
    }

    #[test]
    fn destination_layout_refuses_nested_existing_and_missing_targets_in_either_order() {
        let f = tempfile::tempdir().unwrap();
        let outer = f.path().join("Outer");
        let inner = outer.join("Inner");
        fs::create_dir(&outer).unwrap();
        fs::create_dir(&inner).unwrap();
        let missing = inner.join("Missing");
        for child in [&inner, &missing] {
            for paths in [
                vec![("A", outer.as_path()), ("B", child.as_path())],
                vec![("B", child.as_path()), ("A", outer.as_path())],
            ] {
                assert!(matches!(
                    distinct_projects(&projects(&paths)),
                    Err(ReviewError::ConflictingProjects)
                ));
            }
        }
        assert!(!missing.exists());
        assert_eq!(fs::read_dir(&inner).unwrap().count(), 0);
    }

    #[test]
    fn destination_layout_keeps_distinct_clones_and_related_worktrees_separate() {
        let f = tempfile::tempdir().unwrap();
        let first = f.path().join("Course");
        let second = f.path().join("Course-other");
        fs::create_dir(&first).unwrap();
        fs::create_dir(&second).unwrap();
        let metadata = b"gitdir: same shared metadata is not folder identity";
        for path in [&first, &second] {
            fs::write(path.join(".git"), metadata).unwrap();
        }
        let absent = f.path().join("Course-new");
        let inspected = projects(&[("Course", &first), ("Other", &second), ("New", &absent)]);
        distinct_projects(&inspected).unwrap();
        for project in &inspected {
            project.recheck().unwrap();
        }
        for path in [&first, &second] {
            assert_eq!(fs::read(path.join(".git")).unwrap(), metadata);
        }
        assert!(!absent.exists());
    }

    #[test]
    fn destination_layout_shares_and_bounds_retained_parent_handles() {
        let f = tempfile::tempdir().unwrap();
        let mut cache = Ancestors::new();
        let first = Ancestry::inspect(&f.path().join("A"), &mut cache).unwrap();
        let count = cache.len();
        let second = Ancestry::inspect(&f.path().join("B"), &mut cache).unwrap();
        assert_eq!(cache.len(), count);
        assert!(std::sync::Arc::ptr_eq(&first.0[0], &second.0[0]));
        // Reach the handle limit using real distinct folders, while common
        // ancestors stay shared. No project leaf is created by inspection.
        while cache.len() < MAX_LAYOUT_ANCESTORS {
            let parent = f.path().join(format!("Parent-{}", cache.len()));
            fs::create_dir(&parent).unwrap();
            Ancestry::inspect(&parent.join("Not created"), &mut cache).unwrap();
            assert!(!parent.join("Not created").exists());
        }
        let new_parent = f.path().join("New parent");
        fs::create_dir(&new_parent).unwrap();
        assert!(matches!(
            Ancestry::inspect(&new_parent.join("Child"), &mut cache),
            Err(ReviewError::FolderUnavailable)
        ));
        assert!(!new_parent.join("Child").exists());
        // A full cache can still reuse existing observations without new handles.
        Ancestry::inspect(&f.path().join("C"), &mut cache).unwrap();
    }

    #[test]
    fn destination_layout_absent_case_policy_preserves_exact_ids() {
        let f = tempfile::tempdir().unwrap();
        let upper = f.path().join("École");
        let lower = f.path().join("école");
        let inspected = projects(&[("Course", &upper), ("course", &lower)]);
        assert_eq!(inspected[0].id(), "Course");
        assert_eq!(inspected[1].id(), "course");
        #[cfg(windows)]
        assert!(matches!(
            distinct_projects(&inspected),
            Err(ReviewError::ConflictingProjects)
        ));
        #[cfg(not(windows))]
        distinct_projects(&inspected).unwrap();
        assert!(!upper.exists() && !lower.exists());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn destination_layout_rejects_replaced_ancestor_even_when_leaf_identity_is_retained() {
        let f = tempfile::tempdir().unwrap();
        let parent = f.path().join("Parent");
        let leaf = parent.join("Leaf");
        fs::create_dir(&parent).unwrap();
        fs::create_dir(&leaf).unwrap();
        fs::write(leaf.join("work.txt"), b"keep work").unwrap();
        let inspected = projects(&[("A", &leaf)]);
        let old = f.path().join("Old parent");
        fs::rename(&parent, &old).unwrap();
        fs::create_dir(&parent).unwrap();
        fs::rename(old.join("Leaf"), &leaf).unwrap();
        let fresh = Folder::inspect(&leaf).unwrap();
        match &inspected[0].destination {
            Destination::Existing(retained) => assert_eq!(retained.identity, fresh.identity),
            _ => panic!("Existing fixture lost its native identity"),
        }
        assert!(inspected[0].recheck().is_err());
        assert_eq!(fs::read(leaf.join("work.txt")).unwrap(), b"keep work");
    }

    pub(super) fn fixture() -> (Fixture, Roots, PathBuf, PathBuf) {
        let f = Fixture::new();
        let roots = fixture_roots(&f);
        let workspace = roots.profile.join("Workspace 学生");
        let bound = roots.profile.join("Other clone with spaces");
        platform::create_private_directory(&workspace).unwrap();
        platform::create_private_directory(&bound).unwrap();
        fs::write(bound.join("student work.txt"), b"keep dirty work").unwrap();
        fs::write(bound.join(".git"), b"gitdir: retained-worktree-metadata").unwrap();
        let mut record: serde_json::Value = serde_json::from_slice(&f.bytes()).unwrap();
        record["workspace"] = serde_json::json!(workspace.to_str().unwrap());
        record["projects"] = serde_json::json!([
            {"projectId": "Course", "path": bound.to_str().unwrap()}
        ]);
        assert!(matches!(
            save_review(
                review_roots(&roots).unwrap(),
                &serde_json::to_vec(&record).unwrap()
            ),
            Ok(SaveOutcome::Committed(_))
        ));
        (f, roots, workspace, bound)
    }

    #[test]
    fn saved_conflicting_bindings_are_refused_without_rewriting_choices_or_project_bytes() {
        let (_f, roots, _workspace, bound) = fixture();
        let mut record: serde_json::Value =
            serde_json::from_slice(&fs::read(record_path(&roots)).unwrap()).unwrap();
        record["revision"] = serde_json::json!(2);
        record["projects"] = serde_json::json!([
            {"projectId":"Course", "path":bound.to_str().unwrap()},
            {"projectId":"Other", "path":bound.to_str().unwrap()}
        ]);
        assert!(matches!(
            save_review(
                review_roots(&roots).unwrap(),
                &serde_json::to_vec(&record).unwrap()
            ),
            Ok(SaveOutcome::Committed(_))
        ));
        let before = fs::read(record_path(&roots)).unwrap();
        assert!(matches!(
            review_at(&roots, &["Course", "Other"]),
            Err(ReviewError::ConflictingProjects)
        ));
        assert_eq!(fs::read(record_path(&roots)).unwrap(), before);
        assert_eq!(
            fs::read(bound.join("student work.txt")).unwrap(),
            b"keep dirty work"
        );
        assert_eq!(
            fs::read(bound.join(".git")).unwrap(),
            b"gitdir: retained-worktree-metadata"
        );
        // A binding for another configured project is not silently merged into
        // this one, and data-only preference storage remains unchanged.
        review_at(&roots, &["Course"])
            .unwrap()
            .recheck_at(&roots)
            .unwrap();
    }

    #[test]
    fn saved_review_binds_exact_ids_and_cancel_changes_no_student_or_record_bytes() {
        let (_f, roots, workspace, bound) = fixture();
        let before = fs::read(record_path(&roots)).unwrap();
        let reviewed = review_at(&roots, &["Course", "course", "New-project"]).unwrap();
        assert_eq!(reviewed.workspace(), workspace);
        assert_eq!(reviewed.projects()[0].id(), "Course");
        assert_eq!(reviewed.projects()[0].path(), bound);
        assert_eq!(reviewed.projects()[0].state(), DestinationState::Existing);
        assert_eq!(reviewed.projects()[1].path(), workspace.join("course"));
        assert_eq!(reviewed.projects()[2].state(), DestinationState::Absent);
        reviewed.recheck_at(&roots).unwrap();
        drop(reviewed);
        assert_eq!(fs::read(record_path(&roots)).unwrap(), before);
        assert_eq!(
            fs::read(bound.join("student work.txt")).unwrap(),
            b"keep dirty work"
        );
        assert_eq!(
            fs::read(bound.join(".git")).unwrap(),
            b"gitdir: retained-worktree-metadata"
        );
        assert_eq!(fs::read_dir(&workspace).unwrap().count(), 0);
        // A plain directory is observation evidence, not a successful Git check.
    }

    #[test]
    fn new_destination_or_file_requires_review_again_without_removing_it() {
        let (_f, roots, workspace, _bound) = fixture();
        let reviewed = review_at(&roots, &["new"]).unwrap();
        let target = workspace.join("new");
        fs::write(&target, b"student created this after review").unwrap();
        assert!(matches!(
            reviewed.recheck_at(&roots),
            Err(ReviewError::Changed)
        ));
        assert!(matches!(
            review_at(&roots, &["new"]),
            Err(ReviewError::FolderUnavailable)
        ));
        assert_eq!(
            fs::read(&target).unwrap(),
            b"student created this after review"
        );
        fs::remove_file(&target).unwrap();
        platform::create_private_directory(&target).unwrap();
        assert!(matches!(
            reviewed.recheck_at(&roots),
            Err(ReviewError::Changed)
        ));
        let fresh = review_at(&roots, &["new"]).unwrap();
        assert_eq!(fresh.projects()[0].state(), DestinationState::Existing);
        fresh.recheck_at(&roots).unwrap();
    }

    #[test]
    fn changed_revision_and_invalid_record_never_rebind_an_earlier_review() {
        let (_f, roots, workspace, _bound) = fixture();
        let reviewed = review_at(&roots, &["Course"]).unwrap();
        let mut record: serde_json::Value =
            serde_json::from_slice(&fs::read(record_path(&roots)).unwrap()).unwrap();
        record["revision"] = serde_json::json!(2);
        record["projects"] = serde_json::json!([]);
        assert!(matches!(
            save_review(
                review_roots(&roots).unwrap(),
                &serde_json::to_vec(&record).unwrap()
            ),
            Ok(SaveOutcome::Committed(_))
        ));
        assert!(matches!(
            reviewed.recheck_at(&roots),
            Err(ReviewError::Changed)
        ));
        fs::write(record_path(&roots), b"unreadable record format").unwrap();
        assert!(matches!(
            reviewed.recheck_at(&roots),
            Err(ReviewError::Preference(Unavailable::InvalidRecord))
        ));
        assert!(matches!(
            review_at(&roots, &["Course"]),
            Err(ReviewError::Preference(Unavailable::InvalidRecord))
        ));
        assert!(!workspace.join("Course").exists());
        assert_eq!(
            fs::read(record_path(&roots)).unwrap(),
            b"unreadable record format"
        );
    }

    #[test]
    fn identical_record_bytes_in_a_different_file_generation_invalidate_review() {
        let (_f, roots, _workspace, _bound) = fixture();
        let reviewed = review_at(&roots, &["Course"]).unwrap();
        let path = record_path(&roots);
        let before = fs::read(&path).unwrap();
        // Keep the prior object alive so inode/file-ID reuse cannot mask change.
        fs::rename(&path, path.with_extension("retained")).unwrap();
        let mut replacement = platform::create_private(&path).unwrap();
        std::io::Write::write_all(&mut replacement, &before).unwrap();
        drop(replacement);
        assert!(matches!(
            reviewed.recheck_at(&roots),
            Err(ReviewError::Changed)
        ));
        assert_eq!(fs::read(path).unwrap(), before);
    }

    #[test]
    fn changed_account_roots_and_unavailable_storage_do_not_fall_back() {
        let (_f, roots, workspace, _bound) = fixture();
        let reviewed = review_at(&roots, &["Course"]).unwrap();
        let other = Roots {
            profile: roots.profile.clone(),
            local_data: roots.profile.join("other-data"),
        };
        assert!(matches!(
            reviewed.recheck_at(&other),
            Err(ReviewError::Changed)
        ));
        // Missing data under the profile is valid first use, not a disconnected
        // external location. Keep that distinction explicit in this fixture.
        assert!(matches!(
            observe_roots(&other),
            preferences::State::NotSaved
        ));
        assert!(!other.local_data.exists());
        let redirected = Roots {
            profile: roots.profile.clone(),
            local_data: roots.profile.with_file_name("disconnected-data"),
        };
        assert!(matches!(
            observe_roots(&redirected),
            preferences::State::Unavailable(Unavailable::Storage)
        ));
        assert!(matches!(
            review_at(&redirected, &["Course"]),
            Err(ReviewError::Preference(Unavailable::Storage))
        ));
        assert!(!workspace.join("Course").exists());
        assert!(!redirected.local_data.exists());
    }

    #[test]
    fn missing_workspace_or_project_parent_is_not_an_empty_clone_destination() {
        let (_f, roots, workspace, _bound) = fixture();
        let mut record: serde_json::Value =
            serde_json::from_slice(&fs::read(record_path(&roots)).unwrap()).unwrap();
        record["revision"] = serde_json::json!(2);
        record["projects"][0]["path"] = serde_json::json!(roots
            .profile
            .join("disconnected")
            .join("Course")
            .to_str()
            .unwrap());
        assert!(matches!(
            save_review(
                review_roots(&roots).unwrap(),
                &serde_json::to_vec(&record).unwrap()
            ),
            Ok(SaveOutcome::Committed(_))
        ));
        let before = fs::read(record_path(&roots)).unwrap();
        assert!(matches!(
            review_at(&roots, &["Course"]),
            Err(ReviewError::FolderUnavailable)
        ));
        assert!(!roots.profile.join("disconnected").exists());
        fs::remove_dir(&workspace).unwrap();
        assert!(matches!(
            review_at(&roots, &[]),
            Err(ReviewError::FolderUnavailable)
        ));
        assert!(!workspace.exists());
        assert_eq!(fs::read(record_path(&roots)).unwrap(), before);
    }

    #[test]
    fn project_configuration_is_bounded_and_cannot_supply_paths_or_duplicate_ids() {
        // Invalid configuration is rejected before any native root lookup or
        // folder access, so this does not need an accessible account fixture.
        let roots = Roots {
            profile: PathBuf::new(),
            local_data: PathBuf::new(),
        };
        for ids in [
            vec![".."],
            vec!["a/b"],
            vec!["a\\b"],
            vec![""],
            vec!["A", "A"],
            vec!["C:\\path"],
            vec!["x|y"],
            vec!["id"; 65],
        ] {
            assert!(matches!(
                review_at(&roots, &ids),
                Err(ReviewError::InvalidProjects)
            ));
        }
    }

    #[test]
    fn configuration_scope_rejects_257_distinct_ids_before_native_source_lookup() {
        let ids: Vec<String> = (0..257).map(|i| format!("project-{i}")).collect();
        let borrowed: Vec<&str> = ids.iter().map(String::as_str).collect();
        let roots = Roots {
            profile: PathBuf::new(),
            local_data: PathBuf::new(),
        };
        assert!(matches!(
            review_at(&roots, &borrowed),
            Err(ReviewError::InvalidProjects)
        ));
    }
    #[test]
    fn configured_256_project_scope_does_not_reduce_saved_binding_format_bound() {
        let (_f, roots, workspace, _) = fixture();
        let ids: Vec<String> = (0..256).map(|i| format!("project-{i}")).collect();
        let borrowed: Vec<&str> = ids.iter().map(String::as_str).collect();
        let reviewed = review_at(&roots, &borrowed).unwrap();
        assert_eq!(reviewed.projects().len(), 256);
        reviewed.recheck_at(&roots).unwrap();
        assert_eq!(crate::project_references::MAX_PROJECTS, 64);
        assert_eq!(fs::read_dir(workspace).unwrap().count(), 0);
    }

    #[test]
    fn privileged_review_cannot_use_account_preferences() {
        if !platform::ordinary_user() {
            assert!(matches!(
                review(&[]),
                Err(ReviewError::Preference(Unavailable::NormalUserRequired))
            ));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn confirmed_default_is_captured_without_creating_storage_or_projects() {
        let f = Fixture::new();
        let roots = fixture_roots(&f);
        let workspace = roots.profile.join("Development");
        assert!(matches!(
            review_at(&roots, &["Course"]),
            Err(ReviewError::FolderUnavailable)
        ));
        assert!(!workspace.exists());
        platform::create_private_directory(&workspace).unwrap();
        let reviewed = review_at(&roots, &["Course"]).unwrap();
        assert_eq!(reviewed.workspace(), workspace);
        assert_eq!(reviewed.projects()[0].path(), workspace.join("Course"));
        assert_eq!(reviewed.projects()[0].state(), DestinationState::Absent);
        reviewed.recheck_at(&roots).unwrap();
        // A newly saved choice, even choosing this same default, needs review.
        let mut record: serde_json::Value = serde_json::from_slice(&f.bytes()).unwrap();
        record["workspace"] = serde_json::json!(workspace.to_str().unwrap());
        assert!(matches!(
            save_review(
                review_roots(&roots).unwrap(),
                &serde_json::to_vec(&record).unwrap()
            ),
            Ok(SaveOutcome::Committed(_))
        ));
        assert!(matches!(
            reviewed.recheck_at(&roots),
            Err(ReviewError::Changed)
        ));
        assert_eq!(fs::read_dir(workspace).unwrap().count(), 0);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn replaced_project_or_parent_and_symlinks_invalidate_context() {
        let (_f, roots, workspace, bound) = fixture();
        let reviewed = review_at(&roots, &["Course", "new"]).unwrap();
        let retained = bound.with_file_name("retained clone");
        fs::rename(&bound, &retained).unwrap();
        platform::create_private_directory(&bound).unwrap();
        assert!(matches!(
            reviewed.recheck_at(&roots),
            Err(ReviewError::Changed)
        ));
        fs::remove_dir(&bound).unwrap();
        std::os::unix::fs::symlink(&retained, &bound).unwrap();
        assert!(matches!(
            review_at(&roots, &["Course"]),
            Err(ReviewError::FolderUnavailable)
        ));
        let reviewed = review_at(&roots, &["new"]).unwrap();
        let old_workspace = workspace.with_file_name("retained workspace");
        fs::rename(&workspace, &old_workspace).unwrap();
        platform::create_private_directory(&workspace).unwrap();
        assert!(matches!(
            reviewed.recheck_at(&roots),
            Err(ReviewError::Changed)
        ));
        assert!(!workspace.join("new").exists());
        assert_eq!(
            fs::read(retained.join("student work.txt")).unwrap(),
            b"keep dirty work"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn unreadable_project_is_incomplete_and_no_permissions_are_repaired() {
        use std::os::unix::fs::PermissionsExt;
        let (_f, roots, _workspace, bound) = fixture();
        if platform::ordinary_user() {
            fs::set_permissions(&bound, fs::Permissions::from_mode(0o000)).unwrap();
            let result = review_at(&roots, &["Course"]);
            let mode = fs::symlink_metadata(&bound).unwrap().permissions().mode() & 0o777;
            // Restore this test's own folder only, to permit fixture cleanup.
            fs::set_permissions(&bound, fs::Permissions::from_mode(0o700)).unwrap();
            assert!(matches!(result, Err(ReviewError::FolderUnavailable)));
            assert_eq!(mode, 0);
        }
        assert_eq!(
            fs::read(bound.join("student work.txt")).unwrap(),
            b"keep dirty work"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn replaced_first_use_source_anchor_invalidates_default_review() {
        let f = Fixture::new();
        let roots = fixture_roots(&f);
        // Explicit fixture setup only: production review never creates storage.
        platform::create_private_directory(&roots.profile.join(".local")).unwrap();
        platform::create_private_directory(&roots.local_data).unwrap();
        platform::create_private_directory(&roots.profile.join("Development")).unwrap();
        let reviewed = review_at(&roots, &["Course"]).unwrap();
        let retained = roots.local_data.with_file_name("retained-data");
        fs::rename(&roots.local_data, &retained).unwrap();
        platform::create_private_directory(&roots.local_data).unwrap();
        assert!(matches!(
            observe_roots(&roots),
            preferences::State::NotSaved
        ));
        assert!(matches!(
            reviewed.recheck_at(&roots),
            Err(ReviewError::Changed)
        ));
        assert!(!roots.profile.join("Development").join("Course").exists());
    }

    #[cfg(windows)]
    #[test]
    fn native_directory_handles_pin_existing_projects_and_missing_destination_parents() {
        let (_f, roots, workspace, bound) = fixture();
        let reviewed = review_at(&roots, &["Course", "new"]).unwrap();
        assert!(fs::rename(&bound, bound.with_file_name("retained clone")).is_err());
        assert!(fs::rename(&workspace, workspace.with_file_name("retained workspace")).is_err());
        reviewed.recheck_at(&roots).unwrap();
        drop(reviewed);
        fs::rename(&bound, bound.with_file_name("retained clone")).unwrap();
        fs::rename(&workspace, workspace.with_file_name("retained workspace")).unwrap();
    }
}
