//! Fixed account-local roots and a read-only headless observation protocol.
//! Neither observations nor the CLI provision storage or grant project authority.
use super::{
    persistence::{SaveError, SaveOutcome},
    preferences, *,
};
use serde::Serialize;
use std::{
    ffi::{OsStr, OsString},
    path::{Component, PathBuf},
};

pub mod configuration;
pub mod legacy;
pub mod setup;
pub mod workspace;

pub const APPLICATION_ID: &str = "org.skyviewrobotics.devsetup";
pub const CLI_FLAG: &str = "--project-preferences-json";
const MAX_PENDING_COMPONENTS: usize = 16;
const MAX_OUTPUT: usize = 32_768;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Roots {
    profile: PathBuf,
    local_data: PathBuf,
}

#[derive(Clone, Copy, Debug)]
enum AnchorKind {
    OsProfile,
    AccountData,
}

impl AnchorKind {
    fn check(self, file: &File) -> Result<(), Unavailable> {
        match self {
            #[cfg(windows)]
            Self::OsProfile => platform::profile_directory(file),
            _ => platform::account_directory(file),
        }
    }

    fn identity(self, path: &Path) -> Result<String, Unavailable> {
        ancestors(path)?;
        let file = platform::open(path, true).map_err(|_| Unavailable::Storage)?;
        self.check(&file)?;
        platform::identity(&file)
    }
}

#[derive(Debug)]
struct Plan {
    profile: PathBuf,
    anchor: PathBuf,
    anchor_kind: AnchorKind,
    identity: String,
    missing: Vec<OsString>,
    app_data: PathBuf,
}

#[derive(Debug)]
pub struct Review {
    plan: Plan,
    existing: Option<preferences::Review>,
}

impl Review {
    pub fn next_revision(&self) -> u64 {
        self.existing
            .as_ref()
            .map_or(1, preferences::Review::next_revision)
    }
}

fn safe(path: &Path) -> bool {
    path.to_str()
        .is_some_and(|value| super::super::path(value, current_platform()))
}

fn plan(roots: &Roots) -> Result<Plan, Unavailable> {
    if !safe(&roots.profile) || !safe(&roots.local_data) {
        return Err(Unavailable::UnsupportedPath);
    }
    // The native Windows known-folder profile may be owned by its trusted
    // Profile Service. Linux HOME and all local application-data directories
    // still require current-account ownership. No account impersonation.
    AnchorKind::OsProfile.identity(&roots.profile)?;
    let app_data = roots.local_data.join(APPLICATION_ID);
    if !safe(&app_data) {
        return Err(Unavailable::UnsupportedPath);
    }
    let local_exists = match fs::symlink_metadata(&roots.local_data) {
        Ok(_) => true,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
        Err(_) => return Err(Unavailable::Storage),
    };
    let (mut anchor, mut anchor_kind, components) = if local_exists {
        (
            roots.local_data.clone(),
            AnchorKind::AccountData,
            vec![OsString::from(APPLICATION_ID)],
        )
    } else {
        // Missing redirected roots outside the account profile cannot be
        // provisioned by guessing another parent. Existing redirected roots work.
        let relative = roots
            .local_data
            .strip_prefix(&roots.profile)
            .map_err(|_| Unavailable::Storage)?;
        let mut components = Vec::new();
        for part in relative.components() {
            let Component::Normal(name) = part else {
                return Err(Unavailable::UnsupportedPath);
            };
            components.push(name.to_os_string());
        }
        components.push(OsString::from(APPLICATION_ID));
        if components.len() > MAX_PENDING_COMPONENTS {
            return Err(Unavailable::UnsupportedPath);
        }
        (roots.profile.clone(), AnchorKind::OsProfile, components)
    };
    let mut identity = anchor_kind.identity(&anchor)?;
    for (index, name) in components.iter().enumerate() {
        let child = anchor.join(name);
        match fs::symlink_metadata(&child) {
            Ok(_) => {
                let child_identity = preferences::account_directory_identity(&child)?;
                if anchor_kind.identity(&anchor)? != identity {
                    return Err(Unavailable::Changed);
                }
                anchor = child;
                anchor_kind = AnchorKind::AccountData;
                identity = child_identity;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if anchor_kind.identity(&anchor)? != identity {
                    return Err(Unavailable::Changed);
                }
                return Ok(Plan {
                    profile: roots.profile.clone(),
                    anchor,
                    anchor_kind,
                    identity,
                    missing: components[index..].to_vec(),
                    app_data,
                });
            }
            Err(_) => return Err(Unavailable::Storage),
        }
    }
    Ok(Plan {
        profile: roots.profile.clone(),
        anchor,
        anchor_kind,
        identity,
        missing: Vec::new(),
        app_data,
    })
}

