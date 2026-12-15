//! Low-level file primitives: physical identity, hashing, comparison and the only
//! write the engine performs, a no-overwrite move of an object held open.
//!
//! Changes never trust a path twice. [`Locked`] opens a file so that nobody else can
//! write, rename, replace or delete it, every check runs on that handle and the move is
//! made through it, so the object moved is the object verified. Where the platform or
//! the volume cannot give that guarantee the operation is refused, never approximated.

use std::ffi::OsStr;
use std::fs::{File, Metadata};
use std::io::{self, Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::UNIX_EPOCH;

const BLOCK: usize = 256 * 1024;

/// What a path pointed to when it was read. Equal stamps mean the same, unmodified object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Stamp {
    pub volume: u64,
    pub index: u128,
    pub links: u64,
    pub size: u64,
    /// Native precision (100 ns on Windows, ns on Unix), not the seconds shown to the user.
    pub modified: i128,
    /// Metadata change time: moves even when a program restores the modification time.
    pub changed: i128,
}

impl Stamp {
    /// Same data on disk: two paths with the same object are one physical file.
    pub fn same_object(&self, o: &Stamp) -> bool {
        self.volume == o.volume && self.index == o.index
    }

    /// `modified` in the Unix seconds used by [`mtime`].
    pub fn modified_secs(&self) -> i64 {
        // Windows counts 100 ns intervals since 1601.
        let secs = if cfg!(windows) {
            self.modified.div_euclid(10_000_000) - 11_644_473_600
        } else {
            self.modified.div_euclid(1_000_000_000)
        };
        secs.max(0) as i64
    }

    /// Same object with the same size, links and write time. Ignores `changed`, which
    /// backup tools and indexers touch; use it where the content is hashed again.
    pub fn same_file(&self, o: &Stamp) -> bool {
        Stamp {
            changed: o.changed,
            ..*self
        } == *o
    }
}

fn cancelled() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "cancelled")
}

fn changed() -> io::Error {
    io::Error::other("el archivo cambió durante la lectura")
}

fn hash_reader(mut r: impl Read, cancel: &AtomicBool) -> io::Result<blake3::Hash> {
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; BLOCK];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(cancelled());
        }
        match r.read(&mut buf)? {
            0 => return Ok(hasher.finalize()),
            n => hasher.update(&buf[..n]),
        };
    }
}

/// BLAKE3 of the first `limit` bytes (or the whole file) and the stamp of the object that
/// was read. Fails if the object changes while it is being read.
pub fn hash_file(
    path: &Path,
    limit: Option<u64>,
    cancel: &AtomicBool,
) -> io::Result<(blake3::Hash, Stamp)> {
    let file = File::open(path)?;
    let before = stamp_of(&file)?;
    let hash = hash_reader((&file).take(limit.unwrap_or(u64::MAX)), cancel)?;
    if !stamp_of(&file)?.same_file(&before) {
        return Err(changed());
    }
    Ok((hash, before))
}

/// Fills `buf` as far as possible; returns the number of bytes read (short only at EOF).
fn read_full(r: &mut File, buf: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match r.read(&mut buf[filled..])? {
            0 => break,
            n => filled += n,
        }
    }
    Ok(filled)
}

/// Byte-by-byte comparison of the two objects that were hashed. Fails if either path now
/// leads to another object or the content changes during the comparison.
pub fn same_content(
    a: (&Path, &Stamp),
    b: (&Path, &Stamp),
    cancel: &AtomicBool,
) -> io::Result<bool> {
    let (mut fa, mut fb) = (File::open(a.0)?, File::open(b.0)?);
    let stable = |fa: &File, fb: &File| -> io::Result<()> {
        if stamp_of(fa)?.same_file(a.1) && stamp_of(fb)?.same_file(b.1) {
            Ok(())
        } else {
            Err(changed())
        }
    };
    stable(&fa, &fb)?;
    let (mut ba, mut bb) = (vec![0u8; BLOCK], vec![0u8; BLOCK]);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(cancelled());
        }
        let (na, nb) = (read_full(&mut fa, &mut ba)?, read_full(&mut fb, &mut bb)?);
        if na != nb || ba[..na] != bb[..nb] {
            return Ok(false);
        }
        if na == 0 {
            stable(&fa, &fb)?;
            return Ok(true);
        }
    }
}

