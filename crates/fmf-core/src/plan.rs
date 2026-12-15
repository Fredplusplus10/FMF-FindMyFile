//! Immutable plans: the only way the engine changes user files.
//!
//! A plan lists exact operations, is created from backend data (never from paths
//! sent by the UI), expires, and is consumed by value when executed, so the same
//! plan object cannot run twice. Every operation is revalidated right before acting.

use crate::cache::{DeletionCache, TrashFn};
use crate::organize::MovePreview;
use crate::scan::{ScanReport, suggest_keeper};
use crate::{FileId, fsops, is_within};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

pub const PLAN_TTL_SECS: i64 = 15 * 60;

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    /// Move a verified redundant copy to the deletion cache, keeping `keep`.
    Cache {
        keep: FileId,
        keep_display: String,
        hash: String,
    },
    /// Move a file to a new folder without overwriting.
    Move {
        #[serde(skip)]
        to: PathBuf,
        to_display: String,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct PlanOp {
    pub file: FileId,
    pub display: String,
    pub size: u64,
    pub action: Action,
}

#[derive(Debug, Clone, Serialize)]
pub struct Plan {
    pub id: String,
    pub created_at: i64,
    pub ops: Vec<PlanOp>,
    pub total_bytes: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PlanError {
    Empty,
    Unknown(FileId),
    NotDuplicate(FileId),
    HardLinked(FileId),
    WouldRemoveAll(usize),
    Conflict(FileId),
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PlanError::Empty => write!(f, "No hay archivos seleccionados."),
            PlanError::Unknown(_) => write!(
                f,
                "Un archivo seleccionado ya no está en los resultados. Vuelve a analizar."
            ),
            PlanError::NotDuplicate(_) => {
                write!(f, "Solo se pueden retirar copias de un grupo verificado.")
            }
            PlanError::HardLinked(_) => write!(
                f,
                "El archivo tiene enlaces físicos: retirarlo no libera espacio."
            ),
            PlanError::WouldRemoveAll(_) => {
                write!(f, "Debe conservarse al menos una copia de cada grupo.")
            }
            PlanError::Conflict(_) => write!(
                f,
                "Hay un conflicto de destino: no se sobrescribe ningún archivo."
            ),
        }
    }
}

impl std::error::Error for PlanError {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", content = "detail", rename_all = "snake_case")]
pub enum Outcome {
    Cached(String),
    Trashed,
    Moved(String),
    Blocked(String),
    Failed(String),
}

#[derive(Debug, Clone, Serialize)]
pub struct OpResult {
    pub file: FileId,
    pub display: String,
    pub size: u64,
    pub outcome: Outcome,
}

pub struct Exec<'a> {
    pub cache: &'a mut DeletionCache,
    pub trash: TrashFn<'a>,
    pub cancel: &'a AtomicBool,
}

/// Unique, unguessable-enough plan id derived from time, a counter and the operations.
fn plan_id(now: i64, ops: &[PlanOp]) -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut h = blake3::Hasher::new();
    h.update(&now.to_le_bytes());
    h.update(&COUNTER.fetch_add(1, Ordering::Relaxed).to_le_bytes());
    h.update(&std::process::id().to_le_bytes());
    for op in ops {
        h.update(&op.file.to_le_bytes());
    }
    h.finalize().to_hex()[..16].to_string()
}

fn finish(ops: Vec<PlanOp>, now: i64) -> Plan {
    let total_bytes = ops.iter().map(|o| o.size).sum();
    Plan {
        id: plan_id(now, &ops),
        created_at: now,
        ops,
        total_bytes,
    }
}

fn live(r: &ScanReport, id: FileId) -> Result<&crate::scan::FileEntry, PlanError> {
    r.files
        .get(id)
        .filter(|f| !f.removed)
        .ok_or(PlanError::Unknown(id))
}

/// Plan to move the selected redundant copies to the deletion cache.
pub fn cleanup_plan(r: &ScanReport, selected: &[FileId], now: i64) -> Result<Plan, PlanError> {
    if selected.is_empty() {
        return Err(PlanError::Empty);
    }
    let selected: BTreeSet<FileId> = selected.iter().copied().collect();
    let group_of: HashMap<FileId, usize> = r
        .groups
        .iter()
        .enumerate()
        .flat_map(|(gi, g)| g.members.iter().map(move |&m| (m, gi)))
        .collect();
    let mut ops = Vec::new();
    for &id in &selected {
        let f = live(r, id)?;
        let gi = *group_of.get(&id).ok_or(PlanError::NotDuplicate(id))?;
        if f.links > 1 {
            return Err(PlanError::HardLinked(id));
        }
        let g = &r.groups[gi];
        let remaining: Vec<FileId> = g
            .members
            .iter()
            .copied()
            .filter(|m| !selected.contains(m))
            .collect();
        if remaining.is_empty() {
            return Err(PlanError::WouldRemoveAll(g.id));
        }
        let (suggested, _) = suggest_keeper(&r.files, &g.members);
        let keep = if remaining.contains(&suggested) {
            suggested
        } else {
            remaining[0]
        };
        ops.push(PlanOp {
            file: id,
            display: f.display.clone(),
            size: f.size,
            action: Action::Cache {
                keep,
                keep_display: r.files[keep].display.clone(),
                hash: g.hash.clone(),
            },
        });
    }
    Ok(finish(ops, now))
}