fn observe_roots(roots: &Roots) -> preferences::State {
    let observed = match plan(roots) {
        Ok(value) => value,
        Err(reason) => return preferences::State::Unavailable(reason),
    };
    let state = if observed.missing.is_empty() {
        preferences::observe_existing(&observed.app_data)
    } else {
        preferences::State::NotSaved
    };
    if observed
        .anchor_kind
        .identity(&observed.anchor)
        .ok()
        .as_ref()
        != Some(&observed.identity)
    {
        return preferences::State::Unavailable(Unavailable::Changed);
    }
    state
}

pub fn observe() -> preferences::State {
    if !platform::ordinary_user() {
        return preferences::State::Unavailable(Unavailable::NormalUserRequired);
    }
    match roots() {
        Ok(roots) => observe_roots(&roots),
        Err(reason) => preferences::State::Unavailable(reason),
    }
}

pub fn review() -> Result<Review, SaveError> {
    if !platform::ordinary_user() {
        return Err(SaveError::NormalUserRequired);
    }
    review_roots(&roots().map_err(|_| SaveError::Storage)?)
}

fn review_roots(roots: &Roots) -> Result<Review, SaveError> {
    let plan = plan(roots).map_err(|_| SaveError::Storage)?;
    let existing = if plan.missing.is_empty() {
        Some(preferences::review_existing(&plan.app_data)?)
    } else {
        None
    };
    if plan
        .anchor_kind
        .identity(&plan.anchor)
        .map_err(|_| SaveError::Storage)?
        != plan.identity
    {
        return Err(SaveError::Conflict);
    }
    Ok(Review { plan, existing })
}

/// Internal explicit preference Save only. Native callers must separately bind
/// fresh folder inspection and the user's reviewed decision before calling it.
pub fn save(review: Review, bytes: &[u8]) -> Result<SaveOutcome, SaveError> {
    if !platform::ordinary_user() {
        return Err(SaveError::NormalUserRequired);
    }
    save_current(review, bytes, &roots().map_err(|_| SaveError::Storage)?)
}

fn save_current(review: Review, bytes: &[u8], current: &Roots) -> Result<SaveOutcome, SaveError> {
    if current.profile != review.plan.profile
        || current.local_data.join(APPLICATION_ID) != review.plan.app_data
    {
        return Err(SaveError::Conflict);
    }
    AnchorKind::OsProfile
        .identity(&current.profile)
        .map_err(|_| SaveError::Storage)?;
    save_review(review, bytes)
}

fn save_review(review: Review, bytes: &[u8]) -> Result<SaveOutcome, SaveError> {
    let record = decode(bytes, current_platform()).map_err(|_| SaveError::InvalidRecord)?;
    if record.revision() != review.next_revision() {
        return Err(SaveError::Conflict);
    }
    let mut path = review.plan.anchor.clone();
    let mut expected = review.plan.identity.clone();
    let mut kind = review.plan.anchor_kind;
    let mut held = Vec::new();
    let parent = platform::open(&path, true).map_err(|_| SaveError::Storage)?;
    kind.check(&parent).map_err(|_| SaveError::Storage)?;
    if platform::identity(&parent).map_err(|_| SaveError::Storage)? != expected
        || kind.identity(&path).map_err(|_| SaveError::Storage)? != expected
    {
        return Err(SaveError::Conflict);
    }
    held.push(parent);
    for name in &review.plan.missing {
        if kind.identity(&path).map_err(|_| SaveError::Storage)? != expected {
            return Err(SaveError::Conflict);
        }
        let child = path.join(name);
        platform::create_private_directory(&child).map_err(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                SaveError::Conflict
            } else {
                SaveError::Write
            }
        })?;
        if kind.identity(&path).map_err(|_| SaveError::Storage)? != expected {
            return Err(SaveError::Conflict);
        }
        expected = directory_identity(&child).map_err(|_| SaveError::Storage)?;
        let file = platform::open(&child, true).map_err(|_| SaveError::Storage)?;
        platform::private(&file).map_err(|_| SaveError::Storage)?;
        if platform::identity(&file).map_err(|_| SaveError::Storage)? != expected {
            return Err(SaveError::Conflict);
        }
        held.push(file);
        path = child;
        kind = AnchorKind::AccountData;
    }
    let preference_review = match review.existing {
        Some(value) => value,
        None => {
            let value = preferences::review_existing(&review.plan.app_data)?;
            if value.next_revision() != 1 {
                return Err(SaveError::Conflict);
            }
            value
        }
    };
    if kind.identity(&path).map_err(|_| SaveError::Storage)? != expected {
        return Err(SaveError::Conflict);
    }
    let outcome = preferences::save_existing(preference_review, bytes)?;
    // Mutation already succeeded or became uncertain. Never reinterpret a later
    // hierarchy change/durability error as an unchanged preference or roll back.
    if kind.identity(&path).ok().as_ref() != Some(&expected)
        || review
            .plan
            .anchor_kind
            .identity(&review.plan.anchor)
            .ok()
            .as_ref()
            != Some(&review.plan.identity)
    {
        return Ok(SaveOutcome::CommittedButObservationUnavailable);
    }
    for directory in held.iter().rev() {
        if platform::sync_directory(directory).is_err() {
            return Ok(SaveOutcome::CommitDurabilityUncertain);
        }
    }
    Ok(outcome)
}

