//! Durable operation journal (`history.jsonl`): one line per state change of one file.
//!
//! "pending" is written and flushed before a file is touched and the result afterwards,
//! so an interrupted run shows exactly which file was in flight. Reads stream the log
//! and keep one page in memory.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const PENDING: &str = "pending";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub file: String,
    pub size: u64,
    pub status: String,
    pub detail: String,
}

/// One batch (a plan, a restore, a scan) as shown to the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub id: String,
    pub at: i64,
    pub kind: String,
    pub done: bool,
    pub items: Vec<Item>,
}

/// State of operation number `seq` of batch `id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub id: String,
    pub at: i64,
    pub kind: String,
    pub seq: usize,
    pub item: Item,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Line {
    Event(Event),
    /// Whole batches, as written up to 0.3.0.
    Batch(Record),
}

#[derive(Debug, Default, Serialize)]
pub struct Log {
    /// Newest first.
    pub records: Vec<Record>,
    pub total: usize,
    /// Lines that could not be read; they are reported, never hidden.
    pub unreadable: usize,
}

/// Identifier that no other batch shares, even within one clock tick.
pub fn new_id(kind: &str) -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{kind}-{t:x}-{:x}-{n:x}", std::process::id())
}

/// Appends one event and flushes it to disk before returning.
pub fn append(path: &Path, event: &Event) -> io::Result<()> {
    let mut f = File::options()
        .create(true)
        .read(true)
        .append(true)
        .open(path)?;
    let mut line = serde_json::to_vec(event)?;
    line.push(b'\n');
    // A line cut short by a crash must not swallow this one.
    if f.seek(SeekFrom::End(0))? > 0 {
        f.seek(SeekFrom::End(-1))?;
        let mut last = [0];
        f.read_exact(&mut last)?;
        if last != *b"\n" {
            line.insert(0, b'\n');
        }
    }
    f.write_all(&line)?;
    f.sync_data()
}

/// Calls `f` with every line of the log: `None` when it cannot be parsed.
fn each(path: &Path, mut f: impl FnMut(Option<Line>)) -> io::Result<()> {
    let mut reader = match File::open(path) {
        Ok(f) => BufReader::new(f),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let mut line = Vec::new();
    while reader.read_until(b'\n', &mut line)? > 0 {
        if !line.trim_ascii().is_empty() {
            f(serde_json::from_slice(&line).ok());
        }
        line.clear();
    }
    Ok(())
}

/// Page `page` of the history, newest first.
pub fn read(path: &Path, page: usize, page_size: usize) -> io::Result<Log> {
    let keep = page.saturating_add(1).saturating_mul(page_size);
    let mut window: VecDeque<Record> = VecDeque::new();
    let (mut total, mut unreadable) = (0, 0);
    each(path, |line| {
        let new = match line {
            None => {
                unreadable += 1;
                return;
            }
            Some(Line::Event(e)) => match window.iter_mut().rev().find(|r| r.id == e.id) {
                Some(r) => {
                    match r.items.get_mut(e.seq) {
                        Some(item) => *item = e.item,
                        None => r.items.push(e.item),
                    }
                    return;
                }
                None => Record {
                    id: e.id,
                    at: e.at,
                    kind: e.kind,
                    done: false,
                    items: vec![e.item],
                },
            },
            // The old log wrote a batch twice (planned, then finished); two finished ones
            // with the same ID are different batches from the same second.
            Some(Line::Batch(b)) => {
                let planned = |r: &&mut Record| r.id == b.id && !r.done && b.done;
                match window.iter_mut().rev().find(planned) {
                    Some(r) => {
                        *r = b;
                        return;
                    }
                    None => b,
                }
            }
        };
        total += 1;
        window.push_back(new);
        if window.len() > keep {
            window.pop_front();
        }
    })?;
    let records = window
        .into_iter()
        .rev()
        .skip(page.saturating_mul(page_size))
        .take(page_size)
        .map(|mut r| {
            r.done = r.items.iter().all(|i| i.status != PENDING);
            r
        })
        .collect();
    Ok(Log {
        records,
        total,
        unreadable,
    })
}

/// Operations that were started and have no result: the app was closed or lost power.
pub fn interrupted(path: &Path) -> io::Result<Vec<Event>> {
    let mut open: BTreeMap<(String, usize), Event> = BTreeMap::new();
    each(path, |line| {
        if let Some(Line::Event(e)) = line {
            let key = (e.id.clone(), e.seq);
            if e.item.status == PENDING {
                open.insert(key, e);
            } else {
                open.remove(&key);
            }
        }
    })?;
    Ok(open.into_values().collect())
}