/// Plan to apply the selected organizer previews (conflicts are refused).
pub fn organize_plan(
    r: &ScanReport,
    previews: &[MovePreview],
    selected: &[FileId],
    now: i64,
) -> Result<Plan, PlanError> {
    if selected.is_empty() {
        return Err(PlanError::Empty);
    }
    let mut ops = Vec::new();
    for &id in selected.iter().collect::<BTreeSet<_>>() {
        let f = live(r, id)?;
        let p = previews
            .iter()
            .find(|p| p.file == id)
            .ok_or(PlanError::Unknown(id))?;
        if p.conflict.is_some() {
            return Err(PlanError::Conflict(id));
        }
        ops.push(PlanOp {
            file: id,
            display: f.display.clone(),
            size: f.size,
            action: Action::Move {
                to: p.to.clone(),
                to_display: p.to_display.clone(),
            },
        });
    }
    Ok(finish(ops, now))
}

fn blocked(msg: &str) -> Outcome {
    Outcome::Blocked(msg.to_string())
}

fn hash_is(path: &std::path::Path, expected: &str, cancel: &AtomicBool) -> bool {
    fsops::hash_file(path, None, cancel).is_ok_and(|(h, _)| h.to_hex().as_str() == expected)
}

fn exec_cache(
    r: &mut ScanReport,
    file: FileId,
    keep: FileId,
    hash: &str,
    ctx: &mut Exec<'_>,
    now: i64,
) -> Outcome {
    // `get`: a plan built from an older scan may name IDs this report does not have.
    let (Some(f), Some(k)) = (r.files.get(file), r.files.get(keep)) else {
        return blocked("El análisis cambió desde que se creó el plan. Revísalo de nuevo.");
    };
    if k.removed || !fsops::unchanged(&k.path, k.size, k.modified) {
        return blocked("La copia a conservar cambió o ya no existe: no se retira nada.");
    }
    if !fsops::unchanged(&f.path, f.size, f.modified) {
        return blocked("El archivo cambió desde el análisis. Vuelve a analizar.");
    }
    if !hash_is(&f.path, hash, ctx.cancel) || !hash_is(&k.path, hash, ctx.cancel) {
        return blocked("El contenido ya no coincide con el verificado. Vuelve a analizar.");
    }
    let (path, size) = (f.path.clone(), f.size);
    let outcome = match ctx.cache.put(&path, size, hash, now) {
        Ok(entry) => Outcome::Cached(entry),
        Err(e) if fsops::is_cross_device(&e) => match (ctx.trash)(&path) {
            Ok(()) => Outcome::Trashed,
            Err(t) => Outcome::Failed(format!(
                "No se pudo enviar a la papelera ({t}). El archivo no se ha tocado."
            )),
        },
        Err(e) => Outcome::Failed(format!(
            "No se pudo mover a la caché: {e}. El archivo no se ha tocado."
        )),
    };
    if matches!(outcome, Outcome::Cached(_) | Outcome::Trashed) {
        r.mark_removed(file);
    }
    outcome
}

fn exec_move(r: &mut ScanReport, file: FileId, to: &std::path::Path) -> Outcome {
    let Some(f) = r.files.get(file) else {
        return blocked("El análisis cambió desde que se creó el plan. Revísalo de nuevo.");
    };
    if !fsops::unchanged(&f.path, f.size, f.modified) {
        return blocked("El archivo cambió desde el análisis. Vuelve a analizar.");
    }
    if let Some(parent) = to.parent()
        && let Err(e) = fs::create_dir_all(parent)
    {
        return Outcome::Failed(format!("No se pudo crear la carpeta de destino: {e}"));
    }
    match fsops::move_no_replace(&f.path, to) {
        Ok(()) => {
            let in_downloads = r.downloads.as_deref().is_some_and(|d| is_within(to, d));
            let f = &mut r.files[file];
            f.path = to.to_path_buf();
            f.display = to.display().to_string();
            f.in_downloads = in_downloads;
            Outcome::Moved(f.display.clone())
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            blocked("Ya existe un archivo en el destino: no se sobrescribe.")
        }
        Err(e) if fsops::is_cross_device(&e) => {
            blocked("El destino está en otro volumen: no se mueve.")
        }
        Err(e) => Outcome::Failed(e.to_string()),
    }
}

/// Executes a plan. Taking `plan` by value makes a second execution impossible.
pub fn execute(plan: Plan, r: &mut ScanReport, mut ctx: Exec<'_>, now: i64) -> Vec<OpResult> {
    let expired = now - plan.created_at > PLAN_TTL_SECS || now < plan.created_at;
    plan.ops
        .into_iter()
        .map(|op| {
            let outcome = if expired {
                blocked("El plan ha caducado. Revísalo de nuevo.")
            } else if ctx.cancel.load(Ordering::Relaxed) {
                blocked("Cancelado antes de ejecutar.")
            } else {
                match &op.action {
                    Action::Cache { keep, hash, .. } => {
                        exec_cache(r, op.file, *keep, hash, &mut ctx, now)
                    }
                    Action::Move { to, .. } => exec_move(r, op.file, to),
                }
            };
            OpResult {
                file: op.file,
                display: op.display,
                size: op.size,
                outcome,
            }
        })
        .collect()
}
