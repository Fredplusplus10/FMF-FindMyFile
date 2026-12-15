//! Immutable plans: the only way the engine changes user files.
//!
//! A plan lists exact operations on exact objects. It is created from backend data
//! (never from paths sent by the UI), expires, and is consumed by value when executed,
//! so the same plan cannot run twice. Right before acting, every object is locked and
//! compared with the one in the plan, and it is moved through that same lock.

use crate::cache::DeletionCache;
use crate::fsops::{self, Locked, Target};
use crate::history::new_id;
use crate::organize::MovePreview;
use crate::scan::ScanReport;
use crate::{FileId, is_within};
use serde::Serialize;
use std::collections::hash_map::Entry;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub const PLAN_TTL_SECS: i64 = 15 * 60;

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    /// Move a verified redundant copy to the deletion cache, keeping `keep`.
    Cache {
        keep: FileId,
        keep_display: String,
        hash: String,
        #[serde(skip)]
        keep_target: Target,
    },
    /// Move a file to a new folder without overwriting.
    Move {
        #[serde(skip)]
        to: PathBuf,
        to_display: String,
        /// Where the destination folder really is (or will be once created).
        #[serde(skip)]
        to_real: PathBuf,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct PlanOp {
    pub file: FileId,
    pub display: String,
    pub size: u64,
    /// The object the user approves; nothing else is ever moved in its place.
    #[serde(skip)]
    pub target: Target,
    pub action: Action,
}

#[derive(Debug, Clone, Serialize)]
pub struct Plan {
    pub id: String,
    /// Report the file IDs belong to.
    #[serde(skip)]
    pub report: u64,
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
    Changed(FileId),
    OutOfScope(FileId),
    OtherVolume(FileId),
    Destination(FileId),
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            PlanError::Empty => "No hay archivos seleccionados.",
            PlanError::Unknown(_) => {
                "Un archivo seleccionado ya no está en los resultados. Vuelve a analizar."
            }
            PlanError::NotDuplicate(_) => "Solo se pueden retirar copias de un grupo verificado.",
            PlanError::HardLinked(_) => {
                "El archivo tiene enlaces físicos: retirarlo no libera espacio."
            }
            PlanError::WouldRemoveAll(_) => "Debe conservarse al menos una copia de cada grupo.",
            PlanError::Conflict(_) => {
                "Hay un conflicto de destino: no se sobrescribe ningún archivo."
            }
            PlanError::Changed(_) => {
                "Un archivo seleccionado cambió desde el análisis. Vuelve a analizar."
            }
            PlanError::OutOfScope(_) => {
                "Un archivo seleccionado está ahora fuera de las carpetas analizadas."
            }
            PlanError::OtherVolume(_) => {
                "El destino está en otra unidad: solo se mueve dentro de la misma."
            }
            PlanError::Destination(_) => "No se puede comprobar la carpeta de destino.",
        })
    }
}

impl std::error::Error for PlanError {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", content = "detail", rename_all = "snake_case")]
pub enum Outcome {
    Cached(String),
    Moved(String),
    Blocked(String),
}

#[derive(Debug, Clone, Serialize)]
pub struct OpResult {
    pub file: FileId,
    pub display: String,
    pub size: u64,
    pub outcome: Outcome,
    /// New path of a file that was moved to another folder.
    #[serde(skip)]
    pub to: Option<PathBuf>,
}

/// Records one operation durably, before it runs (`None`) and after (`Some`).
pub type Journal<'a> = &'a mut dyn FnMut(usize, &PlanOp, Option<&Outcome>) -> io::Result<()>;

pub struct Exec<'a> {
    pub cache: &'a mut DeletionCache,
    pub journal: Journal<'a>,
    pub cancel: &'a AtomicBool,
}

fn finish(kind: &str, r: &ScanReport, ops: Vec<PlanOp>, now: i64) -> Plan {
    Plan {
        id: new_id(kind),
        report: r.id,
        created_at: now,
        total_bytes: ops.iter().map(|o| o.size).sum(),
        ops,
    }
}

