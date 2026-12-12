//! Ordinary-user, native-only clone and no-replace publication. Callers must
//! retain their explicit full-scope approval, coordination and journal guards.
//! No GUI/CLI, elevation, arbitrary command/path argument, cleanup or rollback.
use super::*;
use std::process::{Command, ExitStatus, Stdio};

const CAPTURE: usize = 32_768;

#[derive(Debug)]
pub enum Reason {
    NormalUserRequired,
    Changed,
    Staging(Kind),
    Configuration,
    GitUnavailable,
    GitLaunchFailed(std::io::ErrorKind),
    CompletionUnconfirmed(std::io::ErrorKind),
    GitFailed(Option<i32>),
    Incomplete,
    RootNotVerified,
    PublicationUnconfirmed,
}
#[derive(Debug)]
pub struct Failure {
    pub reason: Reason,
    pub staging_path: PathBuf,
    pub destination: PathBuf,
    // No retry or rollback may be inferred from this outcome.
    pub publication_attempted: bool,
}
impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Reason::Staging(Kind::Review(reason)) = &self.reason {
            return write!(
                f,
                "{reason} Any remaining temporary project files have been kept."
            );
        }
        f.write_str(match &self.reason {
            Reason::NormalUserRequired => "Open SDE without administrator privileges to set up projects.",
            Reason::Changed | Reason::Staging(_) => "SDE could not confirm a project location. Review the current locations and save a support report. Any remaining temporary files have been kept and existing projects have not been replaced.",
            Reason::Configuration => "SDE could not confirm the reviewed project list. Review setup and save a support report. Any remaining temporary files have been kept.",
            Reason::GitUnavailable => "SDE could not find Git for your account. Check the Git finding, then review setup again. Any remaining temporary files have been kept.",
            Reason::GitLaunchFailed(_) => "SDE could not start Git. Check Git access and save a support report. Any remaining temporary files have been kept.",
            Reason::CompletionUnconfirmed(_) => "SDE could not confirm that Git finished. Keep the current findings and save a support report. Do not start another change or remove temporary files.",
            Reason::GitFailed(_) | Reason::Incomplete => "SDE could not finish copying this project. Check network and Git access, then save a support report. Any remaining temporary files have been kept.",
            Reason::RootNotVerified => "SDE could not verify the new project folder. Review Git access and settings, then save a support report. Any remaining temporary files have been kept.",
            Reason::PublicationUnconfirmed => "SDE could not confirm the final project folder. Keep the current findings and save a support report before trying again. No automatic retry or rollback was performed.",
        })
    }
}

/// A known filesystem publication, not course identity, readiness, completed
/// package work or UAT. The retained review advances only this exact payload.
#[derive(Debug)]
pub struct Published {
    review: Review,
    id: String,
    path: PathBuf,
}
impl Published {
    pub fn project_id(&self) -> &str {
        &self.id
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn into_review(self) -> Review {
        self.review
    }
}

/// Fixed Git command shapes use the frozen configuration; no caller executable,
/// URL, branch or path is accepted. This is not an operation-permission API.
pub fn clone_project(
    stage: Stage,
    configuration: &configuration::Snapshot,
) -> Result<Published, Failure> {
    if !platform::ordinary_user() {
        return Err(failure(&stage, Reason::NormalUserRequired, false));
    }
    let current = roots().map_err(|_| failure(&stage, Reason::Changed, false))?;
    let git = resolve_git().ok_or_else(|| failure(&stage, Reason::GitUnavailable, false))?;
    clone_at(stage, configuration, &current, &git, &[])
}

/// Failure of the ordinary-account project phase. Never a whole-operation
/// not-started result: the caller may already have completed package/profile work.
#[derive(Debug)]
pub enum PhaseError {
    NormalUserRequired,
    Coordination(crate::Error),
    Safety(crate::safety::Decision),
    Review(ReviewError),
    Configuration,
    Staging(Error),
    Clone(Failure),
}
impl std::fmt::Display for PhaseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NormalUserRequired => f.write_str("Open SDE without administrator privileges to set up projects."),
            Self::Coordination(reason) => write!(f, "{reason}"),
            Self::Safety(_) => f.write_str("SDE could not confirm that another setup is inactive and safe. Review Recovery and save a support report before trying again."),
            Self::Review(reason) => write!(f, "{reason}"),
            Self::Configuration => f.write_str("The project list could not be confirmed. Review setup again. Any work already completed has been kept."),
            Self::Staging(reason) => write!(f, "{reason}"),
            Self::Clone(reason) => write!(f, "{reason}"),
        }
    }
}

/// Complete only the missing projects of one retained, explicitly approved
/// full-scope context. Existing folders are preserved, not certified as Git or
/// course identity. Caller retains its user journal, approval and Busy guard.
/// This acquires ordinary operation coordination and checks current native
/// safety; it never requests elevation, retires an incident or changes policy.
pub fn provision_projects(
    review: Review,
    configuration: &configuration::Snapshot,
) -> Result<Review, PhaseError> {
    if !platform::ordinary_user() {
        return Err(PhaseError::NormalUserRequired);
    }
    let current = roots().map_err(|reason| PhaseError::Review(ReviewError::Preference(reason)))?;
    let lease = crate::operation().map_err(PhaseError::Coordination)?;
    let result = project_phase_at(
        review,
        configuration,
        &current,
        || {
            let facts = crate::inspection::collect();
            let decision = crate::safety::decide(
                crate::safety::Trust::Trusted,
                facts.activity,
                facts.health,
                false,
                false,
            );
            if matches!(
                decision,
                crate::safety::Decision::Allow | crate::safety::Decision::AllowWithHealthWarning
            ) {
                Ok(())
            } else {
                Err(PhaseError::Safety(decision))
            }
        },
        clone_project,
    );
    if matches!(
        &result,
        Err(PhaseError::Clone(Failure {
            reason: Reason::CompletionUnconfirmed(_),
            ..
        }))
    ) {
        // Unknown wait completion cannot release coordination while Git might
        // still be running. Retain the OS handle until this process ends, and
        // leave the caller's interrupted user journal intact. No UI unlock.
        std::mem::forget(lease);
    }
    result
}

