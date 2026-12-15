//! Folder tracker: reports what changes inside the analyzed folders. It only listens.
//!
//! Notifications are grouped (one entry per path and burst) and a lost notification is
//! never silent: the caller is told, so it can mark the index as outdated.

use fmf_core::is_within;
use notify::event::ModifyKind;
use notify::{Config, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Changes kept for display, and the most a single batch can carry.
pub const MAX_CHANGES: usize = 300;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Change {
    pub at: i64,
    pub kind: &'static str,
    pub path: String,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Batch {
    /// Oldest first.
    pub changes: Vec<Change>,
    /// Why some changes may be missing.
    pub lost: Option<String>,
}

#[derive(Clone, Copy)]
pub struct Timing {
    /// A burst ends after this much silence...
    pub quiet: Duration,
    /// ...or after this long.
    pub longest: Duration,
    /// How often the folders are checked for having disappeared.
    pub check: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Timing {
            quiet: Duration::from_millis(300),
            longest: Duration::from_secs(2),
            check: Duration::from_secs(5),
        }
    }
}

/// Watching stops when this is dropped.
pub struct Observer {
    _watcher: RecommendedWatcher,
    pub roots: Vec<PathBuf>,
}

fn kind_of(ev: &EventKind) -> Option<&'static str> {
    Some(match ev {
        EventKind::Create(_) => "Nuevo",
        EventKind::Modify(ModifyKind::Name(_)) => "Movido o renombrado",
        EventKind::Modify(ModifyKind::Metadata(_)) => return None,
        EventKind::Modify(_) => "Modificado",
        EventKind::Remove(_) => "Eliminado",
        _ => return None,
    })
}

fn now() -> i64 {
    let t = SystemTime::now().duration_since(UNIX_EPOCH);
    t.map_or(0, |d| d.as_secs() as i64)
}

fn add(batch: &mut Batch, ev: notify::Event, exclude: &Path) {
    if ev.need_rescan() {
        batch.lost = Some("El sistema descartó avisos porque hubo demasiados cambios.".into());
    }
    let Some(kind) = kind_of(&ev.kind) else {
        return;
    };
    for p in ev.paths {
        // A folder is "modified" every time something inside it changes: that is noise.
        if is_within(&p, exclude) || (kind == "Modificado" && p.is_dir()) {
            continue;
        }
        let path = p.display().to_string();
        let full = batch.changes.len() >= MAX_CHANGES;
        match batch.changes.iter_mut().find(|c| c.path == path) {
            // A new file is also written to: it is still a new file.
            Some(c) if kind == "Modificado" && c.kind != "Eliminado" => c.at = now(),
            Some(c) => (c.kind, c.at) = (kind, now()),
            None if full => {
                batch.lost = Some("Hubo más cambios de los que se pueden mostrar.".into());
            }
            None => batch.changes.push(Change {
                at: now(),
                kind,
                path,
            }),
        }
    }
}

