//! Session state: what was analyzed, what is pending and what may be changed.
//!
//! The commands in `lib.rs` are thin wrappers over this module, so the whole flow runs in
//! tests against synthetic folders. Files are read, hashed and moved outside the state
//! lock; `busy` is what keeps scans and changes from overlapping.

use crate::tracker::{self, Batch, Change, MAX_CHANGES, Observer, Timing};
use fmf_core::cache::{CacheEntry, DeletionCache, Orphan};
use fmf_core::explore::{Exploration, explore, in_bucket};
use fmf_core::history::{self, Event, Item, Log};
use fmf_core::organize::{self, KnownDirs, MovePreview, Recommendation};
use fmf_core::plan::{self, Action, Exec, OpResult, Outcome, Plan, PlanOp};
use fmf_core::scan::{
    self, FileEntry, KeepReason, Phase, Progress, Root, ScanConfig, ScanError, ScanReport, Skipped,
};
use fmf_core::similar::{self, SimilarGroup};
use fmf_core::summary::{self, Summary, type_key};
use fmf_core::{FileId, fsops, is_within};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{self, File};
use std::io::{self, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub type Res<T> = Result<T, String>;

pub const PAGE: usize = 50;
/// Blocks of the second level of the map; the rest is added up in one block.
const TILES: usize = 24;
const DAY: i64 = 86_400;
const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
const HISTORY: &str = "history.jsonl";
const NO_RESULTS: &str = "Todavía no hay resultados. Analiza tus carpetas.";
pub const DEFAULT_IDENTITY: &str = "monochrome";

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// A panic elsewhere must not lock the user out; files on disk stay the source of truth.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Debug, Clone, Serialize)]
pub struct Candidate {
    pub id: usize,
    pub label: String,
    pub path: String,
    pub icon: &'static str,
    pub default_selected: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub cache_max_gb: f64,
    /// Files cached for longer are pointed out; the app never removes them.
    pub cache_max_days: i64,
    /// Chromatic identity of the interface.
    pub identity: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            cache_max_gb: 5.0,
            cache_max_days: 30,
            identity: DEFAULT_IDENTITY.into(),
        }
    }
}

impl Settings {
    fn limits_ok(&self) -> bool {
        (0.5..=1000.0).contains(&self.cache_max_gb) && (1..=365).contains(&self.cache_max_days)
    }

    fn max_bytes(&self) -> u64 {
        (self.cache_max_gb * GIB) as u64
    }
}

/// What a scan produced. Readers take a copy of the pointers and release the lock.
#[derive(Clone)]
struct Results {
    report: Arc<ScanReport>,
    similar: Arc<Vec<SimilarGroup>>,
    previews: Arc<Vec<MovePreview>>,
}

impl Results {
    fn new(report: Arc<ScanReport>, known: &KnownDirs) -> Self {
        Results {
            similar: Arc::new(similar::find_similar(&report.files, &report.groups)),
            previews: Arc::new(organize::preview_moves(&report.files, known)),
            report,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Job {
    Scan,
    Change,
}

#[derive(Default)]
struct Inner {
    /// Allow-list of folders the user may scan: known OS folders + native-dialog picks.
    candidates: Vec<(Candidate, PathBuf)>,
    results: Option<Results>,
    /// At most one plan waits for confirmation; creating another replaces it.
    pending: Option<Plan>,
    contexts: HashMap<String, String>,
    settings: Settings,
    busy: Option<Job>,
    selected: Vec<usize>,
    changes: VecDeque<Change>,
    stale: bool,
    tracker_warning: Option<String>,
    notices: Vec<String>,
}

pub struct Session {
    data_dir: PathBuf,
    known: KnownDirs,
    /// Why this window may not change files; `None` when it may.
    pub write_block: Option<String>,
    inner: Mutex<Inner>,
    /// Locked for as long as a change runs. Never taken while holding `inner`.
    cache: Mutex<DeletionCache>,
    /// Taken before `inner`, never after it.
    observer: Mutex<Option<Observer>>,
    cancel: AtomicBool,
    progress: Mutex<Option<Progress>>,
}

/// Holds `busy` and releases it even if the work panics.
struct Work<'a>(&'a Session);

impl Drop for Work<'_> {
    fn drop(&mut self) {
        lock(&self.0.inner).busy = None;
    }
}

#[derive(Serialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: usize,
    pub page: usize,
    pub page_size: usize,
}

/// Only the requested page is turned into owned data: a scan can hold millions of files.
fn paginate<T, U>(all: &[T], page: usize, f: impl FnMut(&T) -> U) -> Page<U> {
    let from = page.saturating_mul(PAGE);
    Page {
        items: all.iter().skip(from).take(PAGE).map(f).collect(),
        total: all.len(),
        page,
        page_size: PAGE,
    }
}

