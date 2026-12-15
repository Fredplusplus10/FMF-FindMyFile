//! Low-level file primitives: physical identity, hashing, comparison and the
//! only two writes the engine performs (no-overwrite move, same-volume rename).

use std::fs::{self, File, Metadata};
use std::io::{self, Read};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::UNIX_EPOCH;

const BLOCK: usize = 256 * 1024;

/// Physical identity of a file: two paths with the same identity are the same data on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Identity {
    pub volume: u64,
    pub index: u64,
    pub links: u64,
}

#[cfg(windows)]
pub fn identity_of(file: &File) -> io::Result<Identity> {
    let info = winapi_util::file::information(file)?;
    Ok(Identity {
        volume: info.volume_serial_number(),
        index: info.file_index(),
        links: info.number_of_links(),
    })
}

#[cfg(unix)]
pub fn identity_of(file: &File) -> io::Result<Identity> {
    use std::os::unix::fs::MetadataExt;
    let md = file.metadata()?;
    Ok(Identity {
        volume: md.dev(),
        index: md.ino(),
        links: md.nlink(),
    })
}

fn cancelled() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "cancelled")
}

/// Opens `path` read-only, returns its identity and the BLAKE3 hash of the first
/// `limit` bytes (or the whole file). Checks `cancel` between blocks.
pub fn hash_file(
    path: &Path,
    limit: Option<u64>,
    cancel: &AtomicBool,
) -> io::Result<(blake3::Hash, Identity)> {
    let file = File::open(path)?;
    let id = identity_of(&file)?;
    let mut reader = file.take(limit.unwrap_or(u64::MAX));
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; BLOCK];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(cancelled());
        }
        let n = reader.read(&mut buf)?;
        if n == 0 {
            return Ok((hasher.finalize(), id));
        }
        hasher.update(&buf[..n]);
    }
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

/// Byte-by-byte comparison of two files.
pub fn same_content(a: &Path, b: &Path, cancel: &AtomicBool) -> io::Result<bool> {
    let (mut fa, mut fb) = (File::open(a)?, File::open(b)?);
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
            return Ok(true);
        }
    }
}

/// Modification time as Unix seconds (0 when unavailable).
pub fn mtime(md: &Metadata) -> i64 {
    md.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64)
}

/// True if `path` is still a regular file (not a link) with the recorded size and mtime.
pub fn unchanged(path: &Path, size: u64, modified: i64) -> bool {
    fs::symlink_metadata(path)
        .is_ok_and(|md| md.is_file() && md.len() == size && mtime(&md) == modified)
}

/// Moves a file without ever replacing an existing destination and without
/// copying across volumes (fails instead). `std::fs::rename` cannot be used:
/// it silently replaces the destination on every platform.
#[cfg(windows)]
pub fn move_no_replace(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    let wide = |p: &Path| {
        p.as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<u16>>()
    };
    let (src, dst) = (wide(from), wide(to));
    // SAFETY: both buffers are NUL-terminated UTF-16 strings that outlive the call.
    // Flags 0: no MOVEFILE_REPLACE_EXISTING (fail if `to` exists) and no
    // MOVEFILE_COPY_ALLOWED (fail across volumes instead of copy + delete).
    let ok = unsafe { MoveFileExW(src.as_ptr(), dst.as_ptr(), 0) };
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// Unix: `link` fails if the destination exists (and across devices), so
/// link + unlink is an atomic "no replace" move; the data is never copied.
#[cfg(unix)]
pub fn move_no_replace(from: &Path, to: &Path) -> io::Result<()> {
    fs::hard_link(from, to)?;
    if let Err(e) = fs::remove_file(from) {
        // Roll back to the original single name; both names point to the same data.
        let _ = fs::remove_file(to);
        return Err(e);
    }
    Ok(())
}

/// True when an error means "source and destination are on different volumes".
pub fn is_cross_device(e: &io::Error) -> bool {
    // ERROR_NOT_SAME_DEVICE (17) on Windows, EXDEV (18) on Unix.
    let raw = if cfg!(windows) { 17 } else { 18 };
    e.kind() == io::ErrorKind::CrossesDevices || e.raw_os_error() == Some(raw)
}

/// Whether the Windows Recycle Bin will keep `size` bytes from `path`.
///
/// The shell deletes permanently (without asking, under the flags the trash
/// crate uses) when the volume has no Recycle Bin (removable or network
/// drives), when it is set to "delete immediately", or when the file is larger
/// than the bin's maximum size. Those cases are refused here so the file stays.
#[cfg(windows)]
pub fn recycle_bin_accepts(path: &Path, size: u64) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetVolumeNameForVolumeMountPointW, GetVolumePathNameW,
    };
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    const DRIVE_FIXED: u32 = 3;
    let refuse =
        || Err("La papelera de esta unidad no puede guardarlo: no se toca el archivo.".into());
    let wide = |s: &std::ffi::OsStr| s.encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let text = |b: &[u16]| {
        String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())])
    };

    let mut root = [0u16; 512];
    let mut volume = [0u16; 64];
    let mut total = 0u64;
    // SAFETY: every input is NUL-terminated and every output buffer length is passed.
    let ok = unsafe {
        GetVolumePathNameW(
            wide(path.as_os_str()).as_ptr(),
            root.as_mut_ptr(),
            root.len() as u32,
        ) != 0
            && GetDriveTypeW(root.as_ptr()) == DRIVE_FIXED
            && GetVolumeNameForVolumeMountPointW(
                root.as_ptr(),
                volume.as_mut_ptr(),
                volume.len() as u32,
            ) != 0
            && GetDiskFreeSpaceExW(
                root.as_ptr(),
                std::ptr::null_mut(),
                &mut total,
                std::ptr::null_mut(),
            ) != 0
    };
    if !ok {
        return refuse();
    }
    // "\\?\Volume{GUID}\" -> per-volume settings under Explorer\BitBucket\Volume\{GUID}.
    let volume = text(&volume);
    let guid = volume
        .find('{')
        .map_or("", |i| volume[i..].trim_end_matches('\\'));
    let key = wide(
        format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{guid}")
            .as_ref(),
    );
    let dword = |name: &str| {
        let (mut v, mut n) = (0u32, 4u32);
        // SAFETY: NUL-terminated key/value names; `v` is a 4-byte buffer of length `n`.
        let rc = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                wide(name.as_ref()).as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                (&mut v as *mut u32).cast(),
                &mut n,
            )
        };
        (rc == 0).then_some(v)
    };
    if dword("NukeOnDelete") == Some(1) {
        return refuse();
    }
    // MaxCapacity is in MiB. Without it, assume 5 % of the volume (conservative:
    // Windows' default is at least that).
    let cap = dword("MaxCapacity").map_or(total / 20, |mib| u64::from(mib) * 1024 * 1024);
    if size > cap { refuse() } else { Ok(()) }
}

/// macOS and Linux trash implementations fail instead of deleting, so no check is needed.
#[cfg(not(windows))]
pub fn recycle_bin_accepts(_path: &Path, _size: u64) -> Result<(), String> {
    Ok(())
}