/// Modification time as Unix seconds (0 when unavailable), for display and sorting.
pub fn mtime(md: &Metadata) -> i64 {
    md.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64)
}

/// True when an error means "source and destination are on different volumes".
pub fn is_cross_device(e: &io::Error) -> bool {
    // ERROR_NOT_SAME_DEVICE (17) on Windows, EXDEV (18) on Unix.
    let raw = if cfg!(windows) { 17 } else { 18 };
    e.kind() == io::ErrorKind::CrossesDevices || e.raw_os_error() == Some(raw)
}

/// The exact object behind a path at one moment: where it really is and what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub path: PathBuf,
    /// Path with every link in its ancestors resolved.
    pub real: PathBuf,
    pub stamp: Stamp,
}

/// The operation cannot be guaranteed, so it is not attempted.
fn refuse(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, msg.to_string())
}

pub use os::{DirGuard, Locked, stamp_of, target_of};

/// Whether this platform can hold and move an object without trusting its path again.
pub const CAN_LOCK: bool = cfg!(windows);

/// What a failed operation means for the user; the file was left where it was.
pub fn explain(e: &io::Error) -> String {
    // ERROR_SHARING_VIOLATION (32) and ERROR_LOCK_VIOLATION (33).
    if cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33)) {
        "otro programa tiene abierto el archivo".into()
    } else if is_cross_device(e) {
        "el destino está en otra unidad".into()
    } else if e.kind() == io::ErrorKind::AlreadyExists {
        "ya existe un archivo en el destino y no se sobrescribe".into()
    } else if e.kind() == io::ErrorKind::NotFound {
        "el archivo ya no está en su sitio".into()
    } else {
        e.to_string()
    }
}

/// Opens `dir`, creating its missing folders one by one while the parent is held in
/// place, and requires it to be exactly at `expected` (a [`real_dir`] result).
pub fn ensure_dir(dir: &Path, expected: &Path) -> io::Result<DirGuard> {
    let guard = match DirGuard::open(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let (Some(up), Some(name), Some(real_up)) =
                (dir.parent(), dir.file_name(), expected.parent())
            else {
                return Err(e);
            };
            let held = ensure_dir(up, real_up)?;
            let new = held.real.join(name);
            match std::fs::create_dir(&new) {
                Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
                _ => DirGuard::open(&new)?,
            }
        }
        other => other?,
    };
    if guard.real != expected {
        return Err(refuse("la carpeta lleva ahora a otra ubicación"));
    }
    Ok(guard)
}

/// Real path and volume of `dir`, even if its last folders do not exist yet.
pub fn real_dir(dir: &Path) -> io::Result<(PathBuf, u64)> {
    let mut base = dir;
    let mut rest = Vec::new();
    loop {
        match DirGuard::open(base) {
            Ok(g) => {
                let real = rest.iter().rev().fold(g.real.clone(), |p, n| p.join(n));
                return Ok((real, g.volume));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let (Some(parent), Some(name)) = (base.parent(), base.file_name()) else {
                    return Err(e);
                };
                rest.push(name.to_os_string());
                base = parent;
            }
            Err(e) => return Err(e),
        }
    }
}