#[cfg(target_os = "linux")]
fn linux_roots(home: Option<OsString>, xdg: Option<OsString>) -> Result<Roots, Unavailable> {
    fn local_root(path: PathBuf) -> Result<PathBuf, Unavailable> {
        let value = path.to_str().ok_or(Unavailable::UnsupportedPath)?;
        // OS directory variables commonly include a final separator. Remove
        // only those separators; never normalize dot segments or saved paths.
        if value.starts_with("//") {
            return Err(Unavailable::UnsupportedPath);
        }
        let trimmed = value.trim_end_matches('/');
        let path = PathBuf::from(if trimmed.is_empty() { "/" } else { trimmed });
        if !safe(&path) {
            return Err(Unavailable::UnsupportedPath);
        }
        Ok(path)
    }
    let home = home.ok_or(Unavailable::Storage)?;
    if home.is_empty() {
        return Err(Unavailable::Storage);
    }
    let profile = local_root(PathBuf::from(home))?;
    let local_data = xdg
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| profile.join(".local/share"));
    let local_data = local_root(local_data)?;
    Ok(Roots {
        profile,
        local_data,
    })
}

#[cfg(target_os = "linux")]
fn roots() -> Result<Roots, Unavailable> {
    linux_roots(std::env::var_os("HOME"), std::env::var_os("XDG_DATA_HOME"))
}

#[cfg(windows)]
fn roots() -> Result<Roots, Unavailable> {
    use std::{os::windows::ffi::OsStringExt, ptr};
    use windows_sys::{
        core::GUID,
        Win32::{System::Com::CoTaskMemFree, UI::Shell::*},
    };
    fn known(id: &GUID) -> Result<PathBuf, Unavailable> {
        let mut raw = ptr::null_mut();
        // DONT_VERIFY returns the current account's path without creating it.
        let code = unsafe {
            SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY as u32, ptr::null_mut(), &mut raw)
        };
        let result = if code < 0 || raw.is_null() {
            Err(Unavailable::Storage)
        } else {
            let mut length = 0;
            while length < 32768 && unsafe { *raw.add(length) } != 0 {
                length += 1
            }
            if length == 32768 {
                Err(Unavailable::UnsupportedPath)
            } else {
                Ok(PathBuf::from(OsString::from_wide(unsafe {
                    std::slice::from_raw_parts(raw, length)
                })))
            }
        };
        unsafe { CoTaskMemFree(raw.cast()) };
        result
    }
    let roots = Roots {
        profile: known(&FOLDERID_Profile)?,
        local_data: known(&FOLDERID_LocalAppData)?,
    };
    if !safe(&roots.profile) || !safe(&roots.local_data) {
        return Err(Unavailable::UnsupportedPath);
    }
    Ok(roots)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Binding {
    project_id: String,
    path: String,
}

#[derive(Serialize)]
struct Projection {
    schema: u8,
    status: &'static str,
    source: &'static str,
    reason: &'static str,
    revision: Option<u64>,
    fingerprint: Option<String>,
    workspace: Option<String>,
    projects: Vec<Binding>,
}

fn unavailable(reason: Unavailable) -> Projection {
    Projection {
        schema: 1,
        status: "unavailable",
        source: "unavailable",
        reason: match reason {
            Unavailable::NormalUserRequired => "normalUserRequired",
            Unavailable::UnsupportedPath => "unsupportedPath",
            Unavailable::Storage => "storageUnavailable",
            Unavailable::InvalidRecord => "invalidRecord",
            Unavailable::Changed => "changed",
        },
        revision: None,
        fingerprint: None,
        workspace: None,
        projects: Vec::new(),
    }
}

fn default_workspace(roots: &Roots) -> Result<PathBuf, Unavailable> {
    let proposed = if cfg!(windows) {
        PathBuf::from(r"C:\Development")
    } else {
        roots.profile.join("Development")
    };
    if safe(&proposed) {
        Ok(proposed)
    } else {
        Err(Unavailable::UnsupportedPath)
    }
}

