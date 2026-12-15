//! Tauri adapter: typed commands and events over [`session::Session`].
//!
//! Every decision about user files is made in `fmf-core`. The UI only sends opaque IDs;
//! paths are resolved in Rust.

mod icons;
mod session;
mod tracker;

use fmf_core::FileId;
use fmf_core::explore::Exploration;
use fmf_core::history::Log;
use fmf_core::organize::KnownDirs;
use fmf_core::plan::Plan;
use fmf_core::scan::Skipped;
use session::{
    CacheView, Candidate, Execution, FileRow, GroupRow, GroupView, OrganizeView, Overview, Page,
    Place, Res, Restored, ScanEnd, Session, Settings, SimilarPage, Status,
};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

/// Runs slow work (reading, hashing or moving files) away from the threads that answer
/// the interface.
async fn heavy<T: Send + 'static>(
    app: AppHandle,
    work: impl FnOnce(&Session) -> Res<T> + Send + 'static,
) -> Res<T> {
    tauri::async_runtime::spawn_blocking(move || work(&app.state::<Session>()))
        .await
        .map_err(|_| "Error interno: la operación se detuvo.".to_string())?
}

#[tauri::command]
async fn get_candidates(s: State<'_, Session>) -> Res<Vec<Candidate>> {
    Ok(s.candidates())
}

#[tauri::command]
async fn pick_folder(app: AppHandle) -> Res<Option<Candidate>> {
    let dialog = app.dialog().clone();
    heavy(app, move |s| {
        let title = "Añadir carpeta para analizar";
        let Some(picked) = dialog.file().set_title(title).blocking_pick_folder() else {
            return Ok(None);
        };
        let path = picked.into_path().map_err(|e| e.to_string())?;
        s.add_candidate(path).map(Some)
    })
    .await
}

#[tauri::command]
async fn start_scan(app: AppHandle, s: State<'_, Session>, ids: Vec<usize>) -> Res<()> {
    let cfg = s.prepare_scan(ids)?;
    std::thread::spawn(move || {
        let s = app.state::<Session>();
        let end = s.run_scan(cfg, |p| drop(app.emit("scan-progress", p)));
        if end == ScanEnd::Done {
            s.follow_results(on_changes(&app));
        }
        let _ = app.emit("scan-finished", end);
    });
    Ok(())
}

#[tauri::command]
async fn cancel(s: State<'_, Session>) -> Res<()> {
    s.cancel();
    Ok(())
}

#[tauri::command]
async fn get_status(s: State<'_, Session>) -> Res<Status> {
    Ok(s.status())
}

#[tauri::command]
async fn get_overview(s: State<'_, Session>) -> Res<Overview> {
    s.overview()
}

#[tauri::command]
async fn explore_bucket(s: State<'_, Session>, dim: String, key: String) -> Res<Exploration> {
    s.explore(&dim, &key)
}

#[tauri::command]
async fn list_skipped(s: State<'_, Session>, page: usize) -> Res<Page<Skipped>> {
    s.skipped(page)
}

#[tauri::command]
async fn list_files(
    s: State<'_, Session>,
    query: String,
    category: Option<String>,
    root: Option<usize>,
    page: usize,
) -> Res<Page<FileRow>> {
    s.files(&query, category.as_deref(), root, page)
}

#[tauri::command]
async fn list_groups(
    s: State<'_, Session>,
    bucket: Option<(String, String)>,
    page: usize,
    focus: Option<usize>,
) -> Res<Page<GroupRow>> {
    s.groups(bucket, page, focus)
}

#[tauri::command]
async fn get_group(s: State<'_, Session>, id: usize, page: usize) -> Res<GroupView> {
    s.group(id, page)
}

#[tauri::command]
async fn suggested_copies(s: State<'_, Session>, group: usize) -> Res<Vec<FileId>> {
    s.suggested(group)
}

#[tauri::command]
async fn choose_keeper(s: State<'_, Session>, group: usize, file: FileId) -> Res<()> {
    s.choose_keeper(group, file)
}

