//! Candidate inspection and explicit reference-only Save for the GUI controller.
//! Retained native objects, not browser paths, bind the one-use decision.
use super::*;

#[derive(Debug)]
pub enum SelectionError {
    NormalUserRequired,
    Record(SaveError),
    Folder(ReviewError),
    Configuration,
    Changed,
}
impl std::fmt::Display for SelectionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NormalUserRequired => "Open SDE without administrator privileges to choose project locations.",
            Self::Folder(_) => "SDE could not confirm one of these folders. Check that you can open it, then review the locations again. Your saved choice has not been changed.",
            Self::Configuration => "The project list could not be confirmed. Review the current locations again. Your saved choice has not been changed.",
            Self::Changed => "A folder or saved choice changed during review. Review the current locations again before saving.",
            Self::Record(SaveError::InvalidRecord) => "SDE could not use this choice. Use supported local folder paths and review the locations again.",
            Self::Record(SaveError::Busy) => "Another location choice is being saved. Check the current saved locations when it finishes, then review again.",
            Self::Record(_) => "SDE could not read or save this location choice. Check the current saved locations or create a support report.",
        })
    }
}

/// Not Clone/Serialize/Deserialize. No project writes or execution authority.
/// Project states describe plain folders only, not Git or course identity.
pub struct Choice {
    roots: Roots,
    source: Option<String>,
    storage: super::super::Review,
    configuration: configuration::Snapshot,
    bytes: Vec<u8>,
    workspace: Folder,
    workspace_ancestry: Ancestry,
    projects: Vec<Project>,
    // Changed/new explicit choices are inspected. An unchanged inactive binding
    // stays data; it must not become a required-project or access finding.
    binding_folders: Vec<(String, Folder, Ancestry)>,
}
impl Choice {
    pub fn workspace(&self) -> &Path {
        &self.workspace.path
    }
    pub fn projects(&self) -> &[Project] {
        &self.projects
    }
    /// Compare fixed verifier output against the held object, not path spelling.
    /// This is evidence only; it cannot authorize a project or reference write.
    pub fn matches_working_root(&self, project_id: &str, reported: &Path) -> bool {
        self.projects
            .iter()
            .find(|project| project.id() == project_id)
            .is_some_and(|project| project.matches_working_root(reported))
    }

    pub fn recheck(&self) -> Result<(), SelectionError> {
        if !platform::ordinary_user() {
            return Err(SelectionError::NormalUserRequired);
        }
        self.recheck_at(&roots().map_err(|_| SelectionError::Changed)?)
    }
    fn folders_and_configuration(&self) -> Result<(), SelectionError> {
        self.configuration
            .recheck_at()
            .map_err(|_| SelectionError::Configuration)?;
        self.workspace_ancestry
            .recheck()
            .map_err(SelectionError::Folder)?;
        self.workspace.recheck().map_err(SelectionError::Folder)?;
        for (_, folder, ancestry) in &self.binding_folders {
            ancestry.recheck().map_err(SelectionError::Folder)?;
            folder.recheck().map_err(SelectionError::Folder)?;
        }
        for project in &self.projects {
            project.recheck().map_err(SelectionError::Folder)?;
        }
        distinct_projects(&self.projects).map_err(SelectionError::Folder)?;
        self.configuration
            .recheck_at()
            .map_err(|_| SelectionError::Configuration)
    }
    fn recheck_at(&self, current: &Roots) -> Result<(), SelectionError> {
        if current != &self.roots || source(current)? != self.source {
            return Err(SelectionError::Changed);
        }
        self.folders_and_configuration()?;
        if source(current)? != self.source {
            return Err(SelectionError::Changed);
        }
        Ok(())
    }
    /// Call only for the explicit matching user decision. Writes only private
    /// preference storage through the existing revision/CAS and Save gate.
    /// Success never certifies project readiness; fresh follow-up stays required.
    pub fn save(self) -> Result<SaveOutcome, SelectionError> {
        if !platform::ordinary_user() {
            return Err(SelectionError::NormalUserRequired);
        }
        let current = roots().map_err(|_| SelectionError::Changed)?;
        self.save_at(&current)
    }
    fn save_at(self, current: &Roots) -> Result<SaveOutcome, SelectionError> {
        self.save_at_using(current, super::super::save_current)
    }
    fn save_at_using(
        self,
        current: &Roots,
        write: impl FnOnce(super::super::Review, &[u8], &Roots) -> Result<SaveOutcome, SaveError>,
    ) -> Result<SaveOutcome, SelectionError> {
        self.recheck_at(current)?;
        let Choice {
            roots: _,
            source: _,
            storage,
            configuration,
            bytes,
            workspace,
            workspace_ancestry,
            projects,
            binding_folders,
        } = self;
        let outcome = write(storage, &bytes, current).map_err(SelectionError::Record)?;
        // A late change cannot turn a committed/uncertain write into an error
        // claiming nothing changed, nor erase a durability-uncertain outcome.
        let checked = || -> Result<(), SelectionError> {
            configuration
                .recheck_at()
                .map_err(|_| SelectionError::Configuration)?;
            workspace_ancestry
                .recheck()
                .map_err(SelectionError::Folder)?;
            workspace.recheck().map_err(SelectionError::Folder)?;
            for (_, folder, ancestry) in &binding_folders {
                ancestry.recheck().map_err(SelectionError::Folder)?;
                folder.recheck().map_err(SelectionError::Folder)?;
            }
            for project in &projects {
                project.recheck().map_err(SelectionError::Folder)?;
            }
            Ok(())
        };
        match outcome {
            SaveOutcome::Committed(_) if checked().is_err() => {
                Ok(SaveOutcome::CommittedButObservationUnavailable)
            }
            other => Ok(other),
        }
    }
}
fn source(current: &Roots) -> Result<Option<String>, SelectionError> {
    match observe_roots(current) {
        preferences::State::NotSaved => Ok(None),
        preferences::State::Saved(snapshot) => Ok(Some(snapshot.fingerprint().into())),
        preferences::State::Unavailable(_) => Err(SelectionError::Changed),
    }
}

