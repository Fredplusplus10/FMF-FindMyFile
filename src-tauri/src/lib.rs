//! Tauri adapter: typed commands, job state and events.
//!
//! Every decision about user files is made in `fmf-core`. This layer only maps
//! opaque IDs from the UI to engine data, keeps the session state and persists
//! settings, history and context in the app's local data directory.

use fmf_core::cache::{DeletionCache, select_evictions};
use fmf_core::organize::{self, KnownDirs, MovePreview, Recommendation};
use fmf_core::plan::{self, Action, Exec, OpResult, Outcome, Plan};
use fmf_core::scan::{
    self, FileEntry, KeepReason, Phase, Progress, Root, ScanConfig, ScanReport, suggest_keeper,
};
use fmf_core::similar::{self, SimilarGroup};
use fmf_core::summary::{self, Summary, age_bucket, type_key};
use fmf_core::{FileId, fsops, is_within};
use notify::event::ModifyKind;
use notify::{EventKind, RecursiveMode, Watcher};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

const PAGE: usize = 50;
const MAX_CHANGES: usize = 300;
const MAX_HISTORY: usize = 200;
const DAY: i64 = 86_400;
const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

type CmdResult<T> = Result<T, String>;

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

#[derive(Clone, Serialize)]
struct Candidate {
    id: usize,
    label: String,
    path: String,
    icon: &'static str,
    default_selected: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    cache_max_gb: f64,
    cache_max_days: i64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            cache_max_gb: 5.0,
            cache_max_days: 30,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct HistoryItem {
    file: String,
    size: u64,
    status: String,
    detail: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct HistoryRecord {
    id: String,
    at: i64,
    kind: String,
    done: bool,
    items: Vec<HistoryItem>,
}

#[derive(Clone, Serialize)]
struct Change {
    at: i64,
    kind: &'static str,
    path: String,
}

struct Inner {
    data_dir: PathBuf,
    known: KnownDirs,
    /// Allow-list of folders the user may scan: known OS folders + native-dialog picks.
    candidates: Vec<(Candidate, PathBuf)>,
    report: Option<ScanReport>,
    similar: Vec<SimilarGroup>,
    previews: Vec<MovePreview>,
    /// At most one plan waits for confirmation; creating another replaces it.
    pending: Option<Plan>,
    contexts: HashMap<String, String>,
    scanning: bool,
    stale: bool,
    selected: Vec<usize>,
    watcher: Option<notify::RecommendedWatcher>,
    changes: VecDeque<Change>,
    settings: Settings,
    cache: DeletionCache,
}

struct AppState {
    inner: Mutex<Inner>,
    cancel: AtomicBool,
    progress: Mutex<Option<Progress>>,
}

/// A panic elsewhere must not lock the user out; files on disk stay the source of truth.
fn lock(state: &AppState) -> MutexGuard<'_, Inner> {
    state.inner.lock().unwrap_or_else(|e| e.into_inner())
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
    fs::rename(tmp, path)
}

fn append_history(data_dir: &Path, rec: &HistoryRecord) -> io::Result<()> {
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(data_dir.join("history.jsonl"))?;
    writeln!(f, "{}", serde_json::to_string(rec)?)
}

fn record(kind: &str, items: Vec<HistoryItem>) -> HistoryRecord {
    HistoryRecord {
        id: format!("{kind}-{}", now()),
        at: now(),
        kind: kind.into(),
        done: true,
        items,
    }
}

fn trash_fn(p: &Path) -> Result<(), String> {
    // Refuse where the OS "trash" would really be a permanent delete (see fsops).
    let size = fs::metadata(p).map_err(|e| e.to_string())?.len();
    fsops::recycle_bin_accepts(p, size)?;
    trash::delete(p).map_err(|e| e.to_string())
}

/// Applies the cache size/age limits; evicted entries go to the OS trash.
fn enforce_cache(inner: &mut Inner) -> Vec<HistoryItem> {
    let max_bytes = (inner.settings.cache_max_gb * GIB) as u64;
    let ids = select_evictions(
        inner.cache.entries(),
        max_bytes,
        inner.settings.cache_max_days * DAY,
        now(),
    );
    if ids.is_empty() {
        return Vec::new();
    }
    match inner.cache.evict(&ids, &trash_fn) {
        Ok(res) => res
            .into_iter()
            .map(|(e, r)| HistoryItem {
                file: e.original.display().to_string(),
                size: e.size,
                status: if r.is_ok() { "evicted" } else { "failed" }.into(),
                detail: r.err().unwrap_or_else(|| {
                    "Límite de la caché: enviado a la papelera del sistema".into()
                }),
            })
            .collect(),
        Err(e) => vec![HistoryItem {
            file: String::new(),
            size: 0,
            status: "failed".into(),
            detail: format!("Caché de borrado: {e}"),
        }],
    }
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
            p.as_ref()
                .filter(|p| p.is_dir())
                .map(|p| (p.clone(), *label, *icon, *sel))
        })
        .enumerate()
        .map(|(id, (path, label, icon, default_selected))| {
            (
                Candidate {
                    id,
                    label: label.into(),
                    path: path.display().to_string(),
                    icon,
                    default_selected,
                },
                path,
            )
        })
        .collect()
}

