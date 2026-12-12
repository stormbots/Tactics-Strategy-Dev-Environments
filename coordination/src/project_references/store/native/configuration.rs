//! Read-only configuration snapshot for GUI setup review. Fixed native source
//! priority, bounded stable reads and exact content comparison; no execution,
//! trust certification, credentials export or destination-write authority.
use super::*;
use crate::project_references::configuration::{decode, Project, MAX_BYTES};
use std::io::Read;

pub struct Snapshot {
    primary: PathBuf,
    bundled: PathBuf,
    bytes: Vec<u8>,
    projects: Vec<Project>,
}

const UNAVAILABLE: &str = "SDE could not read the project list for setup. Create a support report, then review setup again.";
const CHANGED: &str =
    "The project list changed after review. Review the current setup details before continuing.";

// A missing fixed primary is allowed to use the bundled first-use list. A
// denied, linked, malformed, oversized or changing primary never falls back.
fn missing_anchor(path: &Path) -> Result<(PathBuf, File, String), String> {
    let mut parent = path.parent().ok_or(UNAVAILABLE)?;
    loop {
        match fs::symlink_metadata(parent) {
            Ok(_) => {
                let (pin, identity) = workspace::inspect(parent).map_err(|_| UNAVAILABLE)?;
                return Ok((parent.into(), pin, identity));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                parent = parent.parent().ok_or(UNAVAILABLE)?
            }
            Err(_) => return Err(UNAVAILABLE.into()),
        }
    }
}

fn read(path: &Path) -> Result<Option<Vec<u8>>, String> {
    if !safe(path) {
        return Err(UNAVAILABLE.into());
    }
    let metadata = match fs::symlink_metadata(path) {
        Ok(value) => value,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let (anchor, pin, identity) = missing_anchor(path)?;
            match fs::symlink_metadata(path) {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                _ => return Err(CHANGED.into()),
            }
            let (fresh_anchor, _fresh, current) = missing_anchor(path)?;
            if fresh_anchor != anchor
                || current != identity
                || platform::identity(&pin).map_err(|_| CHANGED)? != identity
            {
                return Err(CHANGED.into());
            }
            return Ok(None);
        }
        Err(_) => return Err(UNAVAILABLE.into()),
    };
    if !metadata.is_file() || metadata.file_type().is_symlink() || platform::linked(&metadata) {
        return Err(UNAVAILABLE.into());
    }
    let parent = path.parent().ok_or(UNAVAILABLE)?;
    let (parent_pin, parent_identity) = workspace::inspect(parent).map_err(|_| UNAVAILABLE)?;
    let file = platform::open(path, false).map_err(|_| UNAVAILABLE)?;
    if !file.metadata().map_err(|_| UNAVAILABLE)?.is_file() {
        return Err(UNAVAILABLE.into());
    }
    let identity = platform::identity(&file).map_err(|_| UNAVAILABLE)?;
    let mut bytes = Vec::new();
    (&file)
        .take((MAX_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| UNAVAILABLE)?;
    if bytes.len() > MAX_BYTES {
        return Err(UNAVAILABLE.into());
    }
    let fresh = platform::open(path, false).map_err(|_| CHANGED)?;
    let (_fresh_parent, current_parent) = workspace::inspect(parent).map_err(|_| CHANGED)?;
    if platform::identity(&file).map_err(|_| CHANGED)? != identity
        || platform::identity(&fresh).map_err(|_| CHANGED)? != identity
        || platform::identity(&parent_pin).map_err(|_| CHANGED)? != parent_identity
        || current_parent != parent_identity
    {
        return Err(CHANGED.into());
    }
    Ok(Some(bytes))
}

pub(super) fn capture_at(primary: &Path, bundled: &Path) -> Result<Snapshot, String> {
    let bytes = match read(primary)? {
        Some(bytes) => bytes,
        None => read(bundled)?.ok_or(UNAVAILABLE)?,
    };
    let projects = decode(&bytes, current_platform()).map_err(|_| UNAVAILABLE)?;
    let current = match read(primary)? {
        Some(value) => value,
        None => read(bundled)?.ok_or(UNAVAILABLE)?,
    };
    if current != bytes {
        return Err(CHANGED.into());
    }
    Ok(Snapshot {
        primary: primary.into(),
        bundled: bundled.into(),
        bytes,
        projects,
    })
}
impl Snapshot {
    pub fn projects(&self) -> &[Project] {
        &self.projects
    }
    pub fn recheck(&self) -> Result<(), String> {
        if !platform::ordinary_user() {
            return Err(UNAVAILABLE.into());
        }
        self.recheck_at()
    }
    pub(super) fn recheck_at(&self) -> Result<(), String> {
        let current = capture_at(&self.primary, &self.bundled)?;
        if current.bytes != self.bytes {
            return Err(CHANGED.into());
        }
        Ok(())
    }
}

/// Called only with the application's resolved bundled backend root, never a
/// path from IPC. Primary paths match the existing profile scripts. Exact bytes
/// may move from bundled fallback to installed config during first-use setup;
/// equal content is not a preference-generation or package-trust assertion.
fn source_paths(bundled_backend: &Path) -> (PathBuf, PathBuf) {
    #[cfg(windows)]
    return (
        PathBuf::from(r"C:\ProgramData\SkyviewRobotics\repositories.csv"),
        bundled_backend
            .join("chocolatey")
            .join("tools")
            .join("repositories.csv"),
    );
    #[cfg(target_os = "linux")]
    (
        PathBuf::from("/etc/skyview-robotics/student-dev/repositories.csv"),
        bundled_backend.join("linux").join("repositories.csv"),
    )
}

