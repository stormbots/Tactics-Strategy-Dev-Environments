//! Retained source context for the existing default-only GUI setup path.
//! Saved references remain refused. This grants no execution or path-write
//! authority and does not replace setup::Review or destination-safe creation.
use super::*;

#[derive(Debug)]
pub struct Review {
    roots: Roots,
    workspace: PathBuf,
    plan: Plan,
    anchor: File,
    profile: File,
    profile_identity: String,
}

impl Review {
    pub fn workspace(&self) -> &Path {
        &self.workspace
    }

    pub fn recheck(&self) -> Result<(), String> {
        if !platform::ordinary_user() {
            return Err(LegacySetupError::Unavailable(Unavailable::NormalUserRequired).to_string());
        }
        self.recheck_at(
            &roots().map_err(|reason| LegacySetupError::Unavailable(reason).to_string())?,
        )
    }

    fn recheck_at(&self, roots: &Roots) -> Result<(), String> {
        let changed =
            "Your workspace choice changed after review. Review setup again before continuing.";
        if roots != &self.roots
            || legacy_setup_default_at(roots).map_err(|e| e.to_string())? != self.workspace
            || self
                .plan
                .anchor_kind
                .identity(&self.plan.anchor)
                .ok()
                .as_ref()
                != Some(&self.plan.identity)
            || platform::identity(&self.anchor).ok().as_ref() != Some(&self.plan.identity)
            || AnchorKind::OsProfile.identity(&roots.profile).ok().as_ref()
                != Some(&self.profile_identity)
            || platform::identity(&self.profile).ok().as_ref() != Some(&self.profile_identity)
        {
            return Err(changed.into());
        }
        Ok(())
    }
}

fn review_at(roots: &Roots) -> Result<Review, String> {
    let workspace = legacy_setup_default_at(roots).map_err(|e| e.to_string())?;
    let plan = plan(roots).map_err(|reason| LegacySetupError::Unavailable(reason).to_string())?;
    let anchor = platform::open(&plan.anchor, true).map_err(|_| {
        "SDE could not retain your workspace review. Review setup again.".to_string()
    })?;
    let profile = platform::open(&roots.profile, true)
        .map_err(|_| "SDE could not check your account folder. Review setup again.".to_string())?;
    let profile_identity = platform::identity(&profile)
        .map_err(|_| "SDE could not check your account folder. Review setup again.".to_string())?;
    let captured = Review {
        roots: roots.clone(),
        workspace,
        plan,
        anchor,
        profile,
        profile_identity,
    };
    captured.recheck_at(roots)?;
    Ok(captured)
}

/// No caller paths, roots or reference overrides. A missing default workspace
/// remains supported by the original setup; this object captures its source,
/// not an atomic destination identity or a saved-location setup permit.
pub fn review() -> Result<Review, String> {
    if !platform::ordinary_user() {
        return Err(LegacySetupError::Unavailable(Unavailable::NormalUserRequired).to_string());
    }
    review_at(&roots().map_err(|reason| LegacySetupError::Unavailable(reason).to_string())?)
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Fixture;
    use super::super::tests::fixture_roots;
    use super::*;

    #[test]
    fn source_review_supports_first_use_without_creating_workspace_or_storage() {
        let f = Fixture::new();
        let roots = fixture_roots(&f);
        let captured = review_at(&roots).unwrap();
        assert_eq!(
            captured.workspace(),
            legacy_setup_default_at(&roots).unwrap()
        );
        captured.recheck_at(&roots).unwrap();
        drop(captured);
        assert_eq!(fs::read_dir(&roots.profile).unwrap().count(), 0);
    }

    #[test]
    fn saved_choice_or_changed_account_roots_cannot_reuse_default_review() {
        let f = Fixture::new();
        let roots = fixture_roots(&f);
        let captured = review_at(&roots).unwrap();
        let other = Roots {
            profile: roots.profile.clone(),
            local_data: roots.profile.join("other data"),
        };
        assert!(captured.recheck_at(&other).is_err());
        assert!(matches!(
            save_review(review_roots(&roots).unwrap(), &f.bytes()),
            Ok(SaveOutcome::Committed(_))
        ));
        assert!(captured.recheck_at(&roots).is_err());
        assert!(review_at(&roots).is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn replacing_source_anchor_invalidates_even_unchanged_first_use_selection() {
        let f = Fixture::new();
        let roots = fixture_roots(&f);
        platform::create_private_directory(&roots.profile.join(".local")).unwrap();
        platform::create_private_directory(&roots.local_data).unwrap();
        let captured = review_at(&roots).unwrap();
        fs::rename(
            &roots.local_data,
            roots.local_data.with_file_name("retained data"),
        )
        .unwrap();
        platform::create_private_directory(&roots.local_data).unwrap();
        assert!(matches!(
            observe_roots(&roots),
            preferences::State::NotSaved
        ));
        assert!(captured.recheck_at(&roots).is_err());
    }

    #[test]
    fn elevated_source_review_has_no_account_override() {
        if !platform::ordinary_user() {
            assert!(review().is_err());
        }
    }
}