#[derive(Serialize)]
pub struct Status {
    pub busy: Option<Job>,
    pub has_results: bool,
    /// Something changed, or may have changed, since the analysis.
    pub stale: bool,
    /// Folders being watched right now; empty when tracking is off.
    pub watched: Vec<String>,
    pub tracker_warning: Option<String>,
    pub progress: Option<Progress>,
    pub roots: Vec<Root>,
    pub selected: Vec<usize>,
    pub write_block: Option<String>,
    pub notices: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", content = "detail", rename_all = "snake_case")]
pub enum ScanEnd {
    Done,
    Cancelled,
    Failed(String),
}

#[derive(Serialize)]
pub struct Overview {
    pub summary: Summary,
    pub roots: Vec<Root>,
    pub recommendations: Vec<Recommendation>,
}

#[derive(Serialize)]
pub struct FileRow {
    #[serde(flatten)]
    pub file: FileEntry,
    pub status: &'static str,
    pub group: Option<usize>,
}

#[derive(Serialize)]
pub struct GroupRow {
    pub id: usize,
    pub size: u64,
    pub wasted: u64,
    pub files: usize,
    pub keep: FileEntry,
    pub reason: KeepReason,
}

#[derive(Serialize)]
pub struct GroupView {
    #[serde(flatten)]
    pub group: GroupRow,
    /// The kept copy comes first.
    pub members: Page<FileEntry>,
}

#[derive(Serialize)]
pub struct SimilarView {
    pub key: String,
    pub members: Vec<FileEntry>,
    pub context: Option<String>,
}

#[derive(Serialize)]
pub struct SimilarPage {
    pub total: usize,
    pub index: usize,
    /// Groups the user marked as independent files.
    pub hidden: usize,
    pub group: Option<SimilarView>,
}

#[derive(Serialize)]
pub struct OrganizeView {
    pub recommendations: Vec<Recommendation>,
    pub moves: Page<MovePreview>,
    /// Every file that can be moved, on any page.
    pub ready: Vec<FileId>,
}

#[derive(Serialize)]
pub struct Execution {
    pub results: Vec<OpResult>,
    pub warning: Option<String>,
}

#[derive(Serialize)]
pub struct Restored {
    pub path: String,
    pub warning: Option<String>,
}

#[derive(Serialize)]
pub struct CacheRow {
    pub id: String,
    pub original: String,
    pub name: String,
    pub size: u64,
    pub deleted_at: i64,
    pub old: bool,
    pub restorable: bool,
}

#[derive(Serialize)]
pub struct CacheView {
    pub entries: Page<CacheRow>,
    pub total_bytes: u64,
    pub max_bytes: u64,
    pub max_days: i64,
    /// Files in the cache folder that its index does not know about.
    pub orphans: Vec<Orphan>,
}

/// What "open location" may point at. The path is always resolved here.
#[derive(Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum Place {
    File(FileId),
    Cached(String),
    Cache,
}

