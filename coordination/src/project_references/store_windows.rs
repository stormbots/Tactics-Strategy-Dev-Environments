//! Windows handles/ACLs for data-only per-account reference observations.
use super::*;
use std::{
    ffi::c_void,
    os::windows::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::{AsRawHandle, FromRawHandle},
    },
    ptr,
};
use windows_sys::Win32::{
    Foundation::*,
    Security::{Authorization::*, *},
    Storage::FileSystem::*,
    System::Threading::{GetCurrentProcess, OpenProcessToken},
};

fn wide(value: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    value.as_ref().encode_wide().chain(Some(0)).collect()
}

fn sid(kind: WELL_KNOWN_SID_TYPE) -> Result<Vec<u32>, Unavailable> {
    let mut value = vec![0u32; 17];
    let mut bytes = 68;
    if unsafe { CreateWellKnownSid(kind, ptr::null_mut(), value.as_mut_ptr().cast(), &mut bytes) }
        == 0
    {
        return Err(Unavailable::Storage);
    }
    Ok(value)
}

pub(super) fn ordinary_user() -> bool {
    let Ok(admins) = sid(WinBuiltinAdministratorsSid) else {
        return false;
    };
    let mut member = 0;
    unsafe {
        CheckTokenMembership(ptr::null_mut(), admins.as_ptr() as PSID, &mut member) != 0
            && member == 0
    }
}

fn user() -> Result<Vec<usize>, Unavailable> {
    let mut token = ptr::null_mut();
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(Unavailable::Storage);
    }
    let mut bytes = 0;
    unsafe { GetTokenInformation(token, TokenUser, ptr::null_mut(), 0, &mut bytes) };
    if bytes == 0 || bytes > 65536 {
        unsafe { CloseHandle(token) };
        return Err(Unavailable::Storage);
    }
    let mut value = vec![0usize; (bytes as usize).div_ceil(std::mem::size_of::<usize>())];
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            value.as_mut_ptr().cast(),
            bytes,
            &mut bytes,
        )
    };
    unsafe { CloseHandle(token) };
    if ok == 0 {
        return Err(Unavailable::Storage);
    }
    Ok(value)
}

fn equal(a: PSID, b: PSID) -> bool {
    !a.is_null() && !b.is_null() && unsafe { EqualSid(a, b) != 0 }
}

#[derive(Clone, Copy)]
enum Protection {
    Ancestor,
    OsProfile,
    AccountDirectory,
    Private,
}