fn projection(roots: &Roots) -> Projection {
    match observe_roots(roots) {
        preferences::State::Unavailable(reason) => unavailable(reason),
        preferences::State::NotSaved => {
            let proposed = match default_workspace(roots) {
                Ok(path) => path,
                Err(reason) => return unavailable(reason),
            };
            Projection {
                schema: 1,
                status: "notSaved",
                source: "defaultProposal",
                reason: "notSaved",
                revision: None,
                fingerprint: None,
                workspace: proposed.to_str().map(String::from),
                projects: Vec::new(),
            }
        }
        preferences::State::Saved(snapshot) => Projection {
            schema: 1,
            status: "saved",
            source: "savedReference",
            reason: "saved",
            revision: Some(snapshot.references().revision()),
            fingerprint: Some(snapshot.fingerprint().into()),
            workspace: Some(snapshot.references().workspace().into()),
            projects: snapshot
                .references()
                .projects()
                .iter()
                .map(|p| Binding {
                    project_id: p.project_id().into(),
                    path: p.path().into(),
                })
                .collect(),
        },
    }
}

/// Read-only legacy-path prerequisite, never an execution permit or a reviewed
/// saved-location snapshot. Every modifying consumer still needs its existing
/// approval, admission and fresh destination checks.
#[derive(Debug)]
pub enum LegacySetupError {
    SavedReference,
    Unavailable(Unavailable),
}

impl std::fmt::Display for LegacySetupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::SavedReference => "This setup path cannot use your saved workspace yet. Your saved choice has been kept. Open SDE and create a support report before trying setup again.",
            Self::Unavailable(Unavailable::NormalUserRequired) => "Run workspace setup without administrator privileges. Open SDE from your normal account.",
            Self::Unavailable(_) => "SDE could not read your workspace choice. Check access to your account files and create a support report. This profile step has not changed your workspace or editor.",
        })
    }
}

fn legacy_setup_default_at(roots: &Roots) -> Result<PathBuf, LegacySetupError> {
    match observe_roots(roots) {
        preferences::State::NotSaved => {
            default_workspace(roots).map_err(LegacySetupError::Unavailable)
        }
        preferences::State::Saved(_) => Err(LegacySetupError::SavedReference),
        preferences::State::Unavailable(reason) => Err(LegacySetupError::Unavailable(reason)),
    }
}

/// Only confirmed first use can enter the unchanged default-only setup path.
/// Saved/unavailable references cannot authorize a fallback or a clone. The
/// returned path is data; it cannot approve setup or replace operation context.
pub fn legacy_setup_default() -> Result<PathBuf, LegacySetupError> {
    if !platform::ordinary_user() {
        return Err(LegacySetupError::Unavailable(
            Unavailable::NormalUserRequired,
        ));
    }
    legacy_setup_default_at(&roots().map_err(LegacySetupError::Unavailable)?)
}

pub struct CliResponse {
    pub json: String,
    pub exit_code: i32,
}

fn render(value: Projection) -> CliResponse {
    let exit_code = if value.status == "unavailable" { 75 } else { 0 };
    match serde_json::to_string(&value) {
        Ok(json) if json.len() <= MAX_OUTPUT => CliResponse {json, exit_code},
        _ => CliResponse {json: "{\"schema\":1,\"status\":\"unavailable\",\"source\":\"unavailable\",\"reason\":\"storageUnavailable\",\"revision\":null,\"fingerprint\":null,\"workspace\":null,\"projects\":[]}".into(), exit_code: 75},
    }
}

/// No arguments or path overrides. Run before GUI/session initialization. Exit
/// 75 is an unavailable observation, never permission to use a default instead.
pub fn cli(args: &[OsString]) -> Option<Result<CliResponse, &'static str>> {
    if args
        .first()
        .and_then(|value| value.to_str())
        .is_some_and(|value| value.starts_with("--project-preferences-json="))
    {
        return Some(Err(
            "Usage: --project-preferences-json (no other arguments)",
        ));
    }
    if args.first().map(OsString::as_os_str) != Some(OsStr::new(CLI_FLAG)) {
        return None;
    }
    if args.len() != 1 {
        return Some(Err(
            "Usage: --project-preferences-json (no other arguments)",
        ));
    }
    let value = if !platform::ordinary_user() {
        unavailable(Unavailable::NormalUserRequired)
    } else {
        match roots() {
            Ok(roots) => projection(&roots),
            Err(reason) => unavailable(reason),
        }
    };
    Some(Ok(render(value)))
}

#[cfg(test)]
mod tests {
    use super::super::tests::{secure, Fixture};
    use super::*;

    pub(super) fn fixture_roots(f: &Fixture) -> Roots {
        let profile = f.directory.clone();
        let local_data = if cfg!(windows) {
            profile.join("AppData").join("Local")
        } else {
            profile.join(".local").join("share")
        };
        Roots {
            profile,
            local_data,
        }
    }