fn report(inner: &Inner) -> CmdResult<&ScanReport> {
    inner
        .report
        .as_ref()
        .ok_or_else(|| "Todavía no hay resultados. Analiza tus carpetas.".to_string())
}

fn refresh_derived(inner: &mut Inner) {
    if let Some(r) = &inner.report {
        inner.similar = similar::find_similar(&r.files, &r.groups);
        inner.previews = organize::preview_moves(&r.files, &inner.known);
    }
}

#[derive(Serialize)]
struct Page<T> {
    items: Vec<T>,
    total: usize,
    page: usize,
    page_size: usize,
}

impl<T> Page<T> {
    fn map<U>(self, f: impl FnMut(T) -> U) -> Page<U> {
        Page {
            items: self.items.into_iter().map(f).collect(),
            total: self.total,
            page: self.page,
            page_size: self.page_size,
        }
    }
}

/// Callers pass references and clone only the returned page: a scan can hold millions of files.
fn paginate<T>(all: Vec<T>, page: usize) -> Page<T> {
    let total = all.len();
    let items = all
        .into_iter()
        .skip(page.saturating_mul(PAGE))
        .take(PAGE)
        .collect();
    Page {
        items,
        total,
        page,
        page_size: PAGE,
    }
}

#[tauri::command]
async fn get_candidates(state: State<'_, AppState>) -> CmdResult<Vec<Candidate>> {
    Ok(lock(&state)
        .candidates
        .iter()
        .map(|(c, _)| c.clone())
        .collect())
}

#[tauri::command]
async fn pick_folder(app: AppHandle, state: State<'_, AppState>) -> CmdResult<Option<Candidate>> {
    let Some(picked) = app
        .dialog()
        .file()
        .set_title("Añadir carpeta para analizar")
        .blocking_pick_folder()
    else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    if !path.is_dir() {
        return Err("La carpeta no está disponible.".into());
    }
    let mut inner = lock(&state);
    if let Some((c, _)) = inner
        .candidates
        .iter()
        .find(|(_, p)| is_within(p, &path) && is_within(&path, p))
    {
        return Ok(Some(c.clone()));
    }
    let label = path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    let c = Candidate {
        id: inner.candidates.len(),
        label,
        path: path.display().to_string(),
        icon: "folder",
        default_selected: true,
    };
    inner.candidates.push((c.clone(), path));
    Ok(Some(c))
}