#[cfg(windows)]
mod os {
    use super::*;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, DELETE, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_ATTRIBUTE_TAG_INFO, FILE_BASIC_INFO, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_READ, FILE_ID_INFO, FILE_LIST_DIRECTORY,
        FILE_READ_ATTRIBUTES, FILE_RENAME_INFO, FILE_SHARE_DELETE, FILE_SHARE_READ,
        FILE_SHARE_WRITE, FileAttributeTagInfo, FileBasicInfo, FileIdInfo, FileRenameInfo,
        GetFileInformationByHandle, GetFileInformationByHandleEx, GetFinalPathNameByHandleW,
        GetVolumeInformationByHandleW, SYNCHRONIZE, SetFileInformationByHandle,
    };

    fn ok(rc: i32) -> io::Result<()> {
        if rc == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    fn info(file: &File) -> io::Result<BY_HANDLE_FILE_INFORMATION> {
        // SAFETY: plain C struct for which all-zero is valid; the handle is open.
        let mut i: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        ok(unsafe { GetFileInformationByHandle(file.as_raw_handle().cast(), &mut i) })?;
        Ok(i)
    }

    fn info_ex<T>(file: &File, class: i32) -> io::Result<T> {
        // SAFETY: only used with the plain C structs that match `class`; size is theirs.
        let mut v: T = unsafe { std::mem::zeroed() };
        ok(unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle().cast(),
                class,
                (&mut v as *mut T).cast(),
                size_of::<T>() as u32,
            )
        })?;
        Ok(v)
    }

    pub fn stamp_of(file: &File) -> io::Result<Stamp> {
        let i = info(file)?;
        let basic: FILE_BASIC_INFO = info_ex(file, FileBasicInfo)?;
        // 128-bit identifiers (ReFS needs them); file systems without them use the 64-bit one.
        let (volume, index) = match info_ex::<FILE_ID_INFO>(file, FileIdInfo) {
            Ok(id) => (
                id.VolumeSerialNumber,
                u128::from_le_bytes(id.FileId.Identifier),
            ),
            Err(_) => (
                u64::from(i.dwVolumeSerialNumber),
                u128::from(i.nFileIndexHigh) << 32 | u128::from(i.nFileIndexLow),
            ),
        };
        Ok(Stamp {
            volume,
            index,
            links: u64::from(i.nNumberOfLinks),
            size: u64::from(i.nFileSizeHigh) << 32 | u64::from(i.nFileSizeLow),
            modified: i128::from(basic.LastWriteTime),
            changed: i128::from(basic.ChangeTime),
        })
    }

    fn real_path(file: &File) -> io::Result<PathBuf> {
        let mut buf = vec![0u16; 512];
        loop {
            // SAFETY: open handle; the buffer length is passed. Flags 0: normalized DOS path.
            let n = unsafe {
                GetFinalPathNameByHandleW(
                    file.as_raw_handle().cast(),
                    buf.as_mut_ptr(),
                    buf.len() as u32,
                    0,
                )
            } as usize;
            match n {
                0 => return Err(io::Error::last_os_error()),
                n if n < buf.len() => {
                    return Ok(PathBuf::from(std::ffi::OsString::from_wide(&buf[..n])));
                }
                n => buf.resize(n + 1, 0),
            }
        }
    }

    fn open(path: &Path, access: u32, share: u32) -> io::Result<File> {
        std::fs::OpenOptions::new()
            .access_mode(access)
            .share_mode(share)
            // Open a link itself instead of following it, and allow directories.
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
            .open(path)
    }

    fn require_kind(file: &File, directory: bool) -> io::Result<()> {
        let t: FILE_ATTRIBUTE_TAG_INFO = info_ex(file, FileAttributeTagInfo)?;
        let a = t.FileAttributes;
        // Links carry the "name surrogate" bit. Synced folders are reparse points too, but
        // they are real folders; synced or otherwise special *files* are never acted on.
        const NAME_SURROGATE: u32 = 0x2000_0000;
        let link = !directory || t.ReparseTag & NAME_SURROGATE != 0;
        if a & FILE_ATTRIBUTE_REPARSE_POINT != 0 && link {
            Err(refuse("es un enlace o un punto de unión"))
        } else if (a & FILE_ATTRIBUTE_DIRECTORY != 0) != directory {
            Err(refuse(if directory {
                "no es una carpeta"
            } else {
                "no es un archivo"
            }))
        } else {
            Ok(())
        }
    }

    /// Stable identifiers and enforced sharing are only relied on for local NTFS and ReFS.
    fn require_guaranteed_volume(file: &File, real: &Path) -> io::Result<()> {
        let mut name = [0u16; 32];
        // SAFETY: open handle; the only output buffer is passed with its length.
        ok(unsafe {
            GetVolumeInformationByHandleW(
                file.as_raw_handle().cast(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                name.as_mut_ptr(),
                name.len() as u32,
            )
        })?;
        let name = String::from_utf16_lossy(&name);
        let name = name.trim_end_matches('\0');
        let remote = real.to_string_lossy().starts_with(r"\\?\UNC\");
        if remote || !matches!(name, "NTFS" | "ReFS") {
            return Err(refuse(
                "esta unidad no permite garantizar que el archivo sea el aprobado",
            ));
        }
        Ok(())
    }

    /// Reads what is behind `path` now, without holding it.
    pub fn target_of(path: &Path) -> io::Result<Target> {
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
        let file = open(path, FILE_READ_ATTRIBUTES, share)?;
        require_kind(&file, false)?;
        Ok(Target {
            path: path.to_path_buf(),
            real: real_path(&file)?,
            stamp: stamp_of(&file)?,
        })
    }

    /// A directory held open: until dropped neither it nor its ancestors can be renamed,
    /// deleted or replaced by a link, so paths below it keep their meaning.
    pub struct DirGuard {
        pub real: PathBuf,
        pub volume: u64,
        file: File,
    }

    impl DirGuard {
        pub fn open(path: &Path) -> io::Result<Self> {
            // LIST access (not just attributes) is what makes the system enforce sharing.
            let file = open(
                path,
                FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES | SYNCHRONIZE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
            )?;
            require_kind(&file, true)?;
            Ok(DirGuard {
                real: real_path(&file)?,
                volume: stamp_of(&file)?.volume,
                file,
            })
        }

        /// Always true here: the handle keeps the directory in place.
        pub fn still_there(&self) -> bool {
            let _ = &self.file;
            true
        }
    }

    /// A file held open with no write or delete sharing.
    pub struct Locked {
        pub target: Target,
        file: File,
    }

    impl Locked {
        /// Opens `path` and requires it to be exactly the object in `expected`.
        /// `to_move` also asks for the right to rename it.
        pub fn open(expected: &Target, to_move: bool) -> io::Result<Self> {
            let l = Self::open_any(&expected.path, to_move)?;
            if l.target.real != expected.real {
                return Err(refuse("la ruta lleva ahora a otra ubicación"));
            }
            if !l.target.stamp.same_file(&expected.stamp) {
                return Err(refuse("ya no es el mismo archivo que se aprobó"));
            }
            Ok(l)
        }

        /// Opens whatever regular file is at `path`; callers must verify it themselves.
        pub fn open_any(path: &Path, to_move: bool) -> io::Result<Self> {
            let access = FILE_GENERIC_READ | if to_move { DELETE } else { 0 };
            let file = open(path, access, FILE_SHARE_READ)?;
            require_kind(&file, false)?;
            let target = Target {
                path: path.to_path_buf(),
                real: real_path(&file)?,
                stamp: stamp_of(&file)?,
            };
            require_guaranteed_volume(&file, &target.real)?;
            Ok(Locked { target, file })
        }

        /// Hash of the held object.
        pub fn hash(&self, cancel: &AtomicBool) -> io::Result<blake3::Hash> {
            (&self.file).rewind()?;
            hash_reader(&self.file, cancel)
        }

        /// Moves the held object to `dir`\`name`. Fails if the name exists or the volume
        /// differs; never copies, never replaces.
        pub fn move_into(self, dir: &DirGuard, name: &OsStr) -> io::Result<PathBuf> {
            let to = dir.real.join(name);
            let wide: Vec<u16> = to.as_os_str().encode_wide().collect();
            let bytes = std::mem::offset_of!(FILE_RENAME_INFO, FileName) + (wide.len() + 1) * 2;
            // u64 elements: FILE_RENAME_INFO holds a HANDLE and needs 8-byte alignment.
            let mut buf = vec![0u64; bytes.div_ceil(8)];
            let info = buf.as_mut_ptr().cast::<FILE_RENAME_INFO>();
            // SAFETY: `buf` is zeroed (ReplaceIfExists = FALSE, RootDirectory = NULL, final
            // NUL), aligned, and large enough for the header plus the whole name.
            ok(unsafe {
                (*info).FileNameLength = (wide.len() * 2) as u32;
                std::ptr::copy_nonoverlapping(
                    wide.as_ptr(),
                    std::ptr::addr_of_mut!((*info).FileName).cast(),
                    wide.len(),
                );
                SetFileInformationByHandle(
                    self.file.as_raw_handle().cast(),
                    FileRenameInfo,
                    info.cast(),
                    bytes as u32,
                )
            })?;
            Ok(to)
        }
    }
}

/// Unix has no way to keep other processes from changing a file between the check and
/// `rename`, so objects cannot be locked here and every change is refused.
#[cfg(unix)]
mod os {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    fn stamp(md: &Metadata) -> Stamp {
        Stamp {
            volume: md.dev(),
            index: u128::from(md.ino()),
            links: md.nlink(),
            size: md.len(),
            modified: i128::from(md.mtime()) * 1_000_000_000 + i128::from(md.mtime_nsec()),
            changed: i128::from(md.ctime()) * 1_000_000_000 + i128::from(md.ctime_nsec()),
        }
    }

    pub fn stamp_of(file: &File) -> io::Result<Stamp> {
        Ok(stamp(&file.metadata()?))
    }

    pub fn target_of(path: &Path) -> io::Result<Target> {
        let md = std::fs::symlink_metadata(path)?;
        if !md.is_file() {
            return Err(refuse("no es un archivo"));
        }
        Ok(Target {
            path: path.to_path_buf(),
            real: std::fs::canonicalize(path)?,
            stamp: stamp(&md),
        })
    }

    /// A directory checked before listing it and again afterwards (`still_there`).
    pub struct DirGuard {
        pub real: PathBuf,
        pub volume: u64,
        path: PathBuf,
        index: u64,
    }

    impl DirGuard {
        pub fn open(path: &Path) -> io::Result<Self> {
            let md = std::fs::symlink_metadata(path)?;
            if !md.is_dir() {
                return Err(refuse("es un enlace o no es una carpeta"));
            }
            Ok(DirGuard {
                real: std::fs::canonicalize(path)?,
                volume: md.dev(),
                path: path.to_path_buf(),
                index: md.ino(),
            })
        }

        pub fn still_there(&self) -> bool {
            std::fs::symlink_metadata(&self.path)
                .is_ok_and(|m| m.is_dir() && m.dev() == self.volume && m.ino() == self.index)
        }
    }

    /// Never constructed on this platform.
    pub struct Locked {
        pub target: Target,
        never: std::convert::Infallible,
    }

    impl Locked {
        pub fn open(expected: &Target, to_move: bool) -> io::Result<Self> {
            Self::open_any(&expected.path, to_move)
        }

        pub fn open_any(_path: &Path, _to_move: bool) -> io::Result<Self> {
            Err(refuse(
                "este sistema no permite garantizar que el archivo sea el aprobado",
            ))
        }

        pub fn hash(&self, _cancel: &AtomicBool) -> io::Result<blake3::Hash> {
            match self.never {}
        }

        pub fn move_into(self, _dir: &DirGuard, _name: &OsStr) -> io::Result<PathBuf> {
            match self.never {}
        }
    }
}