fn phase_check(
    review: &Review,
    config: &configuration::Snapshot,
    current: &Roots,
) -> Result<(), PhaseError> {
    review.recheck_at(current).map_err(PhaseError::Review)?;
    config.recheck_at().map_err(|_| PhaseError::Configuration)?;
    if !review
        .projects
        .iter()
        .map(|project| project.id.as_str())
        .eq(config.projects().iter().map(|project| project.id()))
    {
        return Err(PhaseError::Configuration);
    }
    review.recheck_at(current).map_err(PhaseError::Review)
}
fn project_phase_at(
    mut review: Review,
    config: &configuration::Snapshot,
    current: &Roots,
    mut safety: impl FnMut() -> Result<(), PhaseError>,
    mut clone: impl FnMut(Stage, &configuration::Snapshot) -> Result<Published, Failure>,
) -> Result<Review, PhaseError> {
    phase_check(&review, config, current)?;
    // Iterate frozen IDs, never a changed CSV or a filesystem directory scan.
    for index in 0..config.projects().len() {
        safety()?;
        phase_check(&review, config, current)?;
        if review.projects[index].state() == DestinationState::Existing {
            continue;
        }
        let stage = prepare_at(review, config.projects()[index].id(), current)
            .map_err(PhaseError::Staging)?;
        review = clone(stage, config)
            .map_err(PhaseError::Clone)?
            .into_review();
    }
    safety()?;
    phase_check(&review, config, current)?;
    Ok(review)
}

fn failure(stage: &Stage, reason: Reason, attempted: bool) -> Failure {
    Failure {
        reason,
        staging_path: stage.staging_path().into(),
        destination: stage.destination().into(),
        publication_attempted: attempted,
    }
}
fn check(stage: &Stage, config: &configuration::Snapshot, current: &Roots) -> Result<(), Reason> {
    stage
        .recheck_at(current)
        .map_err(|error| Reason::Staging(error.kind))?;
    config.recheck_at().map_err(|_| Reason::Configuration)?;
    if !stage
        .review
        .projects
        .iter()
        .map(|p| p.id.as_str())
        .eq(config.projects().iter().map(|p| p.id()))
    {
        return Err(Reason::Configuration);
    }
    stage
        .recheck_at(current)
        .map_err(|error| Reason::Staging(error.kind))
}
fn resolve_git() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let name = if cfg!(windows) { "git.exe" } else { "git" };
    std::env::split_paths(&path)
        .filter(|p| p.is_absolute())
        .map(|p| p.join(name))
        .find(|p| safe(p) && p.is_file())
}

fn clone_at(
    mut stage: Stage,
    config: &configuration::Snapshot,
    current: &Roots,
    git: &Path,
    fixture_environment: &[(&str, &OsStr)],
) -> Result<Published, Failure> {
    check(&stage, config, current).map_err(|r| failure(&stage, r, false))?;
    if !empty(&stage.owned.payload).map_err(|_| failure(&stage, Reason::Incomplete, false))? {
        return Err(failure(&stage, Reason::Incomplete, false));
    }
    let project = &config.projects()[stage.index];
    let mut args = vec![OsString::from("clone"), OsString::from("--quiet")];
    if let Some(branch) = project.branch() {
        args.extend(["--branch".into(), branch.into()]);
    }
    args.extend(["--".into(), project.url().into(), ".".into()]);
    let result = run(git, &stage.owned.payload, &args, fixture_environment)
        .map_err(|e| failure(&stage, e.reason(), false))?;
    if !result.status.success() {
        return Err(failure(
            &stage,
            Reason::GitFailed(result.status.code()),
            false,
        ));
    }
    if !result.complete {
        return Err(failure(&stage, Reason::Incomplete, false));
    }
    check(&stage, config, current).map_err(|r| failure(&stage, r, false))?;
    // A successful tool exit cannot turn parent-repository discovery into a
    // successful clone. Fresh clones need their own plain .git directory.
    let metadata = stage.payload_path().join(".git");
    workspace::inspect(&metadata).map_err(|_| failure(&stage, Reason::Incomplete, false))?;
    let probe = run(
        git,
        &stage.owned.payload,
        &[
            "--no-pager".into(),
            "--no-optional-locks".into(),
            "-c".into(),
            "core.fsmonitor=false".into(),
            "rev-parse".into(),
            "--is-inside-work-tree".into(),
            "--show-prefix".into(),
        ],
        fixture_environment,
    )
    .map_err(|e| failure(&stage, e.reason(), false))?;
    if !probe.status.success()
        || !probe.complete
        || probe.stdout.replace("\r\n", "\n") != "true\n\n"
    {
        return Err(failure(&stage, Reason::RootNotVerified, false));
    }
    check(&stage, config, current).map_err(|r| failure(&stage, r, false))?;
    let destination = stage.destination().to_path_buf();
    let published = publish(&mut stage.owned, &destination)
        .map_err(|_| failure(&stage, Reason::PublicationUnconfirmed, true))?;
    finish(stage, config, current, published)
}

fn finish(
    mut stage: Stage,
    config: &configuration::Snapshot,
    current: &Roots,
    published: File,
) -> Result<Published, Failure> {
    let destination = stage.destination().to_path_buf();
    // Once publication has been attempted, every failure is unconfirmed: no
    // rollback, retry, false not-started or validation success is inferred.
    check_payload(&stage.owned.payload, stage.destination())
        .map_err(|_| failure(&stage, Reason::PublicationUnconfirmed, true))?;
    stage.review.projects[stage.index].destination = Destination::Existing(Folder {
        path: destination,
        file: published,
        identity: stage.owned.payload.identity.clone(),
    });
    stage
        .review
        .recheck_at(current)
        .map_err(|_| failure(&stage, Reason::PublicationUnconfirmed, true))?;
    config
        .recheck_at()
        .map_err(|_| failure(&stage, Reason::PublicationUnconfirmed, true))?;
    Ok(Published {
        id: stage.project_id().into(),
        path: stage.destination().into(),
        review: stage.review,
    })
}

#[derive(Debug)]
enum RunError {
    Spawn(std::io::Error),
    Completion(std::io::Error),
}
impl RunError {
    fn reason(self) -> Reason {
        match self {
            Self::Spawn(error) => Reason::GitLaunchFailed(error.kind()),
            Self::Completion(error) => Reason::CompletionUnconfirmed(error.kind()),
        }
    }
}