/// Watches `roots` (never through links) and calls `on` with every group of changes.
pub fn observe(
    roots: Vec<PathBuf>,
    exclude: PathBuf,
    timing: Timing,
    on: impl Fn(Batch) + Send + 'static,
) -> Result<Observer, String> {
    let (tx, rx) = mpsc::channel::<notify::Result<notify::Event>>();
    let config = Config::default().with_follow_symlinks(false);
    let mut watcher = RecommendedWatcher::new(tx, config).map_err(|e| e.to_string())?;
    for root in &roots {
        watcher
            .watch(root, RecursiveMode::Recursive)
            .map_err(|e| format!("No se puede observar {}: {e}", root.display()))?;
    }
    let mut present = roots.clone();
    std::thread::spawn(move || {
        loop {
            let mut batch = Batch::default();
            let take = |batch: &mut Batch, ev: notify::Result<notify::Event>| match ev {
                Ok(ev) => add(batch, ev, &exclude),
                Err(e) => batch.lost = Some(format!("El sistema dejó de avisar: {e}")),
            };
            match rx.recv_timeout(timing.check) {
                Ok(ev) => {
                    let start = Instant::now();
                    take(&mut batch, ev);
                    while start.elapsed() < timing.longest
                        && let Ok(ev) = rx.recv_timeout(timing.quiet)
                    {
                        take(&mut batch, ev);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            // On Windows the system stops notifying without any error when a watched
            // folder is deleted or its drive is removed.
            present.retain(|r| {
                let there = r.is_dir();
                if !there {
                    batch.lost = Some(format!("{} ya no está disponible.", r.display()));
                }
                there
            });
            if batch != Batch::default() {
                on(batch);
            }
        }
    });
    Ok(Observer {
        _watcher: watcher,
        roots,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const FAST: Timing = Timing {
        quiet: Duration::from_millis(80),
        longest: Duration::from_secs(2),
        check: Duration::from_millis(100),
    };

    fn start(roots: &[&Path], exclude: &Path) -> (Observer, mpsc::Receiver<Batch>) {
        let (tx, rx) = mpsc::channel();
        let roots = roots.iter().map(|p| p.to_path_buf()).collect();
        let on = move |b| drop(tx.send(b));
        (observe(roots, exclude.into(), FAST, on).unwrap(), rx)
    }

    fn names(b: &Batch) -> Vec<(&'static str, String)> {
        let name = |c: &Change| c.path.rsplit(['/', '\\']).next().unwrap().to_string();
        b.changes.iter().map(|c| (c.kind, name(c))).collect()
    }

    #[test]
    fn f08_a_burst_on_one_file_is_one_change() {
        let t = tempfile::tempdir().unwrap();
        let (_o, rx) = start(&[t.path()], Path::new("none"));
        for i in 0..20 {
            fs::write(t.path().join("a.txt"), vec![b'x'; i]).unwrap();
        }
        let b = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(names(&b), [("Nuevo", "a.txt".to_string())]);
        assert_eq!(b.lost, None);
    }

    #[test]
    fn f08_the_private_folder_of_the_app_is_not_reported() {
        let t = tempfile::tempdir().unwrap();
        let private = t.path().join("private");
        fs::create_dir(&private).unwrap();
        let (_o, rx) = start(&[t.path()], &private);
        fs::write(private.join("history.jsonl"), b"x").unwrap();
        fs::write(t.path().join("visible.txt"), b"x").unwrap();
        let b = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(names(&b), [("Nuevo", "visible.txt".to_string())]);
    }

    #[test]
    fn f08_a_folder_that_disappears_is_reported_as_lost() {
        let t = tempfile::tempdir().unwrap();
        let (a, b) = (t.path().join("a"), t.path().join("b"));
        fs::create_dir(&a).unwrap();
        fs::create_dir(&b).unwrap();
        let (_o, rx) = start(&[&a, &b], Path::new("none"));
        fs::remove_dir(&a).unwrap();
        let until = Instant::now() + Duration::from_secs(10);
        let lost = loop {
            let left = until.saturating_duration_since(Instant::now());
            if let Some(l) = rx.recv_timeout(left).unwrap().lost {
                break l;
            }
        };
        assert!(lost.contains("ya no está disponible"), "{lost}");
        // The other folder is still watched.
        fs::write(b.join("c.txt"), b"x").unwrap();
        while !rx
            .recv_timeout(Duration::from_secs(10))
            .unwrap()
            .changes
            .iter()
            .any(|c| c.path.ends_with("c.txt"))
        {}
    }

    #[test]
    fn f08_dropping_the_observer_ends_the_reports() {
        let t = tempfile::tempdir().unwrap();
        let (o, rx) = start(&[t.path()], Path::new("none"));
        drop(o);
        // A change from that very instant may still arrive; after it, the channel closes.
        fs::write(t.path().join("a.txt"), b"x").unwrap();
        let end = std::iter::from_fn(|| Some(rx.recv_timeout(Duration::from_secs(10))))
            .find_map(Result::err);
        assert_eq!(end, Some(RecvTimeoutError::Disconnected));
    }

    #[test]
    fn f08_more_changes_than_can_be_shown_are_not_silent() {
        let mut b = Batch::default();
        for i in 0..MAX_CHANGES + 1 {
            let ev = notify::Event::new(EventKind::Create(notify::event::CreateKind::File))
                .add_path(PathBuf::from(format!("file {i}")));
            add(&mut b, ev, Path::new("none"));
        }
        assert_eq!(b.changes.len(), MAX_CHANGES);
        assert!(b.lost.is_some());
    }
}