#[tauri::command]
async fn start_scan(app: AppHandle, state: State<'_, AppState>, ids: Vec<usize>) -> CmdResult<()> {
    let cfg = {
        let mut inner = lock(&state);
        if inner.scanning {
            return Err("Ya hay un análisis en curso.".into());
        }
        if ids.is_empty() {
            return Err("Selecciona al menos una carpeta.".into());
        }
        let mut roots = Vec::new();
        for id in &ids {
            let (c, p) = inner.candidates.get(*id).ok_or("Carpeta no autorizada.")?;
            roots.push(Root::new(p.clone(), c.label.clone()));
        }
        inner.scanning = true;
        inner.selected = ids;
        inner.pending = None;
        ScanConfig {
            roots,
            downloads: inner.known.downloads.clone(),
            exclude: vec![inner.data_dir.clone()],
            threads: std::thread::available_parallelism().map_or(2, |n| n.get().clamp(2, 4)),
        }
    };
    state.cancel.store(false, Ordering::Relaxed);
    *state.progress.lock().unwrap_or_else(|e| e.into_inner()) = None;
    std::thread::spawn(move || {
        let st = app.state::<AppState>();
        let last = Mutex::new(Instant::now() - Duration::from_secs(1));
        let progress = |p: Progress| {
            let mut l = last.lock().unwrap_or_else(|e| e.into_inner());
            if l.elapsed() >= Duration::from_millis(100) || p.phase != Phase::Verifying {
                *l = Instant::now();
                *st.progress.lock().unwrap_or_else(|e| e.into_inner()) = Some(p.clone());
                let _ = app.emit("scan-progress", &p);
            }
        };
        // A panic must not leave `scanning` set forever (it would block every later scan).
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            scan::scan(&cfg, &st.cancel, &progress)
        }))
        .ok()
        .and_then(Result::ok);
        let mut inner = lock(&st);
        inner.scanning = false;
        let ok = result.is_some();
        if let Some(r) = result {
            let s = summary::summarize(&r, 0, now());
            let item = HistoryItem {
                file: format!("{} carpetas", r.roots.len()),
                size: s.analyzed_bytes,
                status: "done".into(),
                detail: format!("{} archivos · {} grupos verificados", s.files, s.groups),
            };
            let _ = append_history(&inner.data_dir, &record("scan", vec![item]));
            inner.report = Some(r);
            inner.pending = None; // file IDs in a plan belong to the report it was built from
            inner.stale = false;
            refresh_derived(&mut inner);
        }
        drop(inner);
        let _ = app.emit("scan-finished", ok);
    });
    Ok(())
}

#[tauri::command]
async fn cancel_scan(state: State<'_, AppState>) -> CmdResult<()> {
    state.cancel.store(true, Ordering::Relaxed);
    Ok(())
}

#[derive(Serialize)]
struct Status {
    scanning: bool,
    has_results: bool,
    stale: bool,
    watching: bool,
    progress: Option<Progress>,
    roots: Vec<Root>,
    selected: Vec<usize>,
}

#[tauri::command]
async fn get_status(state: State<'_, AppState>) -> CmdResult<Status> {
    let progress = state
        .progress
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let inner = lock(&state);
    Ok(Status {
        scanning: inner.scanning,
        has_results: inner.report.is_some(),
        stale: inner.stale,
        watching: inner.watcher.is_some(),
        progress,
        roots: inner
            .report
            .as_ref()
            .map(|r| r.roots.clone())
            .unwrap_or_default(),
        selected: inner.selected.clone(),
    })
}

#[derive(Serialize)]
struct Overview {
    summary: Summary,
    roots: Vec<Root>,
    downloads_root: Option<usize>,
    recommendations: Vec<Recommendation>,
}

#[tauri::command]
async fn get_overview(state: State<'_, AppState>) -> CmdResult<Overview> {
    let inner = lock(&state);
    let r = report(&inner)?;
    let summary = summary::summarize(r, inner.similar.len(), now());
    let recommendations =
        organize::recommendations(r, &summary, &inner.previews, inner.similar.len(), now());
    let downloads_root = inner.known.downloads.as_deref().and_then(|d| {
        r.roots
            .iter()
            .position(|root| is_within(&root.path, d) && is_within(d, &root.path))
    });
    Ok(Overview {
        summary,
        roots: r.roots.clone(),
        downloads_root,
        recommendations,
    })
}

#[derive(Serialize)]
struct Redundant {
    file: FileEntry,
    group: usize,
    keep: FileEntry,
    reason: KeepReason,
    copies: usize,
    locations: Vec<String>,
}

/// Redundant (non-kept) copies, optionally filtered by one bucket of the map.
#[tauri::command]
async fn list_redundant(
    state: State<'_, AppState>,
    dim: Option<String>,
    key: Option<String>,
) -> CmdResult<Vec<Redundant>> {
    let inner = lock(&state);
    let r = report(&inner)?;
    let t = now();
    let mut out = Vec::new();
    for g in &r.groups {
        let (keep, reason) = suggest_keeper(&r.files, &g.members);
        for &m in g.members.iter().filter(|&&m| m != keep) {
            let f = &r.files[m];
            let matches = match (dim.as_deref(), key.as_deref()) {
                (Some("folder"), Some(k)) => f.root.to_string() == k,
                (Some("type"), Some(k)) => type_key(f.category) == k,
                (Some("age"), Some(k)) => age_bucket(f.modified, t).0 == k,
                _ => true,
            };
            if matches {
                out.push(Redundant {
                    file: f.clone(),
                    group: g.id,
                    keep: r.files[keep].clone(),
                    reason,
                    copies: g.members.len(),
                    locations: g
                        .members
                        .iter()
                        .map(|&x| r.files[x].display.clone())
                        .collect(),
                });
            }
        }
    }
    out.sort_by(|a, b| {
        b.file
            .size
            .cmp(&a.file.size)
            .then(a.file.id.cmp(&b.file.id))
    });
    out.truncate(300);
    Ok(out)
}