    pub(super) fn record_path(roots: &Roots) -> PathBuf {
        roots
            .local_data
            .join(APPLICATION_ID)
            .join(preferences::DIRECTORY_NAME)
            .join(FILE_NAME)
    }

    #[test]
    fn missing_default_hierarchy_observe_review_cancel_create_nothing() {
        let f = Fixture::new();
        let roots = fixture_roots(&f);
        assert!(matches!(
            observe_roots(&roots),
            preferences::State::NotSaved
        ));
        drop(review_roots(&roots).unwrap());
        assert_eq!(fs::read_dir(&roots.profile).unwrap().count(), 0);
        let response = render(projection(&roots));
        let value: serde_json::Value = serde_json::from_str(&response.json).unwrap();
        assert_eq!(response.exit_code, 0);
        assert_eq!(value["status"], "notSaved");
        assert_eq!(value["source"], "defaultProposal");
        assert!(value["revision"].is_null() && value["fingerprint"].is_null());
        assert!(value["projects"].as_array().unwrap().is_empty());
        assert!(!roots.local_data.exists());
    }

    #[test]
    fn explicit_save_provisions_bounded_private_chain_and_retains_literal_reference() {
        let f = Fixture::new();
        let roots = fixture_roots(&f);
        secure(&roots.profile, true, true); // Account profile can be readable.
        let captured = review_roots(&roots).unwrap();
        assert_eq!(captured.next_revision(), 1);
        assert!(matches!(
            save_review(captured, &f.bytes()),
            Ok(SaveOutcome::Committed(_))
        ));
        assert_eq!(fs::read(record_path(&roots)).unwrap(), f.bytes());
        let observed = plan(&roots).unwrap();
        assert!(observed.missing.is_empty());
        assert!(directory_identity(&roots.local_data).is_ok());
        assert!(directory_identity(&observed.app_data).is_ok());
        let value: serde_json::Value =
            serde_json::from_str(&render(projection(&roots)).json).unwrap();
        assert_eq!(value["status"], "saved");
        assert_eq!(value["source"], "savedReference");
        assert_eq!(value["revision"], 1);
        assert_eq!(value["fingerprint"].as_str().unwrap().len(), 64);
        assert!(value["workspace"]
            .as_str()
            .unwrap()
            .contains("School Drive"));
    }

    #[test]
    fn invalid_payload_and_stale_bootstrap_cannot_create_or_adopt_storage() {
        let f = Fixture::new();
        let roots = fixture_roots(&f);
        let captured = review_roots(&roots).unwrap();
        assert!(matches!(
            save_review(captured, b"not JSON"),
            Err(SaveError::InvalidRecord)
        ));
        assert!(!roots.local_data.exists());
        let a = review_roots(&roots).unwrap();
        let b = review_roots(&roots).unwrap();
        assert!(matches!(
            save_review(a, &f.bytes()),
            Ok(SaveOutcome::Committed(_))
        ));
        assert!(matches!(
            save_review(b, &f.bytes()),
            Err(SaveError::Conflict)
        ));
        assert_eq!(fs::read(record_path(&roots)).unwrap(), f.bytes());
    }

    #[test]
    fn changed_os_storage_target_refuses_save_without_switching_or_provisioning() {
        let f = Fixture::new();
        let original = fixture_roots(&f);
        let captured = review_roots(&original).unwrap();
        let changed = Roots {
            profile: original.profile.clone(),
            local_data: original.profile.join("new-local-data"),
        };
        assert!(matches!(
            save_current(captured, &f.bytes(), &changed),
            Err(SaveError::Conflict)
        ));
        assert!(!original.local_data.exists() && !changed.local_data.exists());
    }

    #[test]
    fn existing_redirected_data_root_works_but_missing_external_root_is_unavailable() {
        let f = Fixture::new();
        let mut roots = fixture_roots(&f);
        roots.local_data = roots.profile.with_file_name("external-local-data");
        let unavailable = render(projection(&roots));
        assert_eq!(unavailable.exit_code, 75);
        let value: serde_json::Value = serde_json::from_str(&unavailable.json).unwrap();
        assert!(value["workspace"].is_null());
        assert!(!roots.local_data.exists());
        platform::create_private_directory(&roots.local_data).unwrap();
        let captured = review_roots(&roots).unwrap();
        assert!(matches!(
            save_review(captured, &f.bytes()),
            Ok(SaveOutcome::Committed(_))
        ));
        assert_eq!(fs::read(record_path(&roots)).unwrap(), f.bytes());
    }

    #[test]
    fn replaced_profile_anchor_invalidates_pending_bootstrap() {
        let f = Fixture::new();
        let roots = fixture_roots(&f);
        let captured = review_roots(&roots).unwrap();
        let retained = roots.profile.with_file_name("retained-profile");
        fs::rename(&roots.profile, &retained).unwrap();
        platform::create_private_directory(&roots.profile).unwrap();
        assert!(matches!(
            save_review(captured, &f.bytes()),
            Err(SaveError::Conflict)
        ));
        assert!(!roots.local_data.exists());
        assert!(retained.is_dir());
    }

