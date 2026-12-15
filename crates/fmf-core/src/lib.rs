//! FindMyFile engine.
//!
//! Every decision about user files lives in this crate, independent of the
//! desktop shell, so it can be tested with synthetic temporary folders.

pub mod cache;
pub mod explore;
pub mod fsops;
pub mod history;
pub mod organize;
pub mod plan;
pub mod scan;
pub mod similar;
pub mod summary;

use serde::{Deserialize, Serialize};
use std::path::Path;

/// Opaque index of a file inside a [`scan::ScanReport`].
pub type FileId = usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Image,
    Video,
    Audio,
    Document,
    Spreadsheet,
    Presentation,
    Archive,
    Installer,
    Code,
    Other,
}

impl Category {
    /// Classifies a file by its extension (case-insensitive).
    pub fn of(path: &Path) -> Category {
        use Category::*;
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        match ext.as_str() {
            "jpg" | "jpeg" | "png" | "gif" | "webp" | "heic" | "heif" | "bmp" | "tif" | "tiff"
            | "svg" | "raw" | "cr2" | "nef" | "dng" => Image,
            "mp4" | "mov" | "mkv" | "avi" | "wmv" | "webm" | "m4v" | "mpg" | "mpeg" | "3gp" => {
                Video
            }
            "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "wma" | "opus" => Audio,
            "pdf" | "doc" | "docx" | "odt" | "rtf" | "txt" | "md" | "pages" | "epub" => Document,
            "xls" | "xlsx" | "ods" | "csv" | "numbers" => Spreadsheet,
            "ppt" | "pptx" | "odp" | "key" => Presentation,
            "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" => Archive,
            "exe" | "msi" | "msix" | "dmg" | "pkg" | "deb" | "rpm" | "appimage" | "apk" => {
                Installer
            }
            "rs" | "js" | "ts" | "tsx" | "jsx" | "py" | "java" | "c" | "h" | "cpp" | "hpp"
            | "cs" | "go" | "rb" | "php" | "html" | "css" | "json" | "yaml" | "yml" | "toml"
            | "sh" | "ps1" | "sql" | "kt" | "swift" => Code,
            _ => Other,
        }
    }

    pub fn label(self) -> &'static str {
        use Category::*;
        match self {
            Image => "Imágenes",
            Video => "Vídeos",
            Audio => "Audio",
            Document => "Documentos",
            Spreadsheet => "Hojas de cálculo",
            Presentation => "Presentaciones",
            Archive => "Comprimidos",
            Installer => "Instaladores",
            Code => "Código",
            Other => "Otros",
        }
    }
}

/// Component-wise "is `path` inside `base`" test. Case-insensitive on Windows,
/// where the filesystem is, so a folder picked as `c:\\users` still matches.
pub fn is_within(path: &Path, base: &Path) -> bool {
    if cfg!(windows) {
        let p = path.to_string_lossy().to_lowercase();
        let b = base.to_string_lossy().to_lowercase();
        Path::new(&p).starts_with(Path::new(&b))
    } else {
        path.starts_with(base)
    }
}