#[derive(Serialize)]
struct FileRow {
    #[serde(flatten)]
    file: FileEntry,
    status: &'static str,
    group: Option<usize>,
}

#[tauri::command]
async fn list_files(
    state: State<'_, AppState>,
    query: String,
    category: Option<String>,
    page: usize,
) -> CmdResult<Page<FileRow>> {
    let inner = lock(&state);
    let r = report(&inner)?;
    let mut role: HashMap<FileId, (&'static str, usize)> = HashMap::new();
    for g in &r.groups {
        let (keep, _) = suggest_keeper(&r.files, &g.members);
        for &m in &g.members {
            role.insert(m, (if m == keep { "keep" } else { "duplicate" }, g.id));
        }
    }
    let similar: HashSet<FileId> = inner
        .similar
        .iter()
        .flat_map(|s| s.members.iter().copied())
        .collect();
    let q = query.trim().to_lowercase();
    let mut hits: Vec<&FileEntry> = r
        .files
        .iter()
        .filter(|f| !f.removed)
        .filter(|f| {
            q.is_empty()
                || f.name.to_lowercase().contains(&q)
                || f.display.to_lowercase().contains(&q)
        })
        .filter(|f| {
            category
                .as_deref()
                .is_none_or(|c| type_key(f.category) == c)
        })
        .collect();
    hits.sort_by(|a, b| b.size.cmp(&a.size).then(a.id.cmp(&b.id)));
    Ok(paginate(hits, page).map(|f| {
        let (status, group) = match role.get(&f.id) {
            Some((s, g)) => (*s, Some(*g)),
            None if similar.contains(&f.id) => ("similar", None),
            None => ("unique", None),
        };
        FileRow {
            file: f.clone(),
            status,
            group,
        }
    }))
}

#[derive(Serialize)]
struct GroupView {
    id: usize,
    size: u64,
    hash: String,
    wasted: u64,
    keep: FileId,
    reason: KeepReason,
    members: Vec<FileEntry>,
}

/// One page of verified groups; `focus` jumps to the page holding that group.
#[tauri::command]
async fn list_groups(
    state: State<'_, AppState>,
    root: Option<usize>,
    page: usize,
    focus: Option<usize>,
) -> CmdResult<Page<GroupView>> {
    let inner = lock(&state);
    let r = report(&inner)?;
    let groups: Vec<_> = r
        .groups
        .iter()
        .filter_map(|g| {
            let (keep, reason) = suggest_keeper(&r.files, &g.members);
            let in_root = root.is_none_or(|root| {
                g.members
                    .iter()
                    .any(|&m| m != keep && r.files[m].root == root)
            });
            in_root.then_some((g, keep, reason))
        })
        .collect();
    let page = focus
        .and_then(|id| groups.iter().position(|(g, ..)| g.id == id))
        .map_or(page, |i| i / PAGE);
    Ok(paginate(groups, page).map(|(g, keep, reason)| GroupView {
        id: g.id,
        size: g.size,
        hash: g.hash[..12].to_string(),
        wasted: g.size * (g.members.len() as u64 - 1),
        keep,
        reason,
        members: g.members.iter().map(|&m| r.files[m].clone()).collect(),
    }))
}

#[derive(Serialize)]
struct SimilarView {
    key: String,
    members: Vec<FileEntry>,
    context: Option<String>,
}

#[tauri::command]
async fn list_similar(state: State<'_, AppState>) -> CmdResult<Vec<SimilarView>> {
    let inner = lock(&state);
    let r = report(&inner)?;
    Ok(inner
        .similar
        .iter()
        .map(|s| SimilarView {
            key: s.key.clone(),
            members: s.members.iter().map(|&m| r.files[m].clone()).collect(),
            context: inner.contexts.get(&s.key).cloned(),
        })
        .collect())
}

#[tauri::command]
async fn save_context(state: State<'_, AppState>, key: String, choice: String) -> CmdResult<()> {
    // Keys are group names built by the backend; the cap bounds what a bad caller can store.
    if !["versions", "independent", "later"].contains(&choice.as_str()) || key.len() > 1024 {
        return Err("Contexto no válido.".into());
    }
    let mut inner = lock(&state);
    inner.contexts.insert(key, choice);
    write_json(&inner.data_dir.join("contexts.json"), &inner.contexts).map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct OrganizeView {
    recommendations: Vec<Recommendation>,
    moves: Vec<MovePreview>,
}

#[tauri::command]
async fn get_organize(state: State<'_, AppState>) -> CmdResult<OrganizeView> {
    let mut inner = lock(&state);
    refresh_derived(&mut inner); // destinations may have appeared since the scan
    let r = report(&inner)?;
    let s = summary::summarize(r, inner.similar.len(), now());
    Ok(OrganizeView {
        recommendations: organize::recommendations(
            r,
            &s,
            &inner.previews,
            inner.similar.len(),
            now(),
        ),
        moves: inner.previews.clone(),
    })
}

#[tauri::command]
async fn create_cleanup_plan(state: State<'_, AppState>, files: Vec<FileId>) -> CmdResult<Plan> {
    let mut inner = lock(&state);
    not_scanning(&inner)?;
    let plan = plan::cleanup_plan(report(&inner)?, &files, now()).map_err(|e| e.to_string())?;
    inner.pending = Some(plan.clone());
    Ok(plan)
}

#[tauri::command]
async fn create_organize_plan(state: State<'_, AppState>, files: Vec<FileId>) -> CmdResult<Plan> {
    let mut inner = lock(&state);
    not_scanning(&inner)?;
    refresh_derived(&mut inner);
    let plan = plan::organize_plan(report(&inner)?, &inner.previews, &files, now())
        .map_err(|e| e.to_string())?;
    inner.pending = Some(plan.clone());
    Ok(plan)
}

/// Plans name files by ID within one report: none are built while a new one is being made.
fn not_scanning(inner: &Inner) -> CmdResult<()> {
    if inner.scanning {
        Err("Espera a que termine el análisis.".into())
    } else {
        Ok(())
    }
}

fn item_of(r: &OpResult) -> HistoryItem {
    let (status, detail) = match &r.outcome {
        Outcome::Cached(_) => ("cached", "En la caché de borrado (restaurable)".to_string()),
        Outcome::Trashed => ("trashed", "En la papelera del sistema".to_string()),
        Outcome::Moved(to) => ("moved", to.clone()),
        Outcome::Blocked(m) => ("blocked", m.clone()),
        Outcome::Failed(m) => ("failed", m.clone()),
    };
    HistoryItem {
        file: r.display.clone(),
        size: r.size,
        status: status.into(),
        detail,
    }
}

/// Executes the pending plan once. The journal entry is written before any change.
#[tauri::command]
async fn execute_plan(state: State<'_, AppState>, plan_id: String) -> CmdResult<Vec<OpResult>> {
    let mut guard = lock(&state);
    let inner = &mut *guard;
    let Some(plan) = inner.pending.take_if(|p| p.id == plan_id) else {
        return Err("El plan no existe, ya se ejecutó o fue sustituido.".into());
    };
    let kind = match plan.ops.first().map(|o| &o.action) {
        Some(Action::Move { .. }) => "organize",
        _ => "cleanup",
    };
    let journal = HistoryRecord {
        id: plan.id.clone(),
        at: now(),
        kind: kind.into(),
        done: false,
        items: plan
            .ops
            .iter()
            .map(|o| HistoryItem {
                file: o.display.clone(),
                size: o.size,
                status: "pending".into(),
                detail: String::new(),
            })
            .collect(),
    };
    if let Err(e) = append_history(&inner.data_dir, &journal) {
        inner.pending = Some(plan);
        return Err(format!(
            "No se pudo escribir el historial; no se ha cambiado nada: {e}"
        ));
    }
    let Some(report) = inner.report.as_mut() else {
        return Err("Todavía no hay resultados.".into());
    };
    let cancel = AtomicBool::new(false);
    let results = plan::execute(
        plan,
        report,
        Exec {
            cache: &mut inner.cache,
            trash: &trash_fn,
            cancel: &cancel,
        },
        now(),
    );
    let mut items: Vec<HistoryItem> = results.iter().map(item_of).collect();
    items.extend(enforce_cache(inner));
    let _ = append_history(
        &inner.data_dir,
        &HistoryRecord {
            done: true,
            at: now(),
            items,
            ..journal
        },
    );
    refresh_derived(inner);
    Ok(results)
}

#[derive(Serialize)]
struct CacheRow {
    id: String,
    original: String,
    name: String,
    size: u64,
    deleted_at: i64,
    expires_at: i64,
}

#[derive(Serialize)]
struct CacheView {
    entries: Vec<CacheRow>,
    total_bytes: u64,
    max_bytes: u64,
    max_days: i64,
}

#[tauri::command]
async fn list_cache(state: State<'_, AppState>) -> CmdResult<CacheView> {
    let inner = lock(&state);
    let days = inner.settings.cache_max_days;
    let mut entries: Vec<CacheRow> = inner
        .cache
        .entries()
        .iter()
        .map(|e| CacheRow {
            id: e.id.clone(),
            original: e.original.display().to_string(),
            name: e.name.clone(),
            size: e.size,
            deleted_at: e.deleted_at,
            expires_at: e.deleted_at.saturating_add(days * DAY),
        })
        .collect();
    entries.sort_by_key(|a| std::cmp::Reverse(a.deleted_at));
    Ok(CacheView {
        entries,
        total_bytes: inner.cache.total_bytes(),
        max_bytes: (inner.settings.cache_max_gb * GIB) as u64,
        max_days: days,
    })
}

#[tauri::command]
async fn restore_cached(state: State<'_, AppState>, id: String) -> CmdResult<String> {
    let mut inner = lock(&state);
    let size = inner
        .cache
        .entries()
        .iter()
        .find(|e| e.id == id)
        .map_or(0, |e| e.size);
    let path = inner.cache.restore(&id).map_err(|e| match e.kind() {
        io::ErrorKind::AlreadyExists => {
            "Ya existe un archivo en la ruta original: no se sobrescribe.".to_string()
        }
        _ => format!("No se pudo restaurar: {e}"),
    })?;
    let shown = path.display().to_string();
    let item = HistoryItem {
        file: shown.clone(),
        size,
        status: "restored".into(),
        detail: "Restaurado a su ruta original".into(),
    };
    let _ = append_history(&inner.data_dir, &record("restore", vec![item]));
    inner.stale = inner.report.is_some();
    Ok(shown)
}

#[tauri::command]
async fn list_history(state: State<'_, AppState>) -> CmdResult<Vec<HistoryRecord>> {
    let data_dir = lock(&state).data_dir.clone();
    let text = fs::read_to_string(data_dir.join("history.jsonl")).unwrap_or_default();
    let mut by_id: HashMap<String, HistoryRecord> = HashMap::new();
    for rec in text
        .lines()
        .filter_map(|l| serde_json::from_str::<HistoryRecord>(l).ok())
    {
        by_id.insert(rec.id.clone(), rec); // later lines (completed) replace the journal entry
    }
    let mut out: Vec<HistoryRecord> = by_id.into_values().collect();
    out.sort_by_key(|a| std::cmp::Reverse(a.at));
    out.truncate(MAX_HISTORY);
    Ok(out)
}

#[tauri::command]
async fn get_settings(state: State<'_, AppState>) -> CmdResult<Settings> {
    Ok(lock(&state).settings.clone())
}

fn limits_ok(s: &Settings) -> bool {
    (0.5..=1000.0).contains(&s.cache_max_gb) && (1..=365).contains(&s.cache_max_days)
}

#[tauri::command]
async fn save_settings(state: State<'_, AppState>, settings: Settings) -> CmdResult<Settings> {
    if !limits_ok(&settings) {
        return Err("Límites no válidos: entre 0,5 y 1000 GB y entre 1 y 365 días.".into());
    }
    let mut inner = lock(&state);
    write_json(&inner.data_dir.join("settings.json"), &settings).map_err(|e| e.to_string())?;
    inner.settings = settings;
    let evicted = enforce_cache(&mut inner);
    if !evicted.is_empty() {
        let _ = append_history(&inner.data_dir, &record("evict", evicted));
    }
    Ok(inner.settings.clone())
}

#[tauri::command]
async fn set_watch(app: AppHandle, state: State<'_, AppState>, enabled: bool) -> CmdResult<()> {
    // Drop the old watcher without holding the lock: its thread may be waiting for it.
    let old = lock(&state).watcher.take();
    drop(old);
    if !enabled {
        return Ok(());
    }
    let roots: Vec<PathBuf> = {
        let inner = lock(&state);
        inner
            .report
            .as_ref()
            .map(|r| r.roots.iter().map(|x| x.path.clone()).collect())
            .unwrap_or_default()
    };
    if roots.is_empty() {
        return Err("Analiza primero las carpetas que quieres observar.".into());
    }
    let handle = app.clone();
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        let Ok(ev) = res else { return };
        let kind = match ev.kind {
            EventKind::Create(_) => "Nuevo",
            EventKind::Modify(ModifyKind::Name(_)) => "Movido o renombrado",
            EventKind::Modify(ModifyKind::Metadata(_)) => return,
            EventKind::Modify(_) => "Modificado",
            EventKind::Remove(_) => "Eliminado",
            _ => return,
        };
        let st = handle.state::<AppState>();
        let mut inner = lock(&st);
        let data_dir = inner.data_dir.clone();
        for p in ev.paths.iter().filter(|p| !is_within(p, &data_dir)) {
            inner.changes.push_front(Change {
                at: now(),
                kind,
                path: p.display().to_string(),
            });
        }
        inner.changes.truncate(MAX_CHANGES);
        inner.stale = true;
        drop(inner);
        let _ = handle.emit("watch-change", ());
    })
    .map_err(|e| e.to_string())?;
    for root in &roots {
        watcher
            .watch(root, RecursiveMode::Recursive)
            .map_err(|e| e.to_string())?;
    }
    // `replace` + drop after the guard is gone: a concurrent call may have installed one.
    let old = lock(&state).watcher.replace(watcher);
    drop(old);
    Ok(())
}