struct Captured {
    status: ExitStatus,
    stdout: String,
    complete: bool,
}
fn run(
    git: &Path,
    payload: &Folder,
    args: &[OsString],
    fixture_environment: &[(&str, &OsStr)],
) -> Result<Captured, RunError> {
    let mut cmd = Command::new(git);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, _) in std::env::vars_os() {
        let upper = key.to_string_lossy().to_ascii_uppercase();
        if upper.starts_with("GIT_")
            && !matches!(
                upper.as_str(),
                "GIT_CONFIG_GLOBAL" | "GIT_CONFIG_SYSTEM" | "GIT_CONFIG_NOSYSTEM"
            )
        {
            cmd.env_remove(key);
        }
    }
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    for (key, value) in fixture_environment {
        cmd.env(key, value);
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::{fd::AsRawFd, unix::process::CommandExt};
        let fd = payload.file.as_raw_fd();
        // Only async-signal-safe fchdir runs between fork and exec. This raw FD
        // remains owned by the borrowed Stage until all child IO/wait completes.
        unsafe {
            cmd.pre_exec(move || {
                if libc::fchdir(fd) == 0 {
                    Ok(())
                } else {
                    Err(std::io::Error::last_os_error())
                }
            });
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.current_dir(&payload.path).creation_flags(0x08000000);
    }
    let mut child = cmd.spawn().map_err(RunError::Spawn)?;
    let out = child.stdout.take().unwrap();
    let err = child.stderr.take().unwrap();
    fn drain(mut stream: impl std::io::Read) -> (Vec<u8>, bool) {
        let mut output = Vec::new();
        let mut complete = true;
        let mut buf = [0u8; 8192];
        loop {
            match stream.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    let keep = n.min(CAPTURE.saturating_sub(output.len()));
                    output.extend_from_slice(&buf[..keep]);
                    complete &= keep == n;
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    complete = false;
                    break;
                }
            }
        }
        complete &= std::str::from_utf8(&output).is_ok();
        (output, complete)
    }
    let stdout = std::thread::spawn(move || drain(out));
    let stderr = std::thread::spawn(move || drain(err));
    let a = stdout.join().unwrap_or_default();
    let b = stderr.join().unwrap_or_default();
    let status = child.wait().map_err(RunError::Completion)?;
    // Raw Git output (which can contain remote credentials) is never emitted.
    Ok(Captured {
        status,
        stdout: String::from_utf8_lossy(&a.0).into(),
        complete: a.1 && b.1,
    })
}

#[cfg(target_os = "linux")]
fn empty(folder: &Folder) -> std::io::Result<bool> {
    use std::os::fd::IntoRawFd;
    // fdopendir consumes only this duplicate; no pathname is followed.
    let duplicate = folder.file.try_clone()?.into_raw_fd();
    let dir = unsafe { libc::fdopendir(duplicate) };
    if dir.is_null() {
        unsafe {
            libc::close(duplicate);
        }
        return Err(std::io::Error::last_os_error());
    }
    unsafe {
        libc::rewinddir(dir);
    }
    let mut result = Ok(true);
    loop {
        unsafe {
            *libc::__errno_location() = 0;
        }
        let entry = unsafe { libc::readdir(dir) };
        if entry.is_null() {
            if unsafe { *libc::__errno_location() } != 0 {
                result = Err(std::io::Error::last_os_error());
            }
            break;
        }
        let name = unsafe { std::ffi::CStr::from_ptr((*entry).d_name.as_ptr()) }.to_bytes();
        if name != b"." && name != b".." {
            result = Ok(false);
            break;
        }
    }
    unsafe {
        libc::closedir(dir);
    }
    result
}
#[cfg(windows)]
fn empty(folder: &Folder) -> std::io::Result<bool> {
    Ok(fs::read_dir(&folder.path)?.next().is_none())
}

#[cfg(target_os = "linux")]
pub(super) fn open_payload(path: &Path, _rename: bool) -> std::io::Result<File> {
    platform::open(path, true)
}
#[cfg(windows)]
pub(super) fn open_payload(path: &Path, rename: bool) -> std::io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::*;
    let mut options = std::fs::OpenOptions::new();
    options
        .access_mode(FILE_GENERIC_READ | if rename { DELETE } else { 0 })
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | if rename { 0 } else { FILE_SHARE_DELETE })
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)
}
pub(super) fn check_payload(folder: &Folder, path: &Path) -> Result<(), Kind> {
    workspace::plain_directories(path).map_err(|_| Kind::Changed)?;
    let fresh = open_payload(path, false).map_err(|_| Kind::Changed)?;
    platform::private(&fresh).map_err(|_| Kind::Changed)?;
    if platform::identity(&fresh).ok().as_ref() != Some(&folder.identity)
        || platform::identity(&folder.file).ok().as_ref() != Some(&folder.identity)
    {
        return Err(Kind::Changed);
    }
    workspace::plain_directories(path).map_err(|_| Kind::Changed)
}