fn live(r: &ScanReport, id: FileId) -> Result<&crate::scan::FileEntry, PlanError> {
    r.files
        .get(id)
        .filter(|f| !f.removed)
        .ok_or(PlanError::Unknown(id))
}

/// Identifies the object behind a listed file, which must be the one that was analyzed
/// and must really lie inside the authorized folder.
fn capture(r: &ScanReport, id: FileId) -> Result<Target, PlanError> {
    let f = live(r, id)?;
    let t = fsops::target_of(&f.path).map_err(|_| PlanError::Changed(id))?;
    let as_scanned = match &f.stamp {
        Some(s) => s.same_file(&t.stamp),
        // Never opened by the scan (no other file shares its size): what was listed.
        None => t.stamp.size == f.size && t.stamp.modified_secs() == f.modified,
    };
    if !as_scanned {
        return Err(PlanError::Changed(id));
    }
    let scope = r.roots[f.root].real.as_deref();
    if !scope.is_some_and(|s| is_within(&t.real, s)) {
        return Err(PlanError::OutOfScope(id));
    }
    Ok(t)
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
    // One kept copy per group, chosen and identified once.
    let mut kept: HashMap<usize, (FileId, Target)> = HashMap::new();
    let mut ops = Vec::new();
    for &id in &selected {
        let f = live(r, id)?;
        let gi = *group_of.get(&id).ok_or(PlanError::NotDuplicate(id))?;
        let g = &r.groups[gi];
        if f.links > 1 {
            return Err(PlanError::HardLinked(id));
        }
        if let Entry::Vacant(slot) = kept.entry(gi) {
            let (suggested, _) = r.keeper(g);
            let keep = if selected.contains(&suggested) {
                *g.members
                    .iter()
                    .find(|m| !selected.contains(m))
                    .ok_or(PlanError::WouldRemoveAll(g.id))?
            } else {
                suggested
            };
            slot.insert((keep, capture(r, keep)?));
        }
        let (keep, keep_target) = kept[&gi].clone();
        let target = capture(r, id)?;
        if target.stamp.links > 1 || target.stamp.same_object(&keep_target.stamp) {
            return Err(PlanError::HardLinked(id));
        }
        ops.push(PlanOp {
            file: id,
            display: f.display.clone(),
            size: f.size,
            target,
            action: Action::Cache {
                keep,
                keep_display: r.files[keep].display.clone(),
                hash: g.hash.clone(),
                keep_target,
            },
        });
    }
    Ok(finish("cleanup", r, ops, now))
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
        let target = capture(r, id)?;
        let (to_real, volume) =
            p.to.parent()
                .and_then(|d| fsops::real_dir(d).ok())
                .ok_or(PlanError::Destination(id))?;
        if volume != target.stamp.volume {
            return Err(PlanError::OtherVolume(id));
        }
        ops.push(PlanOp {
            file: id,
            display: f.display.clone(),
            size: f.size,
            target,
            action: Action::Move {
                to: p.to.clone(),
                to_display: p.to_display.clone(),
                to_real,
            },
        });
    }
    Ok(finish("organize", r, ops, now))
}

fn blocked(msg: &str) -> Outcome {
    Outcome::Blocked(msg.to_string())
}

/// Nothing was changed: the object could not be secured or is not the approved one.
fn refused(what: &str, e: &io::Error) -> Outcome {
    Outcome::Blocked(format!("{what}: {}.", fsops::explain(e)))
}