    #[test]
    fn invalid_record_projection_never_leaks_a_default_or_repairs_the_record() {
        let f = Fixture::new();
        let roots = fixture_roots(&f);
        let captured = review_roots(&roots).unwrap();
        assert!(matches!(
            save_review(captured, &f.bytes()),
            Ok(SaveOutcome::Committed(_))
        ));
        let path = record_path(&roots);
        fs::write(&path, b"invalid saved state").unwrap();
        let response = render(projection(&roots));
        let value: serde_json::Value = serde_json::from_str(&response.json).unwrap();
        assert_eq!(response.exit_code, 75);
        assert_eq!(value["status"], "unavailable");
        assert_eq!(value["reason"], "invalidRecord");
        assert!(
            value["workspace"].is_null()
                && value["fingerprint"].is_null()
                && value["revision"].is_null()
        );
        assert!(value["projects"].as_array().unwrap().is_empty());
        assert_eq!(fs::read(path).unwrap(), b"invalid saved state");
        assert!(review_roots(&roots).is_err());
    }

    #[test]
    fn excessive_bootstrap_depth_and_unreadable_layout_never_become_first_use() {
        let f = Fixture::new();
        let mut roots = fixture_roots(&f);
        roots.local_data = roots.profile.clone();
        for _ in 0..MAX_PENDING_COMPONENTS {
            roots.local_data.push("another-level");
        }
        assert!(matches!(
            observe_roots(&roots),
            preferences::State::Unavailable(Unavailable::UnsupportedPath)
        ));
        assert_eq!(fs::read_dir(&roots.profile).unwrap().count(), 0);
        roots.local_data = roots.profile.join("not-a-directory");
        fs::write(&roots.local_data, b"keep this file").unwrap();
        assert!(matches!(
            observe_roots(&roots),
            preferences::State::Unavailable(_)
        ));
        assert_eq!(fs::read(&roots.local_data).unwrap(), b"keep this file");
        let value = render(projection(&roots));
        assert_eq!(value.exit_code, 75);
    }

