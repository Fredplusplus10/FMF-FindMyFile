//! Organization recommendations and context-based destinations.
//!
//! Only loose files directly inside Downloads or Desktop get a destination: files
//! in subfolders usually belong to a project and moving them one by one breaks it.

use crate::scan::{FileEntry, ScanReport};
use crate::summary::Summary;
use crate::{Category, FileId, fsops, is_within};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const DAY: i64 = 86_400;

/// OS known folders. Resolved through the platform API, never guessed by name.
#[derive(Debug, Clone, Default)]
pub struct KnownDirs {
    pub downloads: Option<PathBuf>,
    pub desktop: Option<PathBuf>,
    pub documents: Option<PathBuf>,
    pub pictures: Option<PathBuf>,
    pub videos: Option<PathBuf>,
    pub music: Option<PathBuf>,
}

impl KnownDirs {
    pub fn from_os() -> Self {
        KnownDirs {
            downloads: dirs::download_dir(),
            desktop: dirs::desktop_dir(),
            documents: dirs::document_dir(),
            pictures: dirs::picture_dir(),
            videos: dirs::video_dir(),
            music: dirs::audio_dir(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct MovePreview {
    pub file: FileId,
    pub category: Category,
    pub from: String,
    #[serde(skip)]
    pub to: PathBuf,
    pub to_display: String,
    pub reason: String,
    pub conflict: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Recommendation {
    pub title: String,
    pub detail: String,
}

/// Calendar year (UTC) of a Unix timestamp (civil-from-days, H. Hinnant).
pub fn year_of(secs: i64) -> i32 {
    let z = secs.div_euclid(DAY) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let month = (5 * doy + 2) / 153;
    (yoe + era * 400 + i64::from(month >= 10)) as i32
}

fn same_dir(a: &Path, b: &Path) -> bool {
    is_within(a, b) && is_within(b, a)
}

/// Name context: (whole-word keywords, subfolder, reason).
const CONTEXTS: &[(&[&str], &str, &str)] = &[
    (
        &[
            "factura", "facturas", "invoice", "recibo", "receipt", "ticket",
        ],
        "Facturas",
        "Factura o recibo",
    ),
    (&["contrato", "contract"], "Contratos", "Contrato"),
    (&["cv", "curriculum", "resume"], "Personal", "Currículum"),
    (
        &["nomina", "nómina", "payslip", "banco", "bank", "extracto"],
        "Finanzas",
        "Documento financiero",
    ),
];

/// Destination folder and reason for a loose file in Downloads or Desktop.
pub fn suggest(f: &FileEntry, dirs: &KnownDirs) -> Option<(PathBuf, &'static str)> {
    let parent = f.path.parent()?;
    let loose = [&dirs.downloads, &dirs.desktop]
        .iter()
        .any(|d| d.as_deref().is_some_and(|d| same_dir(parent, d)));
    if !loose || f.removed {
        return None;
    }
    let name = f.name.to_lowercase();
    let words: Vec<&str> = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let year = year_of(f.modified).to_string();
    let docs = dirs.documents.as_deref();
    let under = |base: Option<&Path>, sub: &str| base.map(|b| b.join(sub));
    let (dest, reason) = match f.category {
        Category::Image
            if ["screenshot", "captura", "pantallazo", "screen shot"]
                .iter()
                .any(|k| name.contains(k)) =>
        {
            (
                under(dirs.pictures.as_deref(), "Capturas"),
                "Captura de pantalla",
            )
        }
        Category::Image => (
            under(dirs.pictures.as_deref(), &year),
            "Imagen: agrupada por año",
        ),
        Category::Video => (
            under(dirs.videos.as_deref(), &year),
            "Vídeo: agrupado por año",
        ),
        Category::Audio => (dirs.music.clone(), "Audio"),
        Category::Document | Category::Spreadsheet | Category::Presentation => {
            match CONTEXTS
                .iter()
                .find(|(keys, _, _)| words.iter().any(|w| keys.contains(w)))
            {
                Some((_, sub, reason)) => (under(docs, sub), *reason),
                None => match f.category {
                    Category::Spreadsheet => (under(docs, "Hojas de cálculo"), "Hoja de cálculo"),
                    Category::Presentation => (under(docs, "Presentaciones"), "Presentación"),
                    _ if name.ends_with(".pdf") => (under(docs, "PDF"), "Documento PDF"),
                    _ => (under(docs, "Textos"), "Documento de texto"),
                },
            }
        }
        Category::Archive => (under(docs, "Archivos comprimidos"), "Archivo comprimido"),
        Category::Installer => (
            under(dirs.downloads.as_deref(), "Instaladores"),
            "Instalador",
        ),
        Category::Code => (under(docs, "Código"), "Código fuente"),
        Category::Other => (None, ""),
    };
    dest.filter(|d| !same_dir(d, parent)).map(|d| (d, reason))
}

/// Proposed moves with conflicts flagged (existing destination or duplicate target).
/// Targets are compared case-insensitively: safe on every filesystem.
pub fn preview_moves(files: &[FileEntry], dirs: &KnownDirs) -> Vec<MovePreview> {
    let mut targets: HashMap<String, FileId> = HashMap::new();
    let mut volumes: HashMap<PathBuf, Option<u64>> = HashMap::new();
    let mut volume = |dir: &Path| -> Option<u64> {
        *volumes
            .entry(dir.to_path_buf())
            .or_insert_with(|| fsops::real_dir(dir).ok().map(|(_, v)| v))
    };
    let mut out = Vec::new();
    for f in files {
        let Some((dir, reason)) = suggest(f, dirs) else {
            continue;
        };
        let Some(file_name) = f.path.file_name() else {
            continue;
        };
        let to = dir.join(file_name);
        let key = to.to_string_lossy().to_lowercase();
        let conflict = if to.symlink_metadata().is_ok() {
            Some("Ya existe un archivo con ese nombre en el destino".to_string())
        } else if targets.insert(key, f.id).is_some() {
            Some("Otro archivo del plan tiene el mismo destino".to_string())
        } else if f.path.parent().and_then(&mut volume) != volume(&dir) {
            Some("El destino está en otra unidad".to_string())
        } else {
            None
        };
        out.push(MovePreview {
            file: f.id,
            category: f.category,
            from: f.display.clone(),
            to_display: to.display().to_string(),
            to,
            reason: reason.to_string(),
            conflict,
        });
    }
    out
}

/// Human-readable size for recommendation texts.
pub fn human(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", UNITS[i]).replace('.', ",")
    }
}

pub fn recommendations(
    r: &ScanReport,
    s: &Summary,
    previews: &[MovePreview],
    similar: usize,
    now: i64,
) -> Vec<Recommendation> {
    let mut out = Vec::new();
    let mut push = |title: String, detail: &str| {
        out.push(Recommendation {
            title,
            detail: detail.to_string(),
        })
    };
    let in_dl: u64 = r
        .groups
        .iter()
        .flat_map(|g| {
            let (keep, _) = r.keeper(g);
            g.members.iter().filter(move |&&m| m != keep).copied()
        })
        .filter(|&m| r.files[m].in_downloads)
        .map(|m| r.files[m].size)
        .sum();
    if s.recoverable_bytes > 0 {
        push(
            format!(
                "{} recuperables en {} copias verificadas",
                human(s.recoverable_bytes),
                s.redundant_copies
            ),
            "Revisa Duplicados: cada grupo indica qué copia conviene conservar y por qué.",
        );
    }
    if in_dl > 0 {
        let pct = in_dl as f64 * 100.0 / s.recoverable_bytes.max(1) as f64;
        push(
            format!(
                "Descargas concentra {} ({pct:.0} %) del espacio redundante",
                human(in_dl)
            ),
            "Empieza por ahí: las copias de Descargas suelen ser temporales y existe otra copia organizada.",
        );
    }
    let movable = previews.iter().filter(|p| p.conflict.is_none()).count();
    if movable > 0 {
        push(
            format!("{movable} archivos sueltos tienen un destino sugerido"),
            "Usa Autoorganizar: agrupa por tipo y contexto (facturas, capturas, instaladores…) y te muestra el plan antes de mover nada.",
        );
    }
    let old_installers: Vec<_> = r
        .files
        .iter()
        .filter(|f| {
            !f.removed
                && f.in_downloads
                && f.category == Category::Installer
                && now - f.modified > 90 * DAY
        })
        .collect();
    if !old_installers.is_empty() {
        let bytes: u64 = old_installers.iter().map(|f| f.size).sum();
        push(
            format!(
                "{} instaladores con más de 90 días en Descargas ({})",
                old_installers.len(),
                human(bytes)
            ),
            "Si ya los instalaste, revísalos: normalmente se pueden volver a descargar.",
        );
    }
    if similar > 0 {
        push(
            format!("{similar} grupos de nombres parecidos necesitan tu contexto"),
            "No son duplicados exactos: indica si son versiones del mismo archivo o archivos independientes.",
        );
    }
    if s.skipped > 0 {
        push(
            format!("{} elementos omitidos", s.skipped),
            "Enlaces, archivos solo en la nube, del sistema, de herramientas, de otra unidad o sin permiso de lectura: no se analizan por seguridad.",
        );
    }
    out
}