#[tauri::command]
async fn get_similar(
    s: State<'_, Session>,
    index: usize,
    file: Option<FileId>,
    hidden: bool,
) -> Res<SimilarPage> {
    s.similar(index, file, hidden)
}

#[tauri::command]
async fn save_context(s: State<'_, Session>, key: String, choice: String) -> Res<()> {
    s.save_context(key, choice)
}

#[tauri::command]
async fn get_organize(app: AppHandle, page: usize) -> Res<OrganizeView> {
    heavy(app, move |s| s.organize(page)).await
}

#[tauri::command]
async fn create_cleanup_plan(app: AppHandle, files: Vec<FileId>) -> Res<Plan> {
    heavy(app, move |s| s.cleanup_plan(&files)).await
}

#[tauri::command]
async fn create_organize_plan(app: AppHandle, files: Vec<FileId>) -> Res<Plan> {
    heavy(app, move |s| s.organize_plan(&files)).await
}

#[tauri::command]
async fn execute_plan(app: AppHandle, plan_id: String) -> Res<Execution> {
    heavy(app, move |s| s.execute(&plan_id)).await
}

#[tauri::command]
async fn list_cache(app: AppHandle, page: usize) -> Res<CacheView> {
    heavy(app, move |s| s.cache_view(page)).await
}

#[tauri::command]
async fn restore_cached(app: AppHandle, id: String) -> Res<Restored> {
    heavy(app, move |s| s.restore(&id)).await
}

#[tauri::command]
async fn list_history(app: AppHandle, page: usize) -> Res<Log> {
    heavy(app, move |s| s.history_page(page)).await
}

#[tauri::command]
async fn get_settings(s: State<'_, Session>) -> Res<Settings> {
    Ok(s.settings())
}

#[tauri::command]
async fn save_limits(s: State<'_, Session>, max_gb: f64, max_days: i64) -> Res<Settings> {
    s.save_limits(max_gb, max_days)
}

#[tauri::command]
async fn set_identity(app: AppHandle, s: State<'_, Session>, id: String) -> Res<()> {
    let saved = s.set_identity(&id);
    show_icon(&app, &id);
    saved
}

fn show_icon(app: &AppHandle, id: &str) {
    if let Some(window) = app.get_webview_window("main") {
        icons::apply(&window, id);
    }
}

fn on_changes(app: &AppHandle) -> impl Fn(tracker::Batch) + Send + 'static {
    let app = app.clone();
    move |batch| {
        app.state::<Session>().record(batch);
        let _ = app.emit("watch-change", ());
    }
}

#[tauri::command]
async fn set_watch(app: AppHandle, enabled: bool) -> Res<()> {
    let on = on_changes(&app);
    let state_changed = app.clone();
    let done = heavy(app, move |s| s.watch(enabled, on)).await;
    let _ = state_changed.emit("watch-change", ());
    done
}

#[tauri::command]
async fn get_changes(s: State<'_, Session>) -> Res<Vec<tracker::Change>> {
    Ok(s.changes())
}

/// Opens the system file manager at a place resolved in Rust.
#[tauri::command]
async fn reveal(s: State<'_, Session>, place: Place) -> Res<()> {
    tauri_plugin_opener::reveal_item_in_dir(s.locate(&place)?).map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data_dir = app.path().app_local_data_dir()?;
            let writes = cfg!(feature = "writes");
            let session = Session::open(data_dir, KnownDirs::from_os(), writes)?;
            show_icon(app.handle(), &session.settings().identity);
            app.manage(session);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_candidates,
            pick_folder,
            start_scan,
            cancel,
            get_status,
            get_overview,
            explore_bucket,
            list_skipped,
            list_files,
            list_groups,
            get_group,
            suggested_copies,
            choose_keeper,
            get_similar,
            save_context,
            get_organize,
            create_cleanup_plan,
            create_organize_plan,
            execute_plan,
            list_cache,
            restore_cached,
            list_history,
            get_settings,
            save_limits,
            set_identity,
            set_watch,
            get_changes,
            reveal,
        ])
        .run(tauri::generate_context!())
        .expect("error while running FindMyFile");
}
