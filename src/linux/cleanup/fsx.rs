//! Files reached through an open folder. A path below it never follows a link
//! and never leaves the drive, also when something is swapped meanwhile.
use std::{
    ffi::{CStr, CString, OsStr, OsString},
    fs::{self, File},
    io,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
        unix::{ffi::OsStrExt, fs::OpenOptionsExt},
    },
    path::Path,
};

/// `RESOLVE_NO_XDEV`, `NO_MAGICLINKS`, `NO_SYMLINKS` and `BENEATH`.
const RESOLVE: u64 = 0x01 | 0x02 | 0x04 | 0x08;

#[repr(C)]
struct How {
    flags: u64,
    mode: u64,
    resolve: u64,
}

/// What a name stands for. A link counts as itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stat {
    pub dev: u64,
    pub ino: u64,
    pub size: u64,
    /// Seconds and nanoseconds of the last change of the contents.
    pub changed: (i64, i64),
    pub mode: u32,
    pub links: u64,
    pub owner: u32,
}

impl Stat {
    pub fn is_folder(&self) -> bool {
        self.mode & libc::S_IFMT == libc::S_IFDIR
    }

    pub fn is_file(&self) -> bool {
        self.mode & libc::S_IFMT == libc::S_IFREG
    }

    pub fn mine(&self) -> bool {
        // SAFETY: cannot fail and touches nothing.
        self.owner == unsafe { libc::getuid() }
    }

    /// A file with one name that belongs to the person.
    pub fn is_own_file(&self) -> bool {
        self.is_file() && self.links == 1 && self.mine()
    }
}

fn text(name: &OsStr) -> io::Result<CString> {
    CString::new(name.as_bytes()).map_err(io::Error::other)
}

