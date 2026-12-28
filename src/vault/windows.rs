//! A protected per-user directory. Files inherit its single allow ACE.
pub(super) mod keychain;

use std::fs::{self, File};
use std::io::ErrorKind;
use std::mem::{size_of, size_of_val};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, ERROR_SHARING_VIOLATION, GetLastError, LocalFree,
};
use windows_sys::Win32::Security::Authorization::{GetSecurityInfo, SE_FILE_OBJECT};
use windows_sys::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACL, ACL_REVISION, AddAccessAllowedAceEx, CONTAINER_INHERIT_ACE, CopySid,
    DACL_SECURITY_INFORMATION, EqualSid, GetAce, GetSecurityDescriptorControl, GetTokenInformation,
    INHERIT_ONLY_ACE, InitializeAcl, InitializeSecurityDescriptor, OBJECT_INHERIT_ACE,
    OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SE_DACL_PROTECTED, SECURITY_ATTRIBUTES,
    SECURITY_DESCRIPTOR, SECURITY_MAX_SID_SIZE, SetSecurityDescriptorControl,
    SetSecurityDescriptorDacl, SetSecurityDescriptorOwner, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CreateDirectoryW, FILE_ALL_ACCESS, FILE_ATTRIBUTE_DIRECTORY,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, GetFileInformationByHandle,
    READ_CONTROL,
};
use windows_sys::Win32::System::SystemServices::{
    ACCESS_ALLOWED_ACE_TYPE, SECURITY_DESCRIPTOR_REVISION,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

use super::LOCK_RETRY;

const LOCK_FILE: &str = "recap.lock";
const INHERIT: u32 = OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE;
const SID_WORDS: usize = (SECURITY_MAX_SID_SIZE as usize).div_ceil(size_of::<u32>());

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Directory,
    File,
}

fn require_success(result: i32) -> Result<(), ()> {
    if result == 0 {
        return Err(());
    }
    Ok(())
}

pub(super) struct Lock {
    pub root: PathBuf,
    user: User,
    _directory: File,
    exclusive: File,
}

impl Lock {
    pub fn acquire(root: &Path, wait: Duration) -> Result<Self, ()> {
        if !root.is_absolute() {
            return Err(());
        }

        for parent in root.ancestors().skip(1) {
            let attrs = parent.symlink_metadata().map_err(|_| ())?.file_attributes();
            if attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return Err(());
            }
        }

        let user = User::current()?;
        user.create_directory(root)?;

        // Keep the directory open without FILE_SHARE_DELETE so the root cannot
        // be renamed or replaced while SQLite is using its paths.
        let directory = File::options()
            .access_mode(READ_CONTROL | FILE_READ_ATTRIBUTES)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(root)
            .map_err(|_| ())?;
        user.check(&directory, Kind::Directory)?;

        let deadline = Instant::now() + wait;
        let exclusive = loop {
            let result = File::options()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .share_mode(0)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
                .open(root.join(LOCK_FILE));
            match result {
                Ok(file) => {
                    break file;
                }
                Err(error)
                    if error.raw_os_error() == Some(ERROR_SHARING_VIOLATION as i32)
                        && Instant::now() < deadline =>
                {
                    std::thread::sleep(LOCK_RETRY);
                }
                Err(_) => {
                    return Err(());
                }
            }
        };
        user.check(&exclusive, Kind::File)?;

        Ok(Self {
            root: root.to_owned(),
            user,
            _directory: directory,
            exclusive,
        })
    }

    pub fn exists(&self, path: &Path) -> Result<bool, ()> {
        let result = File::options()
            .access_mode(READ_CONTROL | FILE_READ_ATTRIBUTES)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path);

        match result {
            Ok(file) => {
                self.user.check(&file, Kind::File)?;
                Ok(true)
            }
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
            Err(_) => Err(()),
        }
    }

    pub fn create(&self, path: &Path) -> Result<(), ()> {
        let file = File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
            .map_err(|_| ())?;
        self.user.check(&file, Kind::File)
    }

    pub fn release(self) -> Result<(), ()> {
        drop(self.exclusive);
        fs::remove_file(self.root.join(LOCK_FILE)).map_err(|_| ())
    }
}

// SIDs and ACLs require DWORD alignment. Keep our own copy of the user's SID
// rather than retaining a pointer into GetTokenInformation's scratch buffer.
struct User([u32; SID_WORDS]);

impl User {
    fn current() -> Result<Self, ()> {
        const SIZE: usize = size_of::<TOKEN_USER>() + SECURITY_MAX_SID_SIZE as usize;

        let mut token = null_mut();
        let mut bytes_read = 0;
        let mut buffer = [0usize; SIZE.div_ceil(size_of::<usize>())];

        // SAFETY: the aligned buffer holds TOKEN_USER and the largest possible
        // SID. Windows fills it before we dereference it and copy the SID.
        unsafe {
            require_success(OpenProcessToken(
                GetCurrentProcess(),
                TOKEN_QUERY,
                &mut token,
            ))?;
            let read = GetTokenInformation(
                token,
                TokenUser,
                buffer.as_mut_ptr().cast(),
                size_of_val(&buffer) as u32,
                &mut bytes_read,
            );
            CloseHandle(token);
            require_success(read)?;

            let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
            let mut sid = Self([0; SID_WORDS]);
            require_success(CopySid(
                SECURITY_MAX_SID_SIZE,
                sid.0.as_mut_ptr().cast(),
                user.User.Sid,
            ))?;
            Ok(sid)
        }
    }