    #[cfg(windows)]
    fn administer_profile_fixture(path: &Path, foreign_write: bool) {
        // Controlled fixture only: reproduce Profile Service's BA ownership.
        // The literal path is environment data, never interpolated script code.
        let script = r#"
$ErrorActionPreference='Stop'
$acl=Get-Acl -LiteralPath $env:SDE_PROFILE_OWNER_FIXTURE_PATH
$admins=New-Object Security.Principal.SecurityIdentifier('S-1-5-32-544')
$acl.SetOwner($admins)
if($env:SDE_PROFILE_OWNER_FIXTURE_FOREIGN_WRITE -eq '1'){
  $world=New-Object Security.Principal.SecurityIdentifier('S-1-1-0')
  $acl.AddAccessRule((New-Object Security.AccessControl.FileSystemAccessRule($world,'Write','Allow')))
}
Set-Acl -LiteralPath $env:SDE_PROFILE_OWNER_FIXTURE_PATH -AclObject $acl
"#;
        let output = std::process::Command::new(
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
        )
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("SDE_PROFILE_OWNER_FIXTURE_PATH", path)
        .env(
            "SDE_PROFILE_OWNER_FIXTURE_FOREIGN_WRITE",
            if foreign_write { "1" } else { "0" },
        )
        .output()
        .unwrap();
        assert!(
            output.status.success(),
            "Synthetic profile ACL setup failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        // Prove the owner really changed: the ordinary data policy must refuse.
        assert!(preferences::account_directory_identity(path).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn administered_profile_supports_read_cancel_and_explicit_private_first_save() {
        let f = Fixture::new();
        let roots = fixture_roots(&f);
        administer_profile_fixture(&roots.profile, false);
        assert!(matches!(
            observe_roots(&roots),
            preferences::State::NotSaved
        ));
        drop(review_roots(&roots).unwrap());
        assert!(!roots.local_data.exists());
        let captured = review_roots(&roots).unwrap();
        assert!(matches!(captured.plan.anchor_kind, AnchorKind::OsProfile));
        assert!(matches!(
            save_review(captured, &f.bytes()),
            Ok(SaveOutcome::Committed(_))
        ));
        assert!(matches!(
            observe_roots(&roots),
            preferences::State::Saved(_)
        ));
        assert!(preferences::account_directory_identity(&roots.local_data).is_ok());
        assert!(directory_identity(
            &roots
                .local_data
                .join(APPLICATION_ID)
                .join(preferences::DIRECTORY_NAME)
        )
        .is_ok());
        assert!(preferences::account_directory_identity(&roots.profile).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn administered_ownership_is_not_accepted_for_local_data_or_private_store() {
        for target in ["local", "application", "private"] {
            let f = Fixture::new();
            let roots = fixture_roots(&f);
            let captured = review_roots(&roots).unwrap();
            assert!(matches!(
                save_review(captured, &f.bytes()),
                Ok(SaveOutcome::Committed(_))
            ));
            let app = roots.local_data.join(APPLICATION_ID);
            let location = match target {
                "local" => roots.local_data.clone(),
                "application" => app.clone(),
                _ => app.join(preferences::DIRECTORY_NAME),
            };
            let before = fs::read(record_path(&roots)).unwrap();
            administer_profile_fixture(&location, false);
            assert!(matches!(
                observe_roots(&roots),
                preferences::State::Unavailable(_)
            ));
            assert!(review_roots(&roots).is_err());
            assert_eq!(fs::read(record_path(&roots)).unwrap(), before);
            assert!(preferences::account_directory_identity(&location).is_err());
        }
    }

    #[cfg(windows)]
    #[test]
    fn administered_profile_with_foreign_write_stays_unavailable_without_provisioning() {
        let f = Fixture::new();
        let roots = fixture_roots(&f);
        administer_profile_fixture(&roots.profile, true);
        assert!(matches!(
            observe_roots(&roots),
            preferences::State::Unavailable(_)
        ));
        assert!(review_roots(&roots).is_err());
        assert!(!roots.local_data.exists());
        assert_eq!(fs::read_dir(&roots.profile).unwrap().count(), 0);
    }

    #[cfg(windows)]
    #[test]
    fn replaced_administered_profile_invalidates_the_bootstrap_anchor() {
        let f = Fixture::new();
        let roots = fixture_roots(&f);
        administer_profile_fixture(&roots.profile, false);
        let captured = review_roots(&roots).unwrap();
        let retained = roots
            .profile
            .with_file_name("retained-administered-profile");
        fs::rename(&roots.profile, &retained).unwrap();
        platform::create_private_directory(&roots.profile).unwrap();
        assert!(matches!(
            save_review(captured, &f.bytes()),
            Err(SaveError::Conflict)
        ));
        assert!(!roots.local_data.exists());
        assert!(retained.is_dir());
    }

    #[test]
    fn changed_os_profile_cannot_reuse_a_review_even_with_the_same_data_root() {
        let f = Fixture::new();
        let roots = fixture_roots(&f);
        let captured = review_roots(&roots).unwrap();
        let current = Roots {
            profile: roots.profile.join("changed-profile"),
            local_data: roots.local_data.clone(),
        };
        assert!(matches!(
            save_current(captured, &f.bytes(), &current),
            Err(SaveError::Conflict)
        ));
        assert!(!current.profile.exists());
        assert!(!roots.local_data.exists());
    }

    #[test]
    fn legacy_setup_uses_only_confirmed_defaults_and_refuses_saved_or_invalid_state() {
        let f = Fixture::new();
        let roots = fixture_roots(&f);
        assert_eq!(
            legacy_setup_default_at(&roots).unwrap(),
            default_workspace(&roots).unwrap()
        );
        assert!(!roots.local_data.exists());
        let captured = review_roots(&roots).unwrap();
        assert!(matches!(
            save_review(captured, &f.bytes()),
            Ok(SaveOutcome::Committed(_))
        ));
        let path = record_path(&roots);
        let before = fs::read(&path).unwrap();
        assert!(matches!(
            legacy_setup_default_at(&roots),
            Err(LegacySetupError::SavedReference)
        ));
        assert_eq!(fs::read(&path).unwrap(), before);
        fs::write(&path, b"unreadable reference").unwrap();
        assert!(matches!(
            legacy_setup_default_at(&roots),
            Err(LegacySetupError::Unavailable(Unavailable::InvalidRecord))
        ));
        assert_eq!(fs::read(path).unwrap(), b"unreadable reference");
    }

    #[test]
    fn legacy_setup_cannot_infer_first_use_from_unavailable_storage() {
        let f = Fixture::new();
        let mut roots = fixture_roots(&f);
        roots.local_data = roots
            .profile
            .with_file_name("missing-redirected-legacy-data");
        assert!(matches!(
            legacy_setup_default_at(&roots),
            Err(LegacySetupError::Unavailable(_))
        ));
        assert!(!roots.local_data.exists());
    }

    #[test]
    fn native_projection_matches_shared_validator_protocol_vectors() {
        let vectors: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/project-reference-protocol.json"
        ))
        .unwrap();
        for vector in vectors.as_array().unwrap() {
            let platform = if cfg!(windows) { "windows" } else { "linux" };
            if vector["platform"] != platform {
                continue;
            }
            let name = vector["name"].as_str().unwrap();
            let (status, source, reason) = match name {
                "saved" => ("saved", "savedReference", "saved"),
                "notSaved" => ("notSaved", "defaultProposal", "notSaved"),
                "nativeUnavailable" => ("unavailable", "unavailable", "invalidRecord"),
                _ => continue,
            };
            let value: serde_json::Value =
                serde_json::from_str(vector["text"].as_str().unwrap()).unwrap();
            let projected = Projection {
                schema: 1,
                status,
                source,
                reason,
                revision: value["revision"].as_u64(),
                fingerprint: value["fingerprint"].as_str().map(String::from),
                workspace: value["workspace"].as_str().map(String::from),
                projects: value["projects"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| Binding {
                        project_id: p["projectId"].as_str().unwrap().into(),
                        path: p["path"].as_str().unwrap().into(),
                    })
                    .collect(),
            };
            let response = render(projected);
            assert_eq!(response.json, vector["text"].as_str().unwrap());
            assert_eq!(
                i64::from(response.exit_code),
                vector["code"].as_i64().unwrap()
            );
        }
    }

    #[test]
    fn command_router_accepts_no_path_overrides_or_additional_arguments() {
        assert!(cli(&[]).is_none());
        assert!(cli(&[OsString::from("unrelated-gui-option")]).is_none());
        let invalid = [
            OsString::from(CLI_FLAG),
            OsString::from("untrusted-selection"),
        ];
        assert!(matches!(cli(&invalid), Some(Err(_))));
        assert!(matches!(
            cli(&[OsString::from("--project-preferences-json=not-a-path")]),
            Some(Err(_))
        ));
        let response = cli(&[OsString::from(CLI_FLAG)]).unwrap().unwrap();
        let value: serde_json::Value = serde_json::from_str(&response.json).unwrap();
        assert_eq!(value["schema"], 1);
        assert_eq!(value.as_object().unwrap().len(), 8);
        assert!(response.json.len() <= MAX_OUTPUT);
        if !platform::ordinary_user() {
            assert_eq!(response.exit_code, 75);
            assert_eq!(value["reason"], "normalUserRequired");
            assert!(matches!(review(), Err(SaveError::NormalUserRequired)));
            assert!(matches!(
                legacy_setup_default(),
                Err(LegacySetupError::Unavailable(
                    Unavailable::NormalUserRequired
                ))
            ));
            assert!(matches!(
                observe(),
                preferences::State::Unavailable(Unavailable::NormalUserRequired)
            ));
            let f = Fixture::new();
            let selected = fixture_roots(&f);
            let captured = review_roots(&selected).unwrap();
            assert!(matches!(
                save(captured, &f.bytes()),
                Err(SaveError::NormalUserRequired)
            ));
            assert!(!selected.local_data.exists());
        }
        if value["status"] == "unavailable" {
            assert_eq!(response.exit_code, 75);
            assert!(value["workspace"].is_null() && value["fingerprint"].is_null());
            assert!(value["projects"].as_array().unwrap().is_empty());
        }
    }

    #[test]
    fn namespace_matches_shipped_application_identifier() {
        let config: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../installer/src-tauri/tauri.conf.json"
        ))
        .unwrap();
        assert_eq!(config["identifier"], APPLICATION_ID);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn xdg_relative_or_empty_values_are_ignored_but_absolute_overrides_are_retained() {
        let home = OsString::from("/home/student");
        for xdg in [
            None,
            Some(OsString::new()),
            Some(OsString::from("relative/data")),
        ] {
            assert_eq!(
                linux_roots(Some(home.clone()), xdg).unwrap().local_data,
                PathBuf::from("/home/student/.local/share")
            );
        }
        let selected = linux_roots(
            Some(home.clone()),
            Some(OsString::from("/mnt/Student Data")),
        )
        .unwrap();
        assert_eq!(selected.local_data, PathBuf::from("/mnt/Student Data"));
        let trailing = linux_roots(
            Some(OsString::from("/home/student/")),
            Some(OsString::from("/mnt/Student Data/")),
        )
        .unwrap();
        assert_eq!(trailing.profile, PathBuf::from("/home/student"));
        assert_eq!(trailing.local_data, PathBuf::from("/mnt/Student Data"));
        assert!(linux_roots(None, None).is_err());
        assert!(linux_roots(Some(OsString::new()), None).is_err());
        assert!(linux_roots(Some(OsString::from("relative-home")), None).is_err());
        assert!(linux_roots(Some(home), Some(OsString::from("/unsafe/../data"))).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn known_folder_resolution_returns_literal_current_account_local_paths() {
        let selected = roots().unwrap();
        assert!(safe(&selected.profile) && safe(&selected.local_data));
        assert!(selected.profile.is_absolute() && selected.local_data.is_absolute());
    }
}