fn done(result: libc::c_int) -> io::Result<()> {
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// One name inside a folder, never a path.
fn single(name: &OsStr) -> io::Result<CString> {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes == b"." || bytes == b".." || bytes.contains(&b'/') {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    text(name)
}

pub struct Folder(OwnedFd);

impl Folder {
    /// The only path that is followed as it is: the folder of the person.
    pub fn root(path: &Path) -> io::Result<Self> {
        let file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(path)?;
        Ok(Self(file.into()))
    }

    fn resolve(&self, path: &CStr, flags: libc::c_int) -> io::Result<OwnedFd> {
        let how = How {
            flags: (flags | libc::O_CLOEXEC) as u64,
            mode: 0,
            resolve: RESOLVE,
        };
        // SAFETY: the path and the record live through the call.
        let fd = unsafe {
            libc::syscall(
                libc::SYS_openat2,
                self.0.as_raw_fd(),
                path.as_ptr(),
                &how as *const How,
                size_of::<How>(),
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a fresh descriptor that nothing else owns.
        Ok(unsafe { OwnedFd::from_raw_fd(fd as RawFd) })
    }

    /// A folder below this one. An empty path is this one again.
    pub fn open(&self, path: &Path) -> io::Result<Self> {
        let path = if path.as_os_str().is_empty() {
            c".".to_owned()
        } else {
            text(path.as_os_str())?
        };
        self.resolve(&path, libc::O_RDONLY | libc::O_DIRECTORY)
            .map(Self)
    }

    /// The same, and makes what is missing on the way.
    pub fn make(&self, path: &Path) -> io::Result<Self> {
        let mut folder = self.open(Path::new(""))?;
        for part in path.components() {
            let name = part.as_os_str();
            match folder.mkdir(name) {
                Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
                _ => folder = folder.open(Path::new(name))?,
            }
        }
        Ok(folder)
    }

    pub fn mkdir(&self, name: &OsStr) -> io::Result<()> {
        let name = single(name)?;
        // SAFETY: the name lives through the call.
        done(unsafe { libc::mkdirat(self.0.as_raw_fd(), name.as_ptr(), 0o700) })
    }

    pub fn names(&self) -> io::Result<Vec<OsString>> {
        // The entry in /proc leads to the open folder, whatever its path is now.
        fs::read_dir(format!("/proc/self/fd/{}", self.0.as_raw_fd()))?
            .map(|entry| Ok(entry?.file_name()))
            .collect()
    }

    pub fn stat(&self, name: &OsStr) -> io::Result<Stat> {
        let name = single(name)?;
        // SAFETY: an all zero record is valid, and both pointers live through the call.
        let mut raw: libc::stat = unsafe { std::mem::zeroed() };
        done(unsafe {
            libc::fstatat(
                self.0.as_raw_fd(),
                name.as_ptr(),
                &mut raw,
                libc::AT_SYMLINK_NOFOLLOW,
            )
        })?;
        #[allow(clippy::unnecessary_cast)]
        Ok(Stat {
            dev: raw.st_dev as u64,
            ino: raw.st_ino as u64,
            size: raw.st_size as u64,
            changed: (raw.st_mtime as i64, raw.st_mtime_nsec as i64),
            mode: raw.st_mode as u32,
            links: raw.st_nlink as u64,
            owner: raw.st_uid,
        })
    }

    /// Moves a name to another folder of the same drive without copying, and
    /// never in place of something that is there.
    pub fn rename(&self, name: &OsStr, to: &Folder, new: &OsStr) -> io::Result<()> {
        let (name, new) = (single(name)?, single(new)?);
        // SAFETY: both names live through the call.
        done(unsafe {
            libc::renameat2(
                self.0.as_raw_fd(),
                name.as_ptr(),
                to.0.as_raw_fd(),
                new.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        })
    }

    fn unlink_as(&self, name: &OsStr, flags: libc::c_int) -> io::Result<()> {
        let name = single(name)?;
        // SAFETY: the name lives through the call.
        done(unsafe { libc::unlinkat(self.0.as_raw_fd(), name.as_ptr(), flags) })
    }

    pub fn unlink(&self, name: &OsStr) -> io::Result<()> {
        self.unlink_as(name, 0)
    }

    pub fn rmdir(&self, name: &OsStr) -> io::Result<()> {
        self.unlink_as(name, libc::AT_REMOVEDIR)
    }

    fn file(&self, name: &OsStr, flags: libc::c_int) -> io::Result<File> {
        let name = single(name)?;
        let flags = flags | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK;
        // SAFETY: the name lives through the call.
        let fd = unsafe { libc::openat(self.0.as_raw_fd(), name.as_ptr(), flags, 0o600) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a fresh descriptor that nothing else owns.
        Ok(unsafe { File::from_raw_fd(fd) })
    }

    pub fn read(&self, name: &OsStr) -> io::Result<Vec<u8>> {
        use io::Read;
        let file = self.file(name, libc::O_RDONLY)?;
        if !file.metadata()?.is_file() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut bytes = Vec::new();
        file.take(256 << 20).read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    /// The file is there with all of its contents, or not at all.
    pub fn write(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        use io::Write;
        let part = format!("{name}.tmp");
        let flags = libc::O_WRONLY | libc::O_CREAT | libc::O_TRUNC;
        let mut file = self.file(part.as_ref(), flags)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        let (old, new) = (single(part.as_ref())?, single(name.as_ref())?);
        let fd = self.0.as_raw_fd();
        // SAFETY: both names live through the call.
        done(unsafe { libc::renameat(fd, old.as_ptr(), fd, new.as_ptr()) })?;
        self.sync()
    }

    pub fn sync(&self) -> io::Result<()> {
        // SAFETY: the descriptor is open.
        done(unsafe { libc::fsync(self.0.as_raw_fd()) })
    }

    /// Lets the person change a folder that was made read only.
    pub fn open_up(&self, mode: u32) {
        if mode & 0o700 != 0o700 {
            // SAFETY: the descriptor is open.
            unsafe { libc::fchmod(self.0.as_raw_fd(), (mode & 0o7777) | 0o700) };
        }
    }

    /// Held until the answer is dropped. Only one clean-up changes things at a time.
    pub fn lock(&self) -> io::Result<File> {
        let file = self.file(".lock".as_ref(), libc::O_RDWR | libc::O_CREAT)?;
        // SAFETY: the descriptor is open.
        done(unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) })?;
        Ok(file)
    }
}