    fn sid(&self) -> PSID {
        self.0.as_ptr().cast_mut().cast()
    }

    fn create_directory(&self, path: &Path) -> Result<(), ()> {
        let mut name: Vec<_> = path.as_os_str().encode_wide().collect();
        if name.contains(&0) {
            return Err(());
        }
        name.push(0);

        const SIZE: usize =
            size_of::<ACL>() + size_of::<ACCESS_ALLOWED_ACE>() + SECURITY_MAX_SID_SIZE as usize;
        let mut buffer = [0u32; SIZE.div_ceil(size_of::<u32>())];
        let acl = buffer.as_mut_ptr().cast::<ACL>();
        // SAFETY: the descriptor refers only to the SID and single-ACE ACL
        // owned by this scope. CreateDirectoryW consumes them synchronously.
        unsafe {
            require_success(InitializeAcl(
                acl,
                size_of_val(&buffer) as u32,
                ACL_REVISION,
            ))?;
            require_success(AddAccessAllowedAceEx(
                acl,
                ACL_REVISION,
                INHERIT,
                FILE_ALL_ACCESS,
                self.sid(),
            ))?;

            let mut descriptor = SECURITY_DESCRIPTOR::default();
            let sd = (&raw mut descriptor).cast();
            require_success(InitializeSecurityDescriptor(
                sd,
                SECURITY_DESCRIPTOR_REVISION,
            ))?;
            require_success(SetSecurityDescriptorOwner(sd, self.sid(), 0))?;
            require_success(SetSecurityDescriptorDacl(sd, 1, acl, 0))?;
            require_success(SetSecurityDescriptorControl(
                sd,
                SE_DACL_PROTECTED,
                SE_DACL_PROTECTED,
            ))?;

            let attributes = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: sd,
                bInheritHandle: 0,
            };
            let created = CreateDirectoryW(name.as_ptr(), &attributes);
            if created == 0 && GetLastError() != ERROR_ALREADY_EXISTS {
                return Err(());
            }
        }
        Ok(())
    }

    fn check(&self, file: &File, kind: Kind) -> Result<(), ()> {
        let handle = file.as_raw_handle();
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: the borrowed handle remains open throughout validation.
        require_success(unsafe { GetFileInformationByHandle(handle, &mut info) })?;

        let directory = info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0;
        let reparse = info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0;
        if directory != (kind == Kind::Directory) || reparse {
            return Err(());
        }
        if kind == Kind::File && info.nNumberOfLinks != 1 {
            return Err(());
        }

        let mut owner = null_mut();
        let mut acl = null_mut();
        let mut sd = null_mut();
        // SAFETY: the descriptor owns both returned pointers. Validate the
        // descriptor before releasing it, including on an invalid ACL.
        unsafe {
            let error = GetSecurityInfo(
                handle,
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | OWNER_SECURITY_INFORMATION,
                &mut owner,
                null_mut(),
                &mut acl,
                null_mut(),
                &mut sd,
            );
            if error != 0 {
                return Err(());
            }

            let result = self.check_acl(kind, sd, owner, acl);
            LocalFree(sd);
            result
        }
    }

    unsafe fn check_acl(
        &self,
        kind: Kind,
        sd: PSECURITY_DESCRIPTOR,
        owner: PSID,
        acl: *mut ACL,
    ) -> Result<(), ()> {
        // SAFETY: pointers come from a live GetSecurityInfo result. Inspect
        // the common header before interpreting an allow ACE and its SID.
        unsafe {
            if owner.is_null() || acl.is_null() || (*acl).AceCount != 1 {
                return Err(());
            }

            if kind == Kind::Directory {
                let mut control = 0;
                let mut revision = 0;
                require_success(GetSecurityDescriptorControl(
                    sd,
                    &mut control,
                    &mut revision,
                ))?;
                if control & SE_DACL_PROTECTED == 0 || EqualSid(self.sid(), owner) == 0 {
                    return Err(());
                }
            }

            let mut raw = null_mut();
            require_success(GetAce(acl, 0, &mut raw))?;
            let ace = raw.cast::<ACCESS_ALLOWED_ACE>();
            if u32::from((*ace).Header.AceType) != ACCESS_ALLOWED_ACE_TYPE
                || usize::from((*ace).Header.AceSize) < size_of::<ACCESS_ALLOWED_ACE>()
            {
                return Err(());
            }

            let flags = u32::from((*ace).Header.AceFlags);
            if flags & INHERIT_ONLY_ACE != 0 || (*ace).Mask != FILE_ALL_ACCESS {
                return Err(());
            }
            if kind == Kind::Directory && flags & INHERIT != INHERIT {
                return Err(());
            }

            let sid = (&raw mut (*ace).SidStart).cast();
            require_success(EqualSid(self.sid(), sid))
        }
    }
}