fn security(file: &File, protection: Protection) -> Result<(), Unavailable> {
    let user = user()?;
    let user_sid = unsafe { (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    let system = sid(WinLocalSystemSid)?;
    let admins = sid(WinBuiltinAdministratorsSid)?;
    let trusted = |value| {
        equal(value, user_sid)
            || equal(value, system.as_ptr() as PSID)
            || equal(value, admins.as_ptr() as PSID)
    };
    let mut owner = ptr::null_mut();
    let mut acl: *mut ACL = ptr::null_mut();
    let mut descriptor = ptr::null_mut();
    if unsafe {
        GetSecurityInfo(
            file.as_raw_handle(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut owner,
            ptr::null_mut(),
            &mut acl,
            ptr::null_mut(),
            &mut descriptor,
        )
    } != ERROR_SUCCESS
    {
        return Err(Unavailable::Storage);
    }
    let checked = (|| {
        let mut servicing = ptr::null_mut();
        if unsafe {
            ConvertStringSidToSidW(
                wide("S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464").as_ptr(),
                &mut servicing,
            )
        } == 0
        {
            return Err(Unavailable::Storage);
        }
        let trusted_parent = |value| trusted(value) || equal(value, servicing);
        let owner_ok = match protection {
            Protection::Ancestor => trusted_parent(owner),
            Protection::OsProfile => trusted(owner),
            _ => equal(owner, user_sid),
        };
        // Make a separate result so the allocated SID is freed on every refusal.
        let result = (|| {
            if !owner_ok || acl.is_null() {
                return Err(Unavailable::Storage);
            }
            let relevant = DELETE
                | WRITE_DAC
                | WRITE_OWNER
                | FILE_DELETE_CHILD
                | GENERIC_WRITE
                | GENERIC_ALL
                | if !matches!(protection, Protection::Ancestor) {
                    FILE_WRITE_DATA | FILE_APPEND_DATA | FILE_WRITE_EA | FILE_WRITE_ATTRIBUTES
                } else {
                    0
                }
                | if matches!(protection, Protection::Private) {
                    FILE_READ_DATA | GENERIC_READ
                } else {
                    0
                };
            for index in 0..unsafe { (*acl).AceCount } as u32 {
                let mut ace: *mut c_void = ptr::null_mut();
                if unsafe { GetAce(acl, index, &mut ace) } == 0 || ace.is_null() {
                    return Err(Unavailable::Storage);
                }
                let header = unsafe { &*ace.cast::<ACE_HEADER>() };
                if u32::from(header.AceFlags) & INHERIT_ONLY_ACE != 0 || header.AceType == 1 {
                    continue;
                }
                if header.AceType != 0 {
                    return Err(Unavailable::Storage);
                }
                let allow = unsafe { &*ace.cast::<ACCESS_ALLOWED_ACE>() };
                let trustee = ptr::addr_of!(allow.SidStart) as PSID;
                let allowed = match protection {
                    Protection::Ancestor => trusted_parent(trustee),
                    _ => trusted(trustee),
                };
                if allow.Mask & relevant != 0 && !allowed {
                    return Err(Unavailable::Storage);
                }
            }
            Ok(())
        })();
        unsafe { LocalFree(servicing) };
        result
    })();
    unsafe { LocalFree(descriptor) };
    checked
}

pub(super) fn linked(metadata: &Metadata) -> bool {
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

pub(super) fn parent(path: &Path, _: &Metadata) -> Result<(), Unavailable> {
    let file = open(path, true).map_err(|_| Unavailable::Storage)?;
    security(&file, Protection::Ancestor)
}

pub(super) fn open(path: &Path, directory: bool) -> std::io::Result<File> {
    let mut options = OpenOptions::new();
    options
        .access_mode(FILE_GENERIC_READ)
        // Child publication can require write access to its parent directory.
        // Keep the directory pinned against deletion/rename, while record
        // handles still exclude both write and delete sharing.
        .share_mode(FILE_SHARE_READ | if directory { FILE_SHARE_WRITE } else { 0 })
        .custom_flags(
            FILE_FLAG_OPEN_REPARSE_POINT
                | if directory {
                    FILE_FLAG_BACKUP_SEMANTICS
                } else {
                    0
                },
        );
    options.open(path)
}

fn info(file: &File) -> Result<BY_HANDLE_FILE_INFORMATION, Unavailable> {
    let mut info = unsafe { std::mem::zeroed::<BY_HANDLE_FILE_INFORMATION>() };
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0
        || info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
    {
        return Err(Unavailable::Storage);
    }
    Ok(info)
}

pub(super) fn private(file: &File) -> Result<(), Unavailable> {
    let info = info(file)?;
    if info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0 && info.nNumberOfLinks != 1 {
        return Err(Unavailable::Storage);
    }
    security(file, Protection::Private)
}

// Only the current token's OS-known-folder profile anchor uses this policy.
// Profile Service may assign SYSTEM/Administrators ownership. Apply the same
// full mutation-ACL checks as account data; private data still requires self.
pub(super) fn profile_directory(file: &File) -> Result<(), Unavailable> {
    if info(file)?.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
        return Err(Unavailable::Storage);
    }
    security(file, Protection::OsProfile)
}

pub(super) fn account_directory(file: &File) -> Result<(), Unavailable> {
    if info(file)?.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
        return Err(Unavailable::Storage);
    }
    security(file, Protection::AccountDirectory)
}

pub(super) fn identity(file: &File) -> Result<String, Unavailable> {
    let i = info(file)?;
    let change = if i.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
        String::new()
    } else {
        format!(
            ":{}:{}:{}:{}",
            i.nFileSizeHigh,
            i.nFileSizeLow,
            i.ftLastWriteTime.dwHighDateTime,
            i.ftLastWriteTime.dwLowDateTime
        )
    };
    Ok(format!(
        "{}:{}:{}:{}:{}{}",
        i.dwVolumeSerialNumber,
        i.nFileIndexHigh,
        i.nFileIndexLow,
        i.ftCreationTime.dwHighDateTime,
        i.ftCreationTime.dwLowDateTime,
        change
    ))
}

pub(super) fn object_identity(file: &File) -> Result<String, Unavailable> {
    let i = info(file)?;
    Ok(format!(
        "{}:{}:{}:{}:{}",
        i.dwVolumeSerialNumber,
        i.nFileIndexHigh,
        i.nFileIndexLow,
        i.ftCreationTime.dwHighDateTime,
        i.ftCreationTime.dwLowDateTime
    ))
}

fn with_private_attributes<T>(
    action: impl FnOnce(&SECURITY_ATTRIBUTES) -> std::io::Result<T>,
) -> std::io::Result<T> {
    let user = user().map_err(|_| std::io::ErrorKind::PermissionDenied)?;
    let user_sid = unsafe { (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    let mut raw_sid = ptr::null_mut();
    if unsafe { ConvertSidToStringSidW(user_sid, &mut raw_sid) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    let mut length = 0;
    while length < 4096 && unsafe { *raw_sid.add(length) } != 0 {
        length += 1
    }
    let sid = String::from_utf16(unsafe { std::slice::from_raw_parts(raw_sid, length) });
    unsafe { LocalFree(raw_sid.cast()) };
    let sid = sid.map_err(|_| std::io::ErrorKind::InvalidData)?;
    let sddl = wide(format!("O:{sid}D:P(A;;FA;;;{sid})(A;;FA;;;SY)(A;;FA;;;BA)"));
    let mut descriptor = ptr::null_mut();
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            ptr::null_mut(),
        )
    } == 0
    {
        return Err(std::io::Error::last_os_error());
    }
    let attributes = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor,
        bInheritHandle: 0,
    };
    let result = action(&attributes);
    unsafe { LocalFree(descriptor) };
    result
}

pub(super) fn create_private(path: &Path) -> std::io::Result<File> {
    with_private_attributes(|attributes| {
        let handle = unsafe {
            CreateFileW(
                wide(path).as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                attributes,
                CREATE_NEW,
                FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OPEN_REPARSE_POINT,
                ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(std::io::Error::last_os_error());
        }
        Ok(unsafe { File::from_raw_handle(handle) })
    })
}

pub(super) fn create_private_directory(path: &Path) -> std::io::Result<()> {
    with_private_attributes(|attributes| {
        if unsafe { CreateDirectoryW(wide(path).as_ptr(), attributes) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    })
}

pub(super) fn open_gate(path: &Path) -> std::io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
}

pub(super) fn lock_gate(_: &File) -> std::io::Result<()> {
    // The read/write handle already denies all sharing, including another writer.
    Ok(())
}

pub(super) fn publish(source: &Path, destination: &Path, replace: bool) -> std::io::Result<()> {
    let flags = MOVEFILE_WRITE_THROUGH
        | if replace {
            MOVEFILE_REPLACE_EXISTING
        } else {
            0
        };
    if unsafe { MoveFileExW(wide(source).as_ptr(), wide(destination).as_ptr(), flags) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

pub(super) fn sync_directory(_: &File) -> std::io::Result<()> {
    // publish uses WRITE_THROUGH; Windows does not support the Unix directory
    // fsync contract through this read-only directory handle.
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_directory_allows_child_publication_and_record_handles_stay_read_only() {
        use std::io::Write;
        let f = super::super::tests::Fixture::new();
        let directory = open(&f.directory, true).unwrap();
        private(&directory).unwrap();
        let source = f.directory.join("publication-stage.json");
        let destination = f.directory.join("published.json");
        let mut file = create_private(&source).unwrap();
        file.write_all(b"retained private bytes").unwrap();
        file.sync_all().unwrap();
        drop(file);
        publish(&source, &destination, false).expect("native child publication with pinned parent");
        assert_eq!(fs::read(&destination).unwrap(), b"retained private bytes");
        assert!(!source.exists());
        assert!(
            fs::rename(&f.directory, f.directory.with_file_name("moved-store")).is_err(),
            "the open directory must still deny delete/rename sharing"
        );
        let record = open(&destination, false).unwrap();
        private(&record).unwrap();
        assert!(
            OpenOptions::new().write(true).open(&destination).is_err(),
            "the record handle must still exclude write sharing"
        );
        assert!(
            fs::rename(&destination, &source).is_err(),
            "the record handle must still exclude delete/rename sharing"
        );
        assert_eq!(fs::read(&destination).unwrap(), b"retained private bytes");
        drop(record);
        drop(directory);
    }
}