fn read_json<T: DeserializeOwned>(path: &Path) -> io::Result<Option<T>> {
    match fs::read(path) {
        Ok(b) => Ok(Some(serde_json::from_slice(&b)?)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Res<()> {
    let tmp = path.with_extension("tmp");
    let write = || -> io::Result<()> {
        let mut f = File::create(&tmp)?;
        f.write_all(&serde_json::to_vec_pretty(value)?)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    };
    write().map_err(|e| format!("No se pudo guardar: {e}"))
}

fn known_candidates(k: &KnownDirs) -> Vec<(Candidate, PathBuf)> {
    // Downloads first: it is where redundant copies usually live.
    let list = [
        (&k.downloads, "Descargas", "downloads", true),
        (&k.videos, "Vídeos", "videos", true),
        (&k.pictures, "Imágenes", "images", true),
        (&k.documents, "Documentos", "documents", true),
        (&k.desktop, "Escritorio", "desktop", true),
        (&k.music, "Música", "audio", false),
    ];
    list.iter()
        .filter_map(|(p, label, icon, sel)| {
            let path = p.as_ref().filter(|p| p.is_dir())?;
            Some((path.clone(), *label, *icon, *sel))
        })
        .enumerate()
        .map(|(id, (path, label, icon, default_selected))| {
            let c = Candidate {
                id,
                label: label.into(),
                path: path.display().to_string(),
                icon,
                default_selected,
            };
            (c, path)
        })
        .collect()
}

fn write_block(writes: bool, cache: &DeletionCache) -> Option<String> {
    let why = if !writes {
        "Versión de diagnóstico: analiza y prepara planes, pero no mueve ni restaura archivos."
    } else if !fsops::CAN_LOCK {
        "En este sistema todavía no se puede garantizar qué archivo se mueve: solo se analiza."
    } else if !cache.writable() {
        "Hay otra ventana de FindMyFile abierta: esta solo puede consultar."
    } else {
        return None;
    };
    Some(why.into())
}

/// Finds out how an operation that was in flight when the app closed really ended.
fn settle(e: &Event, cached: &[CacheEntry]) -> (&'static str, String) {
    let there = |p: &str| !p.is_empty() && Path::new(p).symlink_metadata().is_ok();
    let in_place = "Se interrumpió antes de aplicarse: el archivo sigue en su ubicación.";
    let unknown = "Se interrumpió y no se encuentra el archivo: revisa su ubicación.";
    let (file, detail) = (e.item.file.as_str(), e.item.detail.as_str());
    let stored = |c: &CacheEntry| match e.kind.as_str() {
        "restore" => c.id == detail,
        _ => c.deleted_at == e.at && c.original.display().to_string() == file,
    };
    let stored = cached.iter().any(stored);
    match e.kind.as_str() {
        "restore" if stored => ("blocked", "Se interrumpió: sigue en la caché.".into()),
        "restore" if there(file) => ("restored", "Restaurado a su ruta original".into()),
        "cleanup" if stored => ("cached", CACHED.into()),
        "cleanup" | "organize" if there(file) => ("blocked", in_place.into()),
        "organize" if there(detail) => ("moved", detail.into()),
        _ => ("unknown", unknown.into()),
    }
}

const CACHED: &str = "En la caché de borrado";

/// Journal line of one operation, before (`None`) and after it runs.
fn item_of(op: &PlanOp, done: Option<&Outcome>) -> Item {
    let (status, detail) = match (done, &op.action) {
        // The destination is what a later start needs to find out what happened.
        (None, Action::Move { to_display, .. }) => (history::PENDING, to_display.clone()),
        (None, Action::Cache { .. }) => (history::PENDING, String::new()),
        (Some(Outcome::Cached(_)), _) => ("cached", CACHED.to_string()),
        (Some(Outcome::Moved(to)), _) => ("moved", to.clone()),
        (Some(Outcome::Blocked(why)), _) => ("blocked", why.clone()),
    };
    Item {
        file: op.display.clone(),
        size: op.size,
        status: status.into(),
        detail,
    }
}

fn row(r: &ScanReport, g: &scan::DupGroup) -> GroupRow {
    let (keep, reason) = r.keeper(g);
    GroupRow {
        id: g.id,
        size: g.size,
        wasted: g.size * (g.members.len() as u64 - 1),
        files: g.members.len(),
        keep: r.files[keep].clone(),
        reason,
    }
}

fn group(r: &ScanReport, id: usize) -> Res<&scan::DupGroup> {
    let found = r.groups.iter().find(|g| g.id == id);
    found.ok_or_else(|| "Ese grupo ya no está en los resultados.".into())
}

impl Session {
    /// `writes` says whether this build may change files at all.
    pub fn open(data_dir: PathBuf, known: KnownDirs, writes: bool) -> io::Result<Self> {
        fs::create_dir_all(&data_dir)?;
        let mut notices = Vec::new();
        let mut settings = read_json(&data_dir.join("settings.json"))
            .ok()
            .map(Option::unwrap_or_default)
            .filter(Settings::limits_ok)
            .unwrap_or_else(|| {
                notices.push("Los ajustes guardados no son válidos: se usan los iniciales.".into());
                Settings::default()
            });
        if !crate::icons::known(&settings.identity) {
            settings.identity = DEFAULT_IDENTITY.into();
        }
        let contexts = read_json(&data_dir.join("contexts.json")).unwrap_or_else(|_| {
            notices.push("No se pudieron leer tus respuestas sobre archivos similares.".into());
            None
        });
        let cache = DeletionCache::open(data_dir.join("cache"), settings.max_bytes())?;
        if !cache.orphans().is_empty() {
            notices.push(
                "Hay archivos en la caché de borrado que su índice no reconoce. Puedes verlos en Historial.".into(),
            );
        }
        let s = Session {
            write_block: write_block(writes, &cache),
            inner: Mutex::new(Inner {
                candidates: known_candidates(&known),
                contexts: contexts.unwrap_or_default(),
                settings,
                notices,
                ..Inner::default()
            }),
            known,
            cache: Mutex::new(cache),
            observer: Mutex::new(None),
            cancel: AtomicBool::new(false),
            progress: Mutex::new(None),
            data_dir,
        };
        s.settle_interrupted();
        Ok(s)
    }

    fn history(&self) -> PathBuf {
        self.data_dir.join(HISTORY)
    }

    fn log(&self, event: &Event) -> io::Result<()> {
        history::append(&self.history(), event)
    }

    /// Only the window that owns the cache may do it: another one could be working.
    fn settle_interrupted(&self) {
        let cache = lock(&self.cache);
        if !cache.writable() {
            return;
        }
        let settled = history::interrupted(&self.history()).and_then(|open| {
            for e in &open {
                let (status, detail) = settle(e, cache.entries());
                let item = Item {
                    status: status.into(),
                    detail,
                    ..e.item.clone()
                };
                self.log(&Event { item, ..e.clone() })?;
            }
            Ok(open.len())
        });
        let notice = match settled {
            Ok(0) => return,
            Ok(n) => format!(
                "La última vez se interrumpieron {n} operaciones. Historial indica cómo terminó cada una."
            ),
            Err(e) => format!("No se pudo comprobar el historial: {e}"),
        };
        lock(&self.inner).notices.push(notice);
    }

    fn begin(&self, job: Job) -> Res<Work<'_>> {
        let mut inner = lock(&self.inner);
        idle(&inner)?;
        inner.busy = Some(job);
        self.cancel.store(false, Ordering::Relaxed);
        Ok(Work(self))
    }

    fn may_write(&self) -> Res<()> {
        self.write_block.clone().map_or(Ok(()), Err)
    }

    fn results(&self) -> Res<Results> {
        let r = lock(&self.inner).results.clone();
        r.ok_or_else(|| NO_RESULTS.into())
    }

    /// Stops the scan, or the operations of a plan that have not started yet.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn status(&self) -> Status {
        let watched = lock(&self.observer).as_ref().map_or(Vec::new(), |o| {
            o.roots.iter().map(|r| r.display().to_string()).collect()
        });
        let progress = lock(&self.progress).clone();
        let inner = lock(&self.inner);
        let report = inner.results.as_ref().map(|r| &r.report);
        Status {
            busy: inner.busy,
            has_results: report.is_some(),
            stale: inner.stale,
            watched,
            tracker_warning: inner.tracker_warning.clone(),
            progress,
            roots: report.map(|r| r.roots.clone()).unwrap_or_default(),
            selected: inner.selected.clone(),
            write_block: self.write_block.clone(),
            notices: inner.notices.clone(),
        }
    }

    // --- Scan ------------------------------------------------------------------

    pub fn candidates(&self) -> Vec<Candidate> {
        let inner = lock(&self.inner);
        inner.candidates.iter().map(|(c, _)| c.clone()).collect()
    }

    /// Adds a folder the user picked in the native dialog.
    pub fn add_candidate(&self, path: PathBuf) -> Res<Candidate> {
        if !path.is_dir() {
            return Err("La carpeta no está disponible.".into());
        }
        let mut inner = lock(&self.inner);
        let same = |p: &Path| is_within(p, &path) && is_within(&path, p);
        if let Some((c, _)) = inner.candidates.iter().find(|(_, p)| same(p)) {
            return Ok(c.clone());
        }
        let display = path.display().to_string();
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        let c = Candidate {
            id: inner.candidates.len(),
            label: name.unwrap_or_else(|| display.clone()),
            path: display,
            icon: "folder",
            default_selected: true,
        };
        inner.candidates.push((c.clone(), path));
        Ok(c)
    }

    /// Reserves the session for a scan; [`Self::run_scan`] must follow.
    pub fn prepare_scan(&self, ids: Vec<usize>) -> Res<ScanConfig> {
        let mut inner = lock(&self.inner);
        idle(&inner)?;
        if ids.is_empty() {
            return Err("Selecciona al menos una carpeta.".into());
        }
        let mut roots = Vec::new();
        for id in &ids {
            let (c, p) = inner.candidates.get(*id).ok_or("Carpeta no autorizada.")?;
            roots.push(Root::new(p.clone(), c.label.clone()));
        }
        inner.busy = Some(Job::Scan);
        inner.selected = ids;
        inner.pending = None;
        *lock(&self.progress) = None;
        self.cancel.store(false, Ordering::Relaxed);
        Ok(ScanConfig {
            roots,
            downloads: self.known.downloads.clone(),
            exclude: vec![self.data_dir.clone()],
            threads: std::thread::available_parallelism().map_or(2, |n| n.get().clamp(2, 4)),
        })
    }

    pub fn run_scan(&self, cfg: ScanConfig, emit: impl Fn(&Progress) + Sync) -> ScanEnd {
        let _work = Work(self);
        let started = now();
        // Changes that arrive while reading may be missing from the result.
        let was_stale = std::mem::replace(&mut lock(&self.inner).stale, false);
        let last = Mutex::new(Instant::now() - Duration::from_secs(1));
        let progress = |p: Progress| {
            let mut last = lock(&last);
            let notable = p.phase != Phase::Verifying || p.done == p.total;
            if notable || last.elapsed() >= Duration::from_millis(100) {
                *last = Instant::now();
                *lock(&self.progress) = Some(p.clone());
                emit(&p);
            }
        };
        let scanned = catch_unwind(AssertUnwindSafe(|| {
            scan::scan(&cfg, &self.cancel, &progress)
                .map(|r| Results::new(Arc::new(r), &self.known))
        }))
        .unwrap_or_else(|_| Err(ScanError::Failed("error interno".into())));
        let results = match scanned {
            Ok(r) => r,
            Err(e) => {
                lock(&self.inner).stale |= was_stale;
                return match e {
                    ScanError::Cancelled => ScanEnd::Cancelled,
                    ScanError::Failed(why) => ScanEnd::Failed(why),
                };
            }
        };
        let s = summary::summarize(&results.report, 0, now());
        let logged = self.log(&Event {
            id: history::new_id("scan"),
            at: now(),
            kind: "scan".into(),
            seq: 0,
            item: Item {
                file: format!("{} carpetas", results.report.roots.len()),
                size: s.analyzed_bytes,
                status: "done".into(),
                detail: format!("{} archivos · {} grupos verificados", s.files, s.groups),
            },
        });
        let mut inner = lock(&self.inner);
        inner.changes.retain(|c| c.at >= started);
        inner.results = Some(results);
        inner.pending = None; // file IDs in a plan belong to the report it was built from
        if let Err(e) = logged {
            let notice = format!("El análisis no se pudo anotar en el historial: {e}");
            inner.notices.push(notice);
        }
        ScanEnd::Done
    }

    // --- Results ---------------------------------------------------------------

    fn is_hidden(contexts: &HashMap<String, String>, g: &SimilarGroup) -> bool {
        contexts
            .get(&g.context_key)
            .is_some_and(|c| c == "independent")
    }

    /// Similar groups still offered to the user: not the ones marked as independent.
    fn shown_similar<'a>(&self, r: &'a Results) -> Vec<&'a SimilarGroup> {
        let contexts = &lock(&self.inner).contexts;
        let shown = r.similar.iter().filter(|g| !Self::is_hidden(contexts, g));
        shown.collect()
    }

    pub fn overview(&self) -> Res<Overview> {
        let r = self.results()?;
        let similar = self.shown_similar(&r).len();
        let summary = summary::summarize(&r.report, similar, now());
        Ok(Overview {
            recommendations: organize::recommendations(
                &r.report,
                &summary,
                &r.previews,
                similar,
                now(),
            ),
            roots: r.report.roots.clone(),
            summary,
        })
    }

    pub fn explore(&self, dim: &str, key: &str) -> Res<Exploration> {
        Ok(explore(&self.results()?.report, dim, key, now(), TILES))
    }

    pub fn skipped(&self, page: usize) -> Res<Page<Skipped>> {
        let r = self.results()?;
        let mut p = paginate(&r.report.skipped, page, Skipped::clone);
        p.total = r.report.skipped_total;
        Ok(p)
    }

    pub fn files(
        &self,
        query: &str,
        category: Option<&str>,
        root: Option<usize>,
        page: usize,
    ) -> Res<Page<FileRow>> {
        let results = self.results()?;
        let r = &results.report;
        let mut role: HashMap<FileId, (&'static str, usize)> = HashMap::new();
        for g in &r.groups {
            let (keep, _) = r.keeper(g);
            for &m in &g.members {
                role.insert(m, (if m == keep { "keep" } else { "duplicate" }, g.id));
            }
        }
        let shown = self.shown_similar(&results);
        let similar: HashSet<FileId> = shown.iter().flat_map(|s| s.members.clone()).collect();
        let q = query.trim().to_lowercase();
        let mut hits: Vec<&FileEntry> = r
            .files
            .iter()
            .filter(|f| !f.removed && root.is_none_or(|x| x == f.root))
            .filter(|f| category.is_none_or(|c| type_key(f.category) == c))
            .filter(|f| q.is_empty() || f.display.to_lowercase().contains(&q))
            .collect();
        hits.sort_by(|a, b| b.size.cmp(&a.size).then(a.id.cmp(&b.id)));
        Ok(paginate(&hits, page, |f| {
            let (status, group) = match (role.get(&f.id), f.alias_of) {
                (Some((s, g)), _) => (*s, Some(*g)),
                (None, Some(main)) => ("linked", role.get(&main).map(|(_, g)| *g)),
                _ if f.unverified => ("unverified", None),
                _ if similar.contains(&f.id) => ("similar", None),
                _ => ("unique", None),
            };
            FileRow {
                file: (*f).clone(),
                status,
                group,
            }
        }))
    }

    /// One page of verified groups, optionally those with redundant copies in one bucket
    /// of the map; `focus` jumps to the page holding that group.
    pub fn groups(
        &self,
        bucket: Option<(String, String)>,
        page: usize,
        focus: Option<usize>,
    ) -> Res<Page<GroupRow>> {
        let results = self.results()?;
        let (r, t) = (&results.report, now());
        let groups: Vec<_> = r
            .groups
            .iter()
            .filter(|g| {
                bucket.as_ref().is_none_or(|(dim, key)| {
                    let (keep, _) = r.keeper(g);
                    let mut redundant = g.members.iter().filter(|&&m| m != keep);
                    redundant.any(|&m| in_bucket(&r.files[m], dim, key, t))
                })
            })
            .collect();
        let focused = focus.and_then(|id| groups.iter().position(|g| g.id == id));
        let page = focused.map_or(page, |i| i / PAGE);
        Ok(paginate(&groups, page, |g| row(r, g)))
    }

    pub fn group(&self, id: usize, page: usize) -> Res<GroupView> {
        let results = self.results()?;
        let r = &results.report;
        let g = group(r, id)?;
        let (keep, _) = r.keeper(g);
        let mut members = vec![keep];
        members.extend(g.members.iter().filter(|&&m| m != keep));
        Ok(GroupView {
            group: row(r, g),
            members: paginate(&members, page, |&m| r.files[m].clone()),
        })
    }

    /// The redundant copies of a group that can be removed, on any page.
    pub fn suggested(&self, id: usize) -> Res<Vec<FileId>> {
        let results = self.results()?;
        let r = &results.report;
        let g = group(r, id)?;
        let (keep, _) = r.keeper(g);
        let removable = |m: &FileId| *m != keep && r.files[*m].links <= 1;
        Ok(g.members.iter().copied().filter(removable).collect())
    }

    pub fn choose_keeper(&self, group: usize, file: FileId) -> Res<()> {
        let mut inner = lock(&self.inner);
        idle(&inner)?;
        inner.pending = None;
        let r = inner.results.as_mut().ok_or(NO_RESULTS)?;
        if Arc::make_mut(&mut r.report).choose_keeper(group, file) {
            Ok(())
        } else {
            Err("Ese archivo no es una copia de este grupo.".into())
        }
    }

    /// One group of similar names at a time. `file` jumps to the group holding it and
    /// `hidden` browses the ones marked as independent.
    pub fn similar(&self, index: usize, file: Option<FileId>, hidden: bool) -> Res<SimilarPage> {
        let r = self.results()?;
        let inner = lock(&self.inner);
        let (independent, open): (Vec<_>, Vec<_>) = r
            .similar
            .iter()
            .partition(|g| Self::is_hidden(&inner.contexts, g));
        let list = if hidden { &independent } else { &open };
        let holds = |f: FileId| list.iter().position(|g| g.members.contains(&f));
        let index = file.and_then(holds).unwrap_or(index);
        let index = index.min(list.len().saturating_sub(1));
        Ok(SimilarPage {
            total: list.len(),
            index,
            hidden: independent.len(),
            group: list.get(index).map(|g| SimilarView {
                key: g.context_key.clone(),
                members: g
                    .members
                    .iter()
                    .map(|&m| r.report.files[m].clone())
                    .collect(),
                context: inner.contexts.get(&g.context_key).cloned(),
            }),
        })
    }

    pub fn save_context(&self, key: String, choice: String) -> Res<()> {
        let known = self.results()?.similar.iter().any(|g| g.context_key == key);
        if !known || !["versions", "independent", "later"].contains(&choice.as_str()) {
            return Err("Contexto no válido.".into());
        }
        let mut inner = lock(&self.inner);
        let mut next = inner.contexts.clone();
        next.insert(key, choice);
        write_json(&self.data_dir.join("contexts.json"), &next)?;
        inner.contexts = next;
        Ok(())
    }

    // --- Plans -----------------------------------------------------------------

    /// Destinations may have appeared or gone since the scan, so they are checked again.
    fn fresh_previews(&self) -> Res<Results> {
        let mut r = self.results()?;
        r.previews = Arc::new(organize::preview_moves(&r.report.files, &self.known));
        Ok(r)
    }

    pub fn organize(&self, page: usize) -> Res<OrganizeView> {
        let r = self.fresh_previews()?;
        let similar = self.shown_similar(&r).len();
        let s = summary::summarize(&r.report, similar, now());
        let ready = r.previews.iter().filter(|m| m.conflict.is_none());
        Ok(OrganizeView {
            recommendations: organize::recommendations(&r.report, &s, &r.previews, similar, now()),
            ready: ready.map(|m| m.file).collect(),
            moves: paginate(&r.previews, page, MovePreview::clone),
        })
    }

    pub fn cleanup_plan(&self, files: &[FileId]) -> Res<Plan> {
        let r = self.results()?;
        let plan = plan::cleanup_plan(&r.report, files, now()).map_err(|e| e.to_string())?;
        self.propose(plan, &r)
    }

    pub fn organize_plan(&self, files: &[FileId]) -> Res<Plan> {
        let r = self.fresh_previews()?;
        let plan = plan::organize_plan(&r.report, &r.previews, files, now());
        self.propose(plan.map_err(|e| e.to_string())?, &r)
    }

    /// Plans name files by ID within one state of the report, which must still be current.
    fn propose(&self, plan: Plan, built_from: &Results) -> Res<Plan> {
        let mut inner = lock(&self.inner);
        idle(&inner)?;
        let current = inner.results.as_ref().map(|r| &r.report);
        if !current.is_some_and(|r| Arc::ptr_eq(r, &built_from.report)) {
            return Err("Los resultados han cambiado. Revisa la selección.".into());
        }
        inner.pending = Some(plan.clone());
        Ok(plan)
    }

    /// Executes the pending plan once. Each file is journaled before and after.
    pub fn execute(&self, plan_id: &str) -> Res<Execution> {
        self.may_write()?;
        let _work = self.begin(Job::Change)?;
        let (plan, report) = {
            let mut inner = lock(&self.inner);
            let report = inner.results.as_ref().map(|r| r.report.id);
            let plan = inner.pending.take_if(|p| p.id == plan_id);
            plan.zip(report)
                .ok_or("El plan no existe, ya se ejecutó o fue sustituido.")?
        };
        let kind = match plan.ops.first().map(|o| &o.action) {
            Some(Action::Move { .. }) => "organize",
            _ => "cleanup",
        };
        let (id, at) = (plan.id.clone(), now());
        let mut unlogged = false;
        let mut journal = |seq: usize, op: &PlanOp, done: Option<&Outcome>| {
            let logged = self.log(&Event {
                id: id.clone(),
                at,
                kind: kind.into(),
                seq,
                item: item_of(op, done),
            });
            unlogged |= done.is_some() && logged.is_err();
            logged
        };
        let results = plan::execute(
            plan,
            report,
            Exec {
                cache: &mut lock(&self.cache),
                journal: &mut journal,
                cancel: &self.cancel,
            },
            at,
        );
        let report = {
            let mut inner = lock(&self.inner);
            inner.results.as_mut().map(|r| {
                plan::apply(Arc::make_mut(&mut r.report), &results);
                r.report.clone()
            })
        };
        if let Some(report) = report {
            let updated = Results::new(report, &self.known);
            lock(&self.inner).results = Some(updated);
        }
        Ok(Execution {
            results,
            warning: unlogged.then(|| UNLOGGED.into()),
        })
    }

    // --- Deletion cache and history ----------------------------------------------

    pub fn cache_view(&self, page: usize) -> Res<CacheView> {
        let (max_bytes, max_days) = {
            let s = &lock(&self.inner).settings;
            (s.max_bytes(), s.cache_max_days)
        };
        let Ok(mut cache) = self.cache.try_lock() else {
            return Err("Espera a que terminen los cambios en curso.".into());
        };
        cache.refresh().map_err(|e| e.to_string())?;
        let mut entries: Vec<&CacheEntry> = cache.entries().iter().collect();
        entries.sort_by_key(|e| std::cmp::Reverse(e.deleted_at));
        let limit = now().saturating_sub(max_days * DAY);
        let mut orphans = cache.orphans();
        orphans.truncate(PAGE);
        Ok(CacheView {
            entries: paginate(&entries, page, |e| CacheRow {
                id: e.id.clone(),
                original: e.original.display().to_string(),
                name: e.name.clone(),
                size: e.size,
                deleted_at: e.deleted_at,
                old: e.deleted_at < limit,
                restorable: e.real.is_some(),
            }),
            total_bytes: cache.total_bytes(),
            max_bytes,
            max_days,
            orphans,
        })
    }

    pub fn restore(&self, id: &str) -> Res<Restored> {
        self.may_write()?;
        let _work = self.begin(Job::Change)?;
        let mut cache = lock(&self.cache);
        let entry = cache.entries().iter().find(|e| e.id == id);
        let e = entry.cloned().ok_or("La entrada ya no está en la caché.")?;
        let shown = e.original.display().to_string();
        let (op, at) = (history::new_id("restore"), now());
        let event = |status: &str, detail: String| Event {
            id: op.clone(),
            at,
            kind: "restore".into(),
            seq: 0,
            item: Item {
                file: shown.clone(),
                size: e.size,
                status: status.into(),
                detail,
            },
        };
        self.log(&event(history::PENDING, e.id.clone()))
            .map_err(|e| {
                format!("No se pudo escribir el historial; no se ha cambiado nada: {e}")
            })?;
        let done = cache
            .restore(id, &self.cancel)
            .map_err(|e| fsops::explain(&e));
        let logged = self.log(&match &done {
            Ok(_) => event("restored", "Restaurado a su ruta original".into()),
            Err(why) => event("blocked", why.clone()),
        });
        done.map_err(|why| format!("No se ha restaurado: {why}."))?;
        let mut inner = lock(&self.inner);
        inner.stale |= inner.results.is_some();
        Ok(Restored {
            path: shown.clone(),
            warning: logged.is_err().then(|| UNLOGGED.into()),
        })
    }

    pub fn history_page(&self, page: usize) -> Res<Log> {
        history::read(&self.history(), page, PAGE)
            .map_err(|e| format!("No se pudo leer el historial: {e}"))
    }

    // --- Settings ----------------------------------------------------------------

    pub fn settings(&self) -> Settings {
        lock(&self.inner).settings.clone()
    }

    fn save(&self, change: impl FnOnce(&mut Settings)) -> Res<Settings> {
        let mut inner = lock(&self.inner);
        let mut next = inner.settings.clone();
        change(&mut next);
        write_json(&self.data_dir.join("settings.json"), &next)?;
        inner.settings = next.clone();
        Ok(next)
    }

    pub fn save_limits(&self, max_gb: f64, max_days: i64) -> Res<Settings> {
        let wanted = Settings {
            cache_max_gb: max_gb,
            cache_max_days: max_days,
            ..Settings::default()
        };
        if !wanted.limits_ok() {
            return Err("Límites no válidos: entre 0,5 y 1000 GB y entre 1 y 365 días.".into());
        }
        let Ok(mut cache) = self.cache.try_lock() else {
            return Err("Espera a que terminen los cambios en curso.".into());
        };
        let saved = self.save(|s| (s.cache_max_gb, s.cache_max_days) = (max_gb, max_days))?;
        cache.max_bytes = saved.max_bytes();
        Ok(saved)
    }

    pub fn set_identity(&self, id: &str) -> Res<()> {
        if !crate::icons::known(id) {
            return Err("Esa identidad no existe.".into());
        }
        self.save(|s| s.identity = id.into()).map(drop)
    }

    // --- Tracker -----------------------------------------------------------------

    /// Starts or stops watching the folders of the current results.
    pub fn watch(&self, enabled: bool, on: impl Fn(Batch) + Send + 'static) -> Res<()> {
        self.watch_with(enabled, Timing::default(), on)
    }

    fn watch_with(
        &self,
        enabled: bool,
        timing: Timing,
        on: impl Fn(Batch) + Send + 'static,
    ) -> Res<()> {
        let mut observer = lock(&self.observer);
        *observer = None;
        lock(&self.inner).tracker_warning = None;
        if !enabled {
            return Ok(());
        }
        let r = self.results()?;
        // A folder the scan refused to open (a link, for example) is not watched either.
        let opened = r.report.roots.iter().filter(|r| r.real.is_some());
        let roots: Vec<PathBuf> = opened.map(|r| r.path.clone()).collect();
        if roots.is_empty() {
            return Err("No hay carpetas analizadas que se puedan observar.".into());
        }
        *observer = Some(tracker::observe(roots, self.data_dir.clone(), timing, on)?);
        Ok(())
    }

    /// After a new scan, a running tracker moves on to the folders that were analyzed.
    pub fn follow_results(&self, on: impl Fn(Batch) + Send + 'static) {
        if lock(&self.observer).is_none() {
            return;
        }
        if let Err(e) = self.watch(true, on) {
            lock(&self.inner).tracker_warning = Some(e);
        }
    }

    pub fn record(&self, batch: Batch) {
        let mut inner = lock(&self.inner);
        for c in batch.changes {
            inner.changes.push_front(c);
        }
        inner.changes.truncate(MAX_CHANGES);
        inner.tracker_warning = batch.lost.or(inner.tracker_warning.take());
        inner.stale = true;
    }

    pub fn changes(&self) -> Vec<Change> {
        lock(&self.inner).changes.iter().cloned().collect()
    }

    pub fn locate(&self, place: &Place) -> Res<PathBuf> {
        match place {
            Place::File(id) => {
                let r = self.results()?;
                let f = r.report.files.get(*id).filter(|f| !f.removed);
                let f = f.ok_or("El archivo ya no está disponible.")?;
                Ok(f.path.clone())
            }
            Place::Cached(id) => {
                let cache = self.cache.try_lock();
                let cache = cache.map_err(|_| "Espera a que terminen los cambios en curso.")?;
                let e = cache.entries().iter().find(|e| e.id == *id);
                let e = e.ok_or("La entrada ya no está en la caché.")?;
                Ok(cache.stored(e))
            }
            Place::Cache => Ok(self.data_dir.join("cache")),
        }
    }
}

const UNLOGGED: &str =
    "El cambio se aplicó, pero no se pudo anotar en el historial. Comprueba el espacio en disco.";

fn idle(inner: &Inner) -> Res<()> {
    match inner.busy {
        None => Ok(()),
        Some(Job::Scan) => Err("Espera a que termine el análisis.".into()),
        Some(Job::Change) => Err("Espera a que terminen los cambios en curso.".into()),
    }
}

#[cfg(test)]
mod tests;