#[cfg(target_os = "linux")]
fn publish(owned: &mut Owned, destination: &Path) -> std::io::Result<File> {
    use std::{
        ffi::CString,
        os::{fd::AsRawFd, unix::ffi::OsStrExt},
    };
    let name = destination
        .file_name()
        .ok_or(std::io::ErrorKind::InvalidInput)?;
    let target = CString::new(name.as_bytes())?;
    let source = c"payload";
    if unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            owned.container.file.as_raw_fd(),
            source.as_ptr(),
            owned.parent.file.as_raw_fd(),
            target.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    } != 0
    {
        return Err(std::io::Error::last_os_error());
    }
    owned.parent.file.sync_all()?;
    owned.container.file.sync_all()?;
    owned.payload.file.try_clone()
}
#[cfg(windows)]
fn publish(owned: &mut Owned, destination: &Path) -> std::io::Result<File> {
    use std::os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::{
        Wdk::Storage::FileSystem::{
            FileRenameInformation, NtSetInformationFile, FILE_RENAME_INFORMATION,
        },
        Win32::{
            Foundation::RtlNtStatusToDosError, Storage::FileSystem::*, System::IO::IO_STATUS_BLOCK,
        },
    };
    // Keep a distinct read handle to the original object while changing access.
    // Any substituted path must still match this held identity before rename.
    let guard = open_payload(&owned.payload.path, false)?;
    if platform::identity(&guard).ok().as_ref() != Some(&owned.payload.identity) {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let old = std::mem::replace(&mut owned.payload.file, guard.try_clone()?);
    drop(old);
    let rename = open_payload(&owned.payload.path, true)?;
    if platform::identity(&rename).ok().as_ref() != Some(&owned.payload.identity) {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    owned.payload.file = rename;
    let parent = std::fs::OpenOptions::new()
        .access_mode(FILE_GENERIC_READ | FILE_ADD_SUBDIRECTORY | FILE_TRAVERSE)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
        .open(&owned.parent.path)?;
    if platform::identity(&parent).ok().as_ref() != Some(&owned.parent.identity) {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let name: Vec<u16> = destination
        .file_name()
        .ok_or(std::io::ErrorKind::InvalidInput)?
        .encode_wide()
        .chain(Some(0))
        .collect();
    // Native rename requires at least the full structure plus name storage,
    // including short names where offset + bytes is less than sizeof(struct).
    let size = std::mem::size_of::<FILE_RENAME_INFORMATION>() + name.len() * 2;
    let mut buffer = vec![0usize; size.div_ceil(std::mem::size_of::<usize>())];
    let info = buffer.as_mut_ptr().cast::<FILE_RENAME_INFORMATION>();
    unsafe {
        (*info).Anonymous.ReplaceIfExists = false;
        (*info).RootDirectory = parent.as_raw_handle();
        (*info).FileNameLength = ((name.len() - 1) * 2) as u32;
        std::ptr::copy_nonoverlapping(name.as_ptr(), (*info).FileName.as_mut_ptr(), name.len());
        // Use the native API's explicit target-directory-handle contract.
        // SetFileInformationByHandle rejected this relative move with error 87
        // on supported Windows CI. Do not fall back to a pathname rename.
        // open_payload uses a synchronous handle (no FILE_FLAG_OVERLAPPED), so
        // this call completes before its owned buffer/status storage is dropped.
        let mut io = IO_STATUS_BLOCK::default();
        let status = NtSetInformationFile(
            owned.payload.file.as_raw_handle(),
            &mut io,
            info.cast(),
            size as u32,
            FileRenameInformation,
        );
        if status != 0 {
            return Err(std::io::Error::from_raw_os_error(
                RtlNtStatusToDosError(status) as i32,
            ));
        }
    }
    // Reacquire a normal no-delete pin for subsequent Git/validation use. Never
    // perform more writes by path during this access transition. The original
    // object remains held, and a substituted final object refuses confirmation.
    let old = std::mem::replace(&mut owned.payload.file, guard.try_clone()?);
    drop(old);
    let pinned = platform::open(destination, true)?;
    if platform::identity(&pinned).ok().as_ref() != Some(&owned.payload.identity) {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    platform::private(&pinned).map_err(|_| std::io::ErrorKind::InvalidData)?;
    owned.payload.file = pinned.try_clone()?;
    Ok(pinned)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn git() -> PathBuf {
        resolve_git().expect("Native/local execution checks require the existing Git installation")
    }
    fn isolated(f: &Path) -> Vec<(String, OsString)> {
        let global = f.join("test-global.gitconfig");
        let system = f.join("test-system.gitconfig");
        fs::write(&global, b"").unwrap();
        fs::write(&system, b"").unwrap();
        vec![
            ("GIT_CONFIG_GLOBAL".into(), global.into_os_string()),
            ("GIT_CONFIG_SYSTEM".into(), system.into_os_string()),
            ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
        ]
    }
    fn env_ref(env: &[(String, OsString)]) -> Vec<(&str, &OsStr)> {
        env.iter()
            .map(|(k, v)| (k.as_str(), v.as_os_str()))
            .collect()
    }
    fn source(f: &Path, git: &Path, env: &[(&str, &OsStr)]) -> PathBuf {
        let source = f.join("source");
        fs::create_dir(&source).unwrap();
        let folder = Folder::inspect(&source).unwrap();
        let init = run(git, &folder, &["init".into(), "--quiet".into()], env).unwrap();
        assert!(init.status.success() && init.complete);
        fs::write(source.join("student.txt"), b"original project bytes").unwrap();
        assert!(run(
            git,
            &folder,
            &["add".into(), "--".into(), "student.txt".into()],
            env
        )
        .unwrap()
        .status
        .success());
        assert!(run(
            git,
            &folder,
            &[
                "-c".into(),
                "user.name=Fixture".into(),
                "-c".into(),
                "user.email=fixture@example.invalid".into(),
                "-c".into(),
                "commit.gpgsign=false".into(),
                "commit".into(),
                "--quiet".into(),
                "-m".into(),
                "fixture".into()
            ],
            env
        )
        .unwrap()
        .status
        .success());
        source
    }
    #[test]
    fn execution_real_git_uses_owned_payload_and_confirms_fresh_root_without_network() {
        let f = tempfile::tempdir().unwrap();
        let git = git();
        let env = isolated(f.path());
        let env = env_ref(&env);
        let source = source(f.path(), &git, &env);
        let parent = Folder::inspect(f.path()).unwrap();
        let owned = Owned::create(&parent).unwrap();
        assert!(empty(&owned.payload).unwrap());
        let cloned = run(
            &git,
            &owned.payload,
            &[
                "clone".into(),
                "--quiet".into(),
                "--".into(),
                source.into_os_string(),
                ".".into(),
            ],
            &env,
        )
        .unwrap();
        assert!(cloned.status.success() && cloned.complete);
        assert_eq!(
            fs::read(owned.payload.path.join("student.txt")).unwrap(),
            b"original project bytes"
        );
        let probe = run(
            &git,
            &owned.payload,
            &[
                "rev-parse".into(),
                "--is-inside-work-tree".into(),
                "--show-prefix".into(),
            ],
            &env,
        )
        .unwrap();
        assert_eq!(probe.stdout.replace("\r\n", "\n"), "true\n\n");
        assert!(!empty(&owned.payload).unwrap());
        owned.recheck().unwrap();
    }
    #[test]
    fn execution_real_clone_does_not_retarget_a_global_worktree_preference() {
        let f = tempfile::tempdir().unwrap();
        let git = git();
        let env = isolated(f.path());
        let source = source(f.path(), &git, &env_ref(&env));
        let outside = f.path().join("untouched-outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("keep.txt"), b"keep existing bytes").unwrap();
        let global = Path::new(&env[0].1);
        let text = format!(
            "[core]\n worktree = \"{}\"\n",
            outside.to_str().unwrap().replace('\\', "/")
        );
        fs::write(global, &text).unwrap();
        let parent = Folder::inspect(f.path()).unwrap();
        let owned = Owned::create(&parent).unwrap();
        let result = run(
            &git,
            &owned.payload,
            &[
                "clone".into(),
                "--quiet".into(),
                "--".into(),
                source.into_os_string(),
                ".".into(),
            ],
            &env_ref(&env),
        )
        .unwrap();
        assert!(result.status.success() && result.complete);
        assert_eq!(
            fs::read(owned.payload.path.join("student.txt")).unwrap(),
            b"original project bytes"
        );
        assert_eq!(
            fs::read(outside.join("keep.txt")).unwrap(),
            b"keep existing bytes"
        );
        assert_eq!(fs::read_dir(outside).unwrap().count(), 1);
        assert_eq!(fs::read(global).unwrap(), text.as_bytes());
    }

    #[test]
    fn execution_publication_keeps_occupied_files_directories_and_source_bytes() {
        let f = tempfile::tempdir().unwrap();
        let parent = Folder::inspect(f.path()).unwrap();
        for directory in [false, true] {
            let mut owned = Owned::create(&parent).unwrap();
            fs::write(owned.payload.path.join("keep.txt"), b"keep staged bytes").unwrap();
            let destination = f.path().join(if directory {
                "occupied-dir"
            } else {
                "occupied-file"
            });
            if directory {
                fs::create_dir(&destination).unwrap();
                fs::write(destination.join("keep.txt"), b"keep original bytes").unwrap();
            } else {
                fs::write(&destination, b"keep original bytes").unwrap();
            }
            assert!(publish(&mut owned, &destination).is_err());
            assert_eq!(
                fs::read(owned.payload.path.join("keep.txt")).unwrap(),
                b"keep staged bytes"
            );
            assert_eq!(
                fs::read(if directory {
                    destination.join("keep.txt")
                } else {
                    destination
                })
                .unwrap(),
                b"keep original bytes"
            );
        }
    }
    #[test]
    fn execution_publication_moves_exact_payload_once_without_replacing_anything() {
        let f = tempfile::tempdir().unwrap();
        let parent = Folder::inspect(f.path()).unwrap();
        let mut owned = Owned::create(&parent).unwrap();
        fs::write(owned.payload.path.join("keep.txt"), b"published bytes").unwrap();
        let destination = f.path().join("Published");
        let before = owned.payload.identity.clone();
        let pin = publish(&mut owned, &destination).unwrap();
        assert_eq!(platform::identity(&pin).unwrap(), before);
        check_payload(&owned.payload, &destination).unwrap();
        assert_eq!(
            fs::read(destination.join("keep.txt")).unwrap(),
            b"published bytes"
        );
        assert!(!owned.payload.path.exists());
        assert!(owned.container.path.exists());
        assert!(publish(&mut owned, &destination).is_err());
        assert_eq!(
            fs::read(destination.join("keep.txt")).unwrap(),
            b"published bytes"
        );
    }
    #[cfg(windows)]
    #[test]
    fn execution_windows_relative_publication_keeps_short_and_unicode_leaf_names() {
        let f = tempfile::tempdir().unwrap();
        let parent = Folder::inspect(f.path()).unwrap();
        for leaf in ["x", "学生 project"] {
            let mut owned = Owned::create(&parent).unwrap();
            let original = owned.payload.identity.clone();
            fs::write(
                owned.payload.path.join("keep.txt"),
                b"original staged bytes",
            )
            .unwrap();
            let destination = parent.path.join(leaf);
            let pin = publish(&mut owned, &destination).unwrap();
            assert_eq!(platform::identity(&pin).unwrap(), original);
            check_payload(&owned.payload, &destination).unwrap();
            assert_eq!(
                fs::read(destination.join("keep.txt")).unwrap(),
                b"original staged bytes"
            );
            assert!(!owned.payload.path.exists());
            assert!(owned.container.path.exists());
        }
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn execution_publication_refuses_symlink_destination_without_following_it() {
        let f = tempfile::tempdir().unwrap();
        let parent = Folder::inspect(f.path()).unwrap();
        let mut owned = Owned::create(&parent).unwrap();
        fs::write(owned.payload.path.join("keep.txt"), b"keep stage").unwrap();
        let external = f.path().join("External");
        fs::create_dir(&external).unwrap();
        let destination = f.path().join("Destination");
        std::os::unix::fs::symlink(&external, &destination).unwrap();
        assert!(publish(&mut owned, &destination).is_err());
        assert_eq!(fs::read_dir(external).unwrap().count(), 0);
        assert_eq!(
            fs::read(owned.payload.path.join("keep.txt")).unwrap(),
            b"keep stage"
        );
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn execution_git_cwd_stays_on_original_directory_after_path_replacement() {
        let f = tempfile::tempdir().unwrap();
        let parent = Folder::inspect(f.path()).unwrap();
        let owned = Owned::create(&parent).unwrap();
        let retained = f.path().join("Retained");
        fs::rename(&owned.container.path, &retained).unwrap();
        fs::create_dir(&owned.container.path).unwrap();
        fs::create_dir(&owned.payload.path).unwrap();
        let env = isolated(f.path());
        let result = run(
            &git(),
            &owned.payload,
            &["init".into(), "--quiet".into()],
            &env_ref(&env),
        )
        .unwrap();
        assert!(result.status.success() && result.complete);
        assert!(retained.join("payload").join(".git").is_dir());
        assert_eq!(fs::read_dir(&owned.payload.path).unwrap().count(), 0);
        assert!(owned.recheck().is_err());
    }
    fn configured(f: &Path) -> (configuration::Snapshot, PathBuf) {
        let primary = f.join("project-list.csv");
        let bytes: &[u8] = if cfg!(windows) {
            b"Name,Url,Folder\nNew,https://example.invalid/frozen,New\n"
        } else {
            b"name,url,branch,enabled\nNew,https://example.invalid/frozen,,true\n"
        };
        fs::write(&primary, bytes).unwrap();
        (
            configuration::capture_at(&primary, &f.join("absent-bundle.csv")).unwrap(),
            primary,
        )
    }
    fn local_rewrite(env: &[(String, OsString)], source: &Path, hook: Option<&Path>) -> Vec<u8> {
        let mut url = source.to_str().unwrap().replace('\\', "/");
        url = if url.starts_with('/') {
            format!("file://{url}")
        } else {
            format!("file:///{url}")
        };
        let mut text = format!("[url \"{url}\"]\n insteadOf = https://example.invalid/frozen\n[protocol \"file\"]\n allow = always\n[init]\n defaultBranch = student-choice\n");
        if let Some(hook) = hook {
            text.push_str(&format!(
                "[core]\n hooksPath = \"{}\"\n",
                hook.to_str().unwrap().replace('\\', "/")
            ));
        }
        let global = Path::new(
            &env.iter()
                .find(|(k, _)| k == "GIT_CONFIG_GLOBAL")
                .unwrap()
                .1,
        );
        fs::write(global, &text).unwrap();
        text.into_bytes()
    }
    #[test]
    fn execution_native_review_config_git_and_publication_preserve_sources_and_choices() {
        use super::super::super::super::tests::record_path;
        use super::super::super::tests::fixture;
        let (f, roots, workspace, bound) = fixture();
        let git = git();
        let env = isolated(&f.directory);
        let source = source(&f.directory, &git, &env_ref(&env));
        let global_before = local_rewrite(&env, &source, None);
        let reference_before = fs::read(record_path(&roots)).unwrap();
        let (config, _) = configured(&f.directory);
        let stage = prepare_at(review_at(&roots, &["New"]).unwrap(), "New", &roots).unwrap();
        let result = clone_at(stage, &config, &roots, &git, &env_ref(&env)).unwrap();
        assert_eq!(result.project_id(), "New");
        assert_eq!(result.path(), workspace.join("New"));
        assert_eq!(
            fs::read(result.path().join("student.txt")).unwrap(),
            b"original project bytes"
        );
        assert_eq!(fs::read(record_path(&roots)).unwrap(), reference_before);
        assert_eq!(fs::read(Path::new(&env[0].1)).unwrap(), global_before);
        assert_eq!(
            fs::read(bound.join("student work.txt")).unwrap(),
            b"keep dirty work"
        );
        let review = result.into_review();
        review.recheck_at(&roots).unwrap();
        assert!(matches!(
            prepare_at(review, "New", &roots).unwrap_err().kind(),
            Kind::ExistingDestination
        ));
    }
    #[test]
    fn execution_native_explicit_binding_publishes_at_selected_location_not_old_default() {
        use super::super::super::super::tests::record_path;
        use super::super::super::tests::fixture;
        let (f, roots, workspace, _) = fixture();
        let parent = roots.profile.join("Selected parent");
        platform::create_private_directory(&parent).unwrap();
        let selected = parent.join("Chosen folder 学生");
        let mut record: serde_json::Value =
            serde_json::from_slice(&fs::read(record_path(&roots)).unwrap()).unwrap();
        record["revision"] = serde_json::json!(2);
        record["projects"] =
            serde_json::json!([{"projectId":"New","path":selected.to_str().unwrap()}]);
        let bytes = serde_json::to_vec(&record).unwrap();
        assert!(matches!(
            save_review(review_roots(&roots).unwrap(), &bytes),
            Ok(SaveOutcome::Committed(_))
        ));
        let git = git();
        let env = isolated(&f.directory);
        let source = source(&f.directory, &git, &env_ref(&env));
        local_rewrite(&env, &source, None);
        let (config, _) = configured(&f.directory);
        let stage = prepare_at(review_at(&roots, &["New"]).unwrap(), "New", &roots).unwrap();
        assert_eq!(stage.destination(), selected);
        let result = clone_at(stage, &config, &roots, &git, &env_ref(&env)).unwrap();
        assert_eq!(result.path(), selected);
        assert_eq!(
            fs::read(selected.join("student.txt")).unwrap(),
            b"original project bytes"
        );
        assert!(!workspace.join("New").exists());
        assert_eq!(fs::read(record_path(&roots)).unwrap(), bytes);
    }

    #[test]
    fn execution_native_two_projects_keep_one_frozen_scope_and_advance_only_actual_objects() {
        use super::super::super::super::tests::record_path;
        use super::super::super::tests::fixture;
        let (f, roots, workspace, _) = fixture();
        let git = git();
        let env = isolated(&f.directory);
        let source = source(&f.directory, &git, &env_ref(&env));
        let global_before = local_rewrite(&env, &source, None);
        let primary = f.directory.join("two-projects.csv");
        let bytes: &[u8] = if cfg!(windows) {
            b"Name,Url,Folder\nFirst,https://example.invalid/frozen,First\nSecond,https://example.invalid/frozen,Second\n"
        } else {
            b"name,url,branch,enabled\nFirst,https://example.invalid/frozen,,true\nSecond,https://example.invalid/frozen,,true\n"
        };
        fs::write(&primary, bytes).unwrap();
        let config = configuration::capture_at(&primary, &f.directory.join("missing.csv")).unwrap();
        let original = fs::read(record_path(&roots)).unwrap();
        let mut review = review_at(&roots, &["First", "Second"]).unwrap();
        for (index, id) in ["First", "Second"].iter().enumerate() {
            let stage = prepare_at(review, id, &roots).unwrap();
            let result = clone_at(stage, &config, &roots, &git, &env_ref(&env)).unwrap();
            assert_eq!(result.project_id(), *id);
            review = result.into_review();
            review.recheck_at(&roots).unwrap();
            assert_eq!(review.projects()[index].state(), DestinationState::Existing);
            assert_eq!(
                fs::read(workspace.join(id).join("student.txt")).unwrap(),
                b"original project bytes"
            );
        }
        assert_eq!(fs::read(record_path(&roots)).unwrap(), original);
        assert_eq!(fs::read(&primary).unwrap(), bytes);
        assert_eq!(fs::read(Path::new(&env[0].1)).unwrap(), global_before);
    }
    #[test]
    fn execution_native_late_configuration_failure_never_rolls_back_publication_or_new_source() {
        use super::super::super::tests::fixture;
        let (f, roots, workspace, _) = fixture();
        let (config, primary) = configured(&f.directory);
        let mut stage = prepare_at(review_at(&roots, &["New"]).unwrap(), "New", &roots).unwrap();
        fs::write(
            stage.payload_path().join("keep.txt"),
            b"published data must survive",
        )
        .unwrap();
        let destination = stage.destination().to_path_buf();
        let pin = publish(&mut stage.owned, &destination).unwrap();
        fs::write(&primary, b"new source, do not restore old bytes").unwrap();
        let failure = finish(stage, &config, &roots, pin).unwrap_err();
        assert!(failure.publication_attempted);
        assert!(matches!(failure.reason, Reason::PublicationUnconfirmed));
        assert_eq!(
            fs::read(primary).unwrap(),
            b"new source, do not restore old bytes"
        );
        assert_eq!(
            fs::read(workspace.join("New").join("keep.txt")).unwrap(),
            b"published data must survive"
        );
    }
    #[test]
    fn execution_native_known_git_failure_keeps_final_absent_and_never_auto_retries() {
        use super::super::super::tests::fixture;
        let (f, roots, workspace, _) = fixture();
        let git = git();
        let env = isolated(&f.directory);
        local_rewrite(&env, &f.directory.join("nonexistent-source"), None);
        let (config, _) = configured(&f.directory);
        let stage = prepare_at(review_at(&roots, &["New"]).unwrap(), "New", &roots).unwrap();
        let failure = clone_at(stage, &config, &roots, &git, &env_ref(&env)).unwrap_err();
        assert!(matches!(failure.reason, Reason::GitFailed(Some(_))));
        assert!(!failure.publication_attempted && !workspace.join("New").exists());
        assert!(failure.staging_path.exists());
    }

    #[test]
    fn execution_native_changed_configuration_refuses_before_git_or_publication() {
        use super::super::super::tests::fixture;
        let (f, roots, workspace, _) = fixture();
        let (config, primary) = configured(&f.directory);
        let stage = prepare_at(review_at(&roots, &["New"]).unwrap(), "New", &roots).unwrap();
        let payload = stage.payload_path().to_path_buf();
        let bytes = fs::read(&primary).unwrap();
        fs::write(
            &primary,
            String::from_utf8(bytes)
                .unwrap()
                .replace("/frozen", "/changed"),
        )
        .unwrap();
        let result = clone_at(
            stage,
            &config,
            &roots,
            &f.directory.join("must-not-run"),
            &[],
        )
        .unwrap_err();
        assert!(matches!(result.reason, Reason::Configuration));
        assert!(!result.publication_attempted);
        assert_eq!(fs::read_dir(payload).unwrap().count(), 0);
        assert!(!workspace.join("New").exists());
    }
    #[test]
    fn execution_native_preexisting_partial_payload_cannot_be_reused() {
        use super::super::super::tests::fixture;
        let (f, roots, workspace, _) = fixture();
        let (config, _) = configured(&f.directory);
        let stage = prepare_at(review_at(&roots, &["New"]).unwrap(), "New", &roots).unwrap();
        let partial = stage.payload_path().join("partial.txt");
        fs::write(&partial, b"keep previous attempt").unwrap();
        let result = clone_at(
            stage,
            &config,
            &roots,
            &f.directory.join("must-not-run"),
            &[],
        )
        .unwrap_err();
        assert!(matches!(result.reason, Reason::Incomplete));
        assert!(!result.publication_attempted);
        assert_eq!(fs::read(partial).unwrap(), b"keep previous attempt");
        assert!(!workspace.join("New").exists());
    }
    #[test]
    fn execution_native_public_entry_refuses_privileged_account_before_git() {
        if !platform::ordinary_user() {
            use super::super::super::tests::fixture;
            let (f, roots, workspace, _) = fixture();
            let (config, _) = configured(&f.directory);
            let stage = prepare_at(review_at(&roots, &["New"]).unwrap(), "New", &roots).unwrap();
            let failure = clone_project(stage, &config).unwrap_err();
            assert!(matches!(failure.reason, Reason::NormalUserRequired));
            assert!(!failure.publication_attempted && !workspace.join("New").exists());
        }
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn execution_native_live_config_change_after_checkout_keeps_data_and_never_publishes() {
        use super::super::super::tests::fixture;
        use std::os::unix::fs::PermissionsExt;
        let (f, roots, workspace, _) = fixture();
        let git = git();
        let mut env = isolated(&f.directory);
        let source = source(&f.directory, &git, &env_ref(&env));
        let (config, primary) = configured(&f.directory);
        let hooks = f.directory.join("hooks");
        fs::create_dir(&hooks).unwrap();
        let hook = hooks.join("post-checkout");
        fs::write(
            &hook,
            b"#!/bin/sh\nprintf '%s' 'changed configuration' > \"$SDE_TEST_MUTATE_FILE\"\n",
        )
        .unwrap();
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o700)).unwrap();
        local_rewrite(&env, &source, Some(&hooks));
        env.push((
            "SDE_TEST_MUTATE_FILE".into(),
            primary.clone().into_os_string(),
        ));
        let stage = prepare_at(review_at(&roots, &["New"]).unwrap(), "New", &roots).unwrap();
        let payload = stage.payload_path().to_path_buf();
        let failed = clone_at(stage, &config, &roots, &git, &env_ref(&env)).unwrap_err();
        assert!(matches!(failed.reason, Reason::Configuration));
        assert!(!failed.publication_attempted && !workspace.join("New").exists());
        assert_eq!(fs::read(primary).unwrap(), b"changed configuration");
        assert_eq!(
            fs::read(payload.join("student.txt")).unwrap(),
            b"original project bytes"
        );
    }

    #[test]
    fn execution_native_phase_preserves_existing_folder_and_publishes_only_missing_project() {
        use super::super::super::super::tests::record_path;
        use super::super::super::tests::fixture;
        let (f, roots, workspace, bound) = fixture();
        let git = git();
        let env = isolated(&f.directory);
        let source = source(&f.directory, &git, &env_ref(&env));
        let global_before = local_rewrite(&env, &source, None);
        let primary = f.directory.join("phase.csv");
        let bytes: &[u8] = if cfg!(windows) {
            b"Name,Url,Folder\nCourse,https://example.invalid/never-fetch,Course\nNew,https://example.invalid/frozen,New\n"
        } else {
            b"name,url,branch,enabled\nCourse,https://example.invalid/never-fetch,,true\nNew,https://example.invalid/frozen,,true\n"
        };
        fs::write(&primary, bytes).unwrap();
        let config = configuration::capture_at(&primary, &f.directory.join("missing.csv")).unwrap();
        let original_reference = fs::read(record_path(&roots)).unwrap();
        let review = review_at(&roots, &["Course", "New"]).unwrap();
        assert_eq!(review.projects()[0].path(), bound);
        let mut calls = Vec::new();
        let mut safety_checks = 0;
        let result = project_phase_at(
            review,
            &config,
            &roots,
            || {
                safety_checks += 1;
                Ok(())
            },
            |stage, config| {
                calls.push(stage.project_id().to_string());
                clone_at(stage, config, &roots, &git, &env_ref(&env))
            },
        )
        .unwrap();
        assert_eq!(calls, ["New"]);
        assert_eq!(safety_checks, 3);
        result.recheck_at(&roots).unwrap();
        assert!(result
            .projects()
            .iter()
            .all(|project| project.state() == DestinationState::Existing));
        assert_eq!(
            fs::read(workspace.join("New/student.txt")).unwrap(),
            b"original project bytes"
        );
        assert_eq!(
            fs::read(bound.join("student work.txt")).unwrap(),
            b"keep dirty work"
        );
        assert_eq!(fs::read(record_path(&roots)).unwrap(), original_reference);
        assert_eq!(fs::read(&primary).unwrap(), bytes);
        assert_eq!(fs::read(Path::new(&env[0].1)).unwrap(), global_before);
        // A repeated reviewed phase may observe existing objects, never clone again.
        project_phase_at(
            result,
            &config,
            &roots,
            || Ok(()),
            |_, _| panic!("existing projects must not be cloned"),
        )
        .unwrap();
    }
    #[test]
    fn execution_native_phase_safety_denial_and_scope_change_stop_before_staging() {
        use super::super::super::tests::fixture;
        let (f, roots, workspace, _) = fixture();
        let (config, primary) = configured(&f.directory);
        let before = fs::read_dir(&workspace).unwrap().count();
        let result = project_phase_at(
            review_at(&roots, &["New"]).unwrap(),
            &config,
            &roots,
            || {
                Err(PhaseError::Safety(
                    crate::safety::Decision::BlockActivityUnknown,
                ))
            },
            |_, _| panic!("blocked safety must not launch Git"),
        );
        assert!(matches!(
            result,
            Err(PhaseError::Safety(
                crate::safety::Decision::BlockActivityUnknown
            ))
        ));
        assert_eq!(fs::read_dir(&workspace).unwrap().count(), before);
        let mismatched = project_phase_at(
            review_at(&roots, &["Other"]).unwrap(),
            &config,
            &roots,
            || Ok(()),
            |_, _| panic!("mismatched scope must not launch Git"),
        );
        assert!(matches!(mismatched, Err(PhaseError::Configuration)));
        fs::write(primary, b"changed bytes").unwrap();
        let changed = project_phase_at(
            review_at(&roots, &["New"]).unwrap(),
            &config,
            &roots,
            || Ok(()),
            |_, _| panic!("changed configuration must not launch Git"),
        );
        assert!(matches!(changed, Err(PhaseError::Configuration)));
        assert_eq!(fs::read_dir(&workspace).unwrap().count(), before);
    }
    #[test]
    fn execution_native_phase_late_source_change_keeps_first_publication_and_stops_next_project() {
        use super::super::super::tests::fixture;
        let (f, roots, workspace, bound) = fixture();
        let git = git();
        let env = isolated(&f.directory);
        let source = source(&f.directory, &git, &env_ref(&env));
        local_rewrite(&env, &source, None);
        let primary = f.directory.join("phase-late.csv");
        let bytes: &[u8] = if cfg!(windows) {
            b"Name,Url,Folder\nFirst,https://example.invalid/frozen,First\nSecond,https://example.invalid/frozen,Second\n"
        } else {
            b"name,url,branch,enabled\nFirst,https://example.invalid/frozen,,true\nSecond,https://example.invalid/frozen,,true\n"
        };
        fs::write(&primary, bytes).unwrap();
        let config = configuration::capture_at(&primary, &f.directory.join("missing.csv")).unwrap();
        let mut calls = 0;
        let result = project_phase_at(
            review_at(&roots, &["First", "Second"]).unwrap(),
            &config,
            &roots,
            || Ok(()),
            |stage, config| {
                calls += 1;
                let published = clone_at(stage, config, &roots, &git, &env_ref(&env))?;
                fs::write(&primary, b"newer source must be retained").unwrap();
                Ok(published)
            },
        );
        assert!(matches!(result, Err(PhaseError::Configuration)));
        assert_eq!(calls, 1);
        assert_eq!(
            fs::read(workspace.join("First/student.txt")).unwrap(),
            b"original project bytes"
        );
        assert!(!workspace.join("Second").exists());
        assert_eq!(
            fs::read(&primary).unwrap(),
            b"newer source must be retained"
        );
        assert_eq!(
            fs::read(bound.join("student work.txt")).unwrap(),
            b"keep dirty work"
        );
    }
    #[test]
    fn execution_probe_child() {
        let Some(mode) = std::env::var_os("SDE_EXECUTION_TEST_MODE") else {
            return;
        };
        fs::write("child.txt", b"owned child ran here").unwrap();
        match mode.to_str().unwrap() {
            "overflow" => {
                use std::io::Write;
                std::io::stdout()
                    .write_all(&vec![b'x'; CAPTURE + 1])
                    .unwrap();
            }
            "invalid" => {
                use std::io::Write;
                std::io::stdout().write_all(&[0xff]).unwrap();
            }
            "failed" => std::process::exit(9),
            _ => panic!("Unknown owned fixture mode"),
        }
    }
    #[test]
    fn execution_drains_owned_child_and_never_certifies_incomplete_capture() {
        let f = tempfile::tempdir().unwrap();
        let parent = Folder::inspect(f.path()).unwrap();
        for mode in ["overflow", "invalid", "failed"] {
            let owned = Owned::create(&parent).unwrap();
            let module = module_path!().split_once("::").unwrap().1;
            let result = run(
                &std::env::current_exe().unwrap(),
                &owned.payload,
                &[
                    "--exact".into(),
                    format!("{module}::execution_probe_child").into(),
                    "--nocapture".into(),
                ],
                &[("SDE_EXECUTION_TEST_MODE", OsStr::new(mode))],
            )
            .unwrap();
            assert_eq!(
                fs::read(owned.payload.path.join("child.txt")).unwrap(),
                b"owned child ran here"
            );
            assert!(result.stdout.len() <= CAPTURE);
            if mode == "failed" {
                assert_eq!(result.status.code(), Some(9));
            } else {
                assert!(result.status.success());
                assert!(!result.complete);
            }
        }
    }
}