pub fn capture(bundled_backend: &Path) -> Result<Snapshot, String> {
    if !platform::ordinary_user() {
        return Err(UNAVAILABLE.into());
    }
    let (primary, bundled) = source_paths(bundled_backend);
    capture_at(&primary, &bundled)
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Fixture;
    use super::*;
    fn bytes() -> &'static [u8] {
        if cfg!(windows) {
            b"Name,Url,Folder\n"
        } else {
            b"name,url,branch,enabled\n"
        }
    }
    fn files() -> (Fixture, PathBuf, PathBuf) {
        let f = Fixture::new();
        let primary = f.directory.join("machine").join("repositories.csv");
        let bundled = f.directory.join("bundled.csv");
        fs::write(&bundled, bytes()).unwrap();
        (f, primary, bundled)
    }
    #[test]
    fn native_source_paths_preserve_component_separators_and_fixed_priority() {
        let f = Fixture::new();
        let (primary, bundled) = source_paths(&f.directory);
        assert!(safe(&primary));
        assert!(safe(&bundled));
        let expected = if cfg!(windows) {
            f.directory
                .join("chocolatey")
                .join("tools")
                .join("repositories.csv")
        } else {
            f.directory.join("linux").join("repositories.csv")
        };
        assert_eq!(bundled, expected);
        assert_ne!(primary, bundled);
    }
    #[test]
    fn read_review_cancel_create_nothing_and_identical_first_use_copy_remains_bound() {
        let (_f, primary, bundled) = files();
        let before = fs::read(&bundled).unwrap();
        let snapshot = capture_at(&primary, &bundled).unwrap();
        assert_eq!(snapshot.projects().len(), 0);
        snapshot.recheck_at().unwrap();
        assert!(!primary.parent().unwrap().exists());
        fs::create_dir(primary.parent().unwrap()).unwrap();
        fs::write(&primary, &before).unwrap();
        snapshot.recheck_at().unwrap();
        drop(snapshot);
        assert_eq!(fs::read(&bundled).unwrap(), before);
        assert_eq!(fs::read(&primary).unwrap(), before);
    }
    #[test]
    fn changed_current_content_refuses_even_when_the_project_count_is_unchanged() {
        let (_f, primary, bundled) = files();
        let snapshot = capture_at(&primary, &bundled).unwrap();
        let mut changed = bytes().to_vec();
        changed.extend_from_slice(b"\n");
        fs::write(&bundled, &changed).unwrap();
        assert!(snapshot.recheck_at().is_err());
        assert_eq!(fs::read(&bundled).unwrap(), changed);
        assert!(!primary.exists());
    }
    #[test]
    fn primary_priority_is_fixed_and_missing_all_sources_never_means_zero_projects() {
        let (_f, primary, bundled) = files();
        fs::remove_file(&bundled).unwrap();
        assert!(capture_at(&primary, &bundled).is_err());
        assert!(!primary.parent().unwrap().exists());
        fs::create_dir(primary.parent().unwrap()).unwrap();
        fs::write(&primary, bytes()).unwrap();
        let snapshot = capture_at(&primary, &bundled).unwrap();
        fs::write(&bundled, b"malformed unused fallback").unwrap();
        snapshot.recheck_at().unwrap();
        assert_eq!(snapshot.projects().len(), 0);
        assert_eq!(fs::read(&primary).unwrap(), bytes());
    }

    #[test]
    fn invalid_oversized_or_nonfile_primary_never_uses_a_valid_bundled_list() {
        let (_f, primary, bundled) = files();
        fs::create_dir(primary.parent().unwrap()).unwrap();
        fs::write(&primary, b"invalid config").unwrap();
        assert!(capture_at(&primary, &bundled).is_err());
        fs::write(&primary, vec![b'x'; MAX_BYTES + 1]).unwrap();
        assert!(capture_at(&primary, &bundled).is_err());
        fs::remove_file(&primary).unwrap();
        fs::create_dir(&primary).unwrap();
        assert!(capture_at(&primary, &bundled).is_err());
        assert_eq!(fs::read(&bundled).unwrap(), bytes());
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn linked_fifo_and_denied_primary_are_unavailable_without_repair_or_fallback() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let (_f, primary, bundled) = files();
        fs::create_dir(primary.parent().unwrap()).unwrap();
        symlink(&bundled, &primary).unwrap();
        assert!(capture_at(&primary, &bundled).is_err());
        fs::remove_file(&primary).unwrap();
        let name = std::ffi::CString::new(primary.to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        assert!(capture_at(&primary, &bundled).is_err());
        fs::remove_file(&primary).unwrap();
        fs::write(&primary, bytes()).unwrap();
        if platform::ordinary_user() {
            fs::set_permissions(&primary, fs::Permissions::from_mode(0o000)).unwrap();
            let result = capture_at(&primary, &bundled);
            let mode = fs::metadata(&primary).unwrap().permissions().mode() & 0o777;
            fs::set_permissions(&primary, fs::Permissions::from_mode(0o600)).unwrap();
            assert!(result.is_err());
            assert_eq!(mode, 0);
        }
        fs::remove_file(&primary).unwrap();
        fs::remove_dir(primary.parent().unwrap()).unwrap();
        symlink(
            primary.parent().unwrap().parent().unwrap(),
            primary.parent().unwrap(),
        )
        .unwrap();
        assert!(capture_at(&primary, &bundled).is_err());
        assert!(fs::symlink_metadata(primary.parent().unwrap())
            .unwrap()
            .file_type()
            .is_symlink());
    }
}