/// Backend is native application-owned, not an IPC storage/config root override.
/// Proposed bytes use the existing bounded schema and exact next revision.
/// This neither creates chosen folders nor clones, scans drives or runs Git.
/// The caller must pair this directory evidence with the existing bounded actual
/// Git verifier where applicable, and must not enable Save before consumer gates.
pub fn inspect(backend: &Path, proposed: &[u8]) -> Result<Choice, SelectionError> {
    if !platform::ordinary_user() {
        return Err(SelectionError::NormalUserRequired);
    }
    let current = roots().map_err(|_| SelectionError::Changed)?;
    let config = configuration::capture(backend).map_err(|_| SelectionError::Configuration)?;
    inspect_at(&current, config, proposed)
}
fn inspect_at(
    current: &Roots,
    configuration: configuration::Snapshot,
    proposed: &[u8],
) -> Result<Choice, SelectionError> {
    let before = source(current)?;
    let storage = review_roots(current).map_err(SelectionError::Record)?;
    let record = decode(proposed, current_platform())
        .map_err(|_| SelectionError::Record(SaveError::InvalidRecord))?;
    if record.revision() != storage.next_revision() {
        return Err(SelectionError::Changed);
    }
    let workspace =
        Folder::inspect(Path::new(record.workspace())).map_err(SelectionError::Folder)?;
    let mut cache = Ancestors::new();
    let workspace_ancestry =
        Ancestry::inspect(&workspace.path, &mut cache).map_err(SelectionError::Folder)?;
    let mut binding_folders = Vec::new();
    let previous = match observe_roots(current) {
        preferences::State::Saved(snapshot) => snapshot
            .references()
            .projects()
            .iter()
            .map(|binding| (binding.project_id().to_string(), binding.path().to_string()))
            .collect::<Vec<_>>(),
        _ => Vec::new(),
    };
    for binding in record.projects() {
        let active = configuration
            .projects()
            .iter()
            .any(|project| project.id() == binding.project_id());
        let unchanged = previous
            .iter()
            .any(|(id, path)| id == binding.project_id() && path == binding.path());
        if !active && unchanged {
            continue;
        }
        let folder = Folder::inspect(Path::new(binding.path())).map_err(SelectionError::Folder)?;
        let ancestry =
            Ancestry::inspect(&folder.path, &mut cache).map_err(SelectionError::Folder)?;
        binding_folders.push((binding.project_id().into(), folder, ancestry));
    }
    let mut projects = Vec::new();
    for configured in configuration.projects() {
        let path = record
            .projects()
            .iter()
            .find(|binding| binding.project_id() == configured.id())
            .map(|binding| PathBuf::from(binding.path()))
            .unwrap_or_else(|| workspace.path.join(configured.id()));
        projects.push(
            Project::inspect(configured.id(), &path, &mut cache).map_err(SelectionError::Folder)?,
        );
    }
    distinct_projects(&projects).map_err(SelectionError::Folder)?;
    let result = Choice {
        roots: current.clone(),
        source: before,
        storage,
        configuration,
        bytes: proposed.into(),
        workspace,
        workspace_ancestry,
        projects,
        binding_folders,
    };
    result.recheck_at(current)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::record_path;
    use super::super::tests::fixture;
    use super::*;
    fn config(directory: &Path) -> configuration::Snapshot {
        let primary = directory.join("selection.csv");
        let bytes: &[u8] = if cfg!(windows) {
            b"Name,Url,Folder\nCourse,https://example.invalid/course,Course\n"
        } else {
            b"name,url,branch,enabled\nCourse,https://example.invalid/course,,true\n"
        };
        fs::write(&primary, bytes).unwrap();
        configuration::capture_at(&primary, &directory.join("missing.csv")).unwrap()
    }
    fn proposal(roots: &Roots, workspace: &Path) -> Vec<u8> {
        let mut record: serde_json::Value =
            serde_json::from_slice(&fs::read(record_path(roots)).unwrap()).unwrap();
        record["revision"] = serde_json::json!(2);
        record["workspace"] = serde_json::json!(workspace.to_str().unwrap());
        serde_json::to_vec(&record).unwrap()
    }
    #[test]
    fn selection_native_inspection_and_cancel_preserve_record_and_project_bytes() {
        let (f, roots, _, bound) = fixture();
        let next = roots.profile.join("Next workspace 学生");
        platform::create_private_directory(&next).unwrap();
        let record_before = fs::read(record_path(&roots)).unwrap();
        let candidate = proposal(&roots, &next);
        let choice = inspect_at(&roots, config(&f.directory), &candidate).unwrap();
        assert_eq!(choice.workspace(), next);
        assert_eq!(choice.projects()[0].path(), bound);
        choice.recheck_at(&roots).unwrap();
        drop(choice);
        assert_eq!(fs::read(record_path(&roots)).unwrap(), record_before);
        assert_eq!(
            fs::read(bound.join("student work.txt")).unwrap(),
            b"keep dirty work"
        );
        assert_eq!(fs::read_dir(&next).unwrap().count(), 0);
    }
    #[test]
    fn selection_native_explicit_save_changes_only_reference_and_next_review_sees_choice() {
        let (f, roots, _, bound) = fixture();
        let next = roots.profile.join("Chosen workspace");
        platform::create_private_directory(&next).unwrap();
        let bytes = proposal(&roots, &next);
        let choice = inspect_at(&roots, config(&f.directory), &bytes).unwrap();
        assert!(matches!(
            choice.save_at(&roots),
            Ok(SaveOutcome::Committed(_))
        ));
        assert_eq!(fs::read(record_path(&roots)).unwrap(), bytes);
        assert_eq!(
            fs::read(bound.join("student work.txt")).unwrap(),
            b"keep dirty work"
        );
        assert_eq!(fs::read_dir(&next).unwrap().count(), 0);
        let saved = review_at(&roots, &["Course"]).unwrap();
        assert_eq!(saved.workspace(), next);
        assert_eq!(saved.projects()[0].path(), bound);
    }
    #[test]
    fn selection_native_newer_reference_and_missing_candidate_refuse_without_writes() {
        let (f, roots, workspace, bound) = fixture();
        let next = roots.profile.join("Candidate");
        platform::create_private_directory(&next).unwrap();
        let choice = inspect_at(&roots, config(&f.directory), &proposal(&roots, &next)).unwrap();
        let other = proposal(&roots, &workspace);
        assert!(matches!(
            save_review(review_roots(&roots).unwrap(), &other),
            Ok(SaveOutcome::Committed(_))
        ));
        assert!(matches!(
            choice.save_at(&roots),
            Err(SelectionError::Changed)
        ));
        assert_eq!(fs::read(record_path(&roots)).unwrap(), other);
        let missing = roots.profile.join("Missing must not be created");
        let mut bytes: serde_json::Value =
            serde_json::from_slice(&proposal(&roots, &missing)).unwrap();
        bytes["revision"] = serde_json::json!(3);
        assert!(inspect_at(
            &roots,
            config(&f.directory),
            &serde_json::to_vec(&bytes).unwrap()
        )
        .is_err());
        assert!(!missing.exists());
        assert_eq!(fs::read(record_path(&roots)).unwrap(), other);
        assert_eq!(
            fs::read(bound.join("student work.txt")).unwrap(),
            b"keep dirty work"
        );
    }
    #[test]
    fn selection_native_inactive_explicit_binding_is_not_silently_saved_without_inspection() {
        let (f, roots, workspace, _) = fixture();
        let before = fs::read(record_path(&roots)).unwrap();
        let missing = roots.profile.join("Unconfirmed inactive binding");
        let mut candidate: serde_json::Value =
            serde_json::from_slice(&proposal(&roots, &workspace)).unwrap();
        candidate["projects"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"projectId":"Inactive", "path":missing.to_str().unwrap()}));
        assert!(matches!(
            inspect_at(
                &roots,
                config(&f.directory),
                &serde_json::to_vec(&candidate).unwrap()
            ),
            Err(SelectionError::Folder(_))
        ));
        assert!(!missing.exists());
        assert_eq!(fs::read(record_path(&roots)).unwrap(), before);
    }
    #[test]
    fn selection_native_unchanged_inactive_binding_is_preserved_without_requiredness_or_access_failure(
    ) {
        let (f, roots, workspace, _) = fixture();
        let missing = roots.profile.join("Inactive project on unavailable drive");
        let mut record: serde_json::Value =
            serde_json::from_slice(&proposal(&roots, &workspace)).unwrap();
        record["projects"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"projectId":"Inactive","path":missing.to_str().unwrap()}));
        assert!(matches!(
            save_review(
                review_roots(&roots).unwrap(),
                &serde_json::to_vec(&record).unwrap()
            ),
            Ok(SaveOutcome::Committed(_))
        ));
        record["revision"] = serde_json::json!(3);
        let choice = inspect_at(
            &roots,
            config(&f.directory),
            &serde_json::to_vec(&record).unwrap(),
        )
        .unwrap();
        assert_eq!(choice.projects().len(), 1);
        assert_eq!(choice.projects()[0].id(), "Course");
        assert!(matches!(
            choice.save_at(&roots),
            Ok(SaveOutcome::Committed(_))
        ));
        let saved: serde_json::Value =
            serde_json::from_slice(&fs::read(record_path(&roots)).unwrap()).unwrap();
        assert_eq!(saved["projects"][1]["path"], missing.to_str().unwrap());
        assert!(!missing.exists());
    }
    #[test]
    fn selection_native_late_configuration_change_keeps_committed_reference_and_newer_config() {
        let (f, roots, workspace, bound) = fixture();
        let bytes = proposal(&roots, &workspace);
        let choice = inspect_at(&roots, config(&f.directory), &bytes).unwrap();
        let mut calls = 0;
        let outcome = choice
            .save_at_using(&roots, |storage, proposed, current| {
                calls += 1;
                let outcome = super::super::super::save_current(storage, proposed, current)?;
                fs::write(
                    f.directory.join("selection.csv"),
                    b"newer configuration must stay",
                )
                .unwrap();
                Ok(outcome)
            })
            .unwrap();
        assert!(matches!(
            outcome,
            SaveOutcome::CommittedButObservationUnavailable
        ));
        assert_eq!(calls, 1);
        assert_eq!(fs::read(record_path(&roots)).unwrap(), bytes);
        assert_eq!(
            fs::read(f.directory.join("selection.csv")).unwrap(),
            b"newer configuration must stay"
        );
        assert_eq!(
            fs::read(bound.join("student work.txt")).unwrap(),
            b"keep dirty work"
        );
    }
    #[test]
    fn selection_working_root_identity_never_accepts_a_sibling_clone_or_parent() {
        let f = tempfile::tempdir().unwrap();
        let selected = f.path().join("Selected");
        let other = f.path().join("Other clone");
        fs::create_dir(&selected).unwrap();
        fs::create_dir(&other).unwrap();
        let project = Project::inspect("Course", &selected, &mut Ancestors::new()).unwrap();
        assert!(project.matches_working_root(&selected));
        assert!(!project.matches_working_root(&other));
        assert!(!project.matches_working_root(f.path()));
        assert!(!project.matches_working_root(&f.path().join("Missing")));
    }
}