#[tauri::command]
async fn get_changes(state: State<'_, AppState>) -> CmdResult<Vec<Change>> {
    Ok(lock(&state).changes.iter().cloned().collect())
}

/// Opens the system file manager at a scanned file (resolved from its ID, never a UI path).
#[tauri::command]
async fn reveal(state: State<'_, AppState>, file: FileId) -> CmdResult<()> {
    let path = {
        let inner = lock(&state);
        let f = report(&inner)?
            .files
            .get(file)
            .filter(|f| !f.removed)
            .ok_or("El archivo ya no está disponible.")?;
        f.path.clone()
    };
    tauri_plugin_opener::reveal_item_in_dir(path).map_err(|e| e.to_string())
}

fn open_cache(dir: &Path) -> io::Result<DeletionCache> {
    DeletionCache::open(dir).or_else(|_| {
        // A damaged index is set aside (files stay in the folder) instead of blocking startup.
        let _ = fs::rename(
            dir.join("manifest.json"),
            dir.join(format!("manifest.damaged-{}.json", now())),
        );
        DeletionCache::open(dir)
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data_dir = app.path().app_local_data_dir()?;
            fs::create_dir_all(&data_dir)?;
            let known = KnownDirs::from_os();
            let mut inner = Inner {
                // A hand-edited or damaged file must not empty the cache at startup.
                settings: read_json(&data_dir.join("settings.json"))
                    .filter(limits_ok)
                    .unwrap_or_default(),
                contexts: read_json(&data_dir.join("contexts.json")).unwrap_or_default(),
                cache: open_cache(&data_dir.join("cache"))?,
                candidates: known_candidates(&known),
                known,
                report: None,
                similar: Vec::new(),
                previews: Vec::new(),
                pending: None,
                scanning: false,
                stale: false,
                selected: Vec::new(),
                watcher: None,
                changes: VecDeque::new(),
                data_dir,
            };
            let evicted = enforce_cache(&mut inner);
            if !evicted.is_empty() {
                let _ = append_history(&inner.data_dir, &record("evict", evicted));
            }
            app.manage(AppState {
                inner: Mutex::new(inner),
                cancel: AtomicBool::new(false),
                progress: Mutex::new(None),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_candidates,
            pick_folder,
            start_scan,
            cancel_scan,
            get_status,
            get_overview,
            list_redundant,
            list_files,
            list_groups,
            list_similar,
            save_context,
            get_organize,
            create_cleanup_plan,
            create_organize_plan,
            execute_plan,
            list_cache,
            restore_cached,
            list_history,
            get_settings,
            save_settings,
            set_watch,
            get_changes,
            reveal,
        ])
        .run(tauri::generate_context!())
        .expect("error while running FindMyFile");
}