fn exec_cache(op: &PlanOp, keep: &Target, hash: &str, ctx: &mut Exec<'_>, now: i64) -> Outcome {
    let same = |l: &Locked| l.hash(ctx.cancel).map(|h| h.to_hex().as_str() == hash);
    let file = match Locked::open(&op.target, true) {
        Ok(l) => l,
        Err(e) => return refused("No se retira", &e),
    };
    // Held until the copy has been moved, so the survivor cannot vanish or change meanwhile.
    let keep = match Locked::open(keep, false) {
        Ok(l) => l,
        Err(e) => return refused("No se retira nada, falla la copia a conservar", &e),
    };
    // Already implied by the plan and by both locks; repeated because it must never fail.
    if file.target.stamp.links > 1 || file.target.stamp.same_object(&keep.target.stamp) {
        return blocked("Es el mismo archivo físico que la copia a conservar.");
    }
    match (same(&file), same(&keep)) {
        (Ok(true), Ok(true)) => {}
        (Err(e), _) | (_, Err(e)) => return refused("No se pudo comprobar el contenido", &e),
        _ => return blocked("El contenido ya no coincide con el verificado. Vuelve a analizar."),
    }
    match ctx.cache.put(file, hash, now) {
        Ok(entry) => Outcome::Cached(entry),
        Err(e) => refused("No se retira", &e),
    }
}

fn exec_move(op: &PlanOp, to: &Path, to_real: &Path) -> Outcome {
    let (Some(parent), Some(name)) = (to.parent(), to.file_name()) else {
        return blocked("El destino no es válido.");
    };
    let file = match Locked::open(&op.target, true) {
        Ok(l) => l,
        Err(e) => return refused("No se mueve", &e),
    };
    // The content is not hashed here, so not even its metadata may have changed.
    if file.target.stamp != op.target.stamp {
        return blocked("El archivo cambió desde que se creó el plan. Revísalo de nuevo.");
    }
    let dir = match fsops::ensure_dir(parent, to_real) {
        Ok(d) => d,
        Err(e) => return refused("No se puede usar la carpeta de destino", &e),
    };
    match file.move_into(&dir, name) {
        Ok(_) => Outcome::Moved(to.display().to_string()),
        Err(e) => refused("No se mueve", &e),
    }
}

/// Executes a plan built from report `report`. Taking `plan` by value makes a second
/// execution impossible. An operation that cannot be journaled is not attempted, and
/// nothing else runs after one whose result could not be written.
pub fn execute(plan: Plan, report: u64, mut ctx: Exec<'_>, now: i64) -> Vec<OpResult> {
    let stale = if plan.report != report {
        Some("El análisis cambió desde que se creó el plan. Revísalo de nuevo.")
    } else if now - plan.created_at > PLAN_TTL_SECS || now < plan.created_at {
        Some("El plan ha caducado. Revísalo de nuevo.")
    } else {
        None
    };
    let mut journal_broken = false;
    let mut results = Vec::new();
    for (i, op) in plan.ops.into_iter().enumerate() {
        let outcome = if let Some(why) = stale {
            blocked(why)
        } else if ctx.cancel.load(Ordering::Relaxed) {
            blocked("Cancelado antes de ejecutar.")
        } else if journal_broken || (ctx.journal)(i, &op, None).is_err() {
            blocked("No se pudo escribir el historial: no se toca el archivo.")
        } else {
            let done = match &op.action {
                Action::Cache {
                    keep_target, hash, ..
                } => exec_cache(&op, keep_target, hash, &mut ctx, now),
                Action::Move { to, to_real, .. } => exec_move(&op, to, to_real),
            };
            journal_broken = (ctx.journal)(i, &op, Some(&done)).is_err();
            done
        };
        let to = match (&outcome, op.action) {
            (Outcome::Moved(_), Action::Move { to, .. }) => Some(to),
            _ => None,
        };
        results.push(OpResult {
            file: op.file,
            display: op.display,
            size: op.size,
            outcome,
            to,
        });
    }
    results
}

/// Brings the report up to date with what was done, as a new scan would see it.
pub fn apply(r: &mut ScanReport, results: &[OpResult]) {
    let mut gone = HashSet::new();
    for res in results {
        let leaves = match (&res.outcome, &res.to) {
            (Outcome::Cached(_), _) => true,
            (Outcome::Moved(_), Some(to)) => !r.relocate(res.file, to),
            _ => false,
        };
        if leaves {
            gone.insert(res.file);
        }
    }
    r.remove(&gone);
}
