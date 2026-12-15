//! Scan benchmark on a synthetic tree in a temporary folder (never on real data).
//!
//! `cargo run --release -p fmf-core --example bench -- [files] [big_mib]`
//! Creates `files` small files (1 in 10 duplicated) plus 20 large files of
//! `big_mib` MiB (half duplicated), then times one full scan.

use fmf_core::scan::{Root, ScanConfig, scan};
use std::fs;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let files: usize = args.next().and_then(|a| a.parse().ok()).unwrap_or(20_000);
    let big_mib: usize = args.next().and_then(|a| a.parse().ok()).unwrap_or(64);
    let dir = tempfile::tempdir()?;
    let t = Instant::now();
    let mut bytes = 0u64;
    for i in 0..files {
        let sub = dir.path().join(format!("d{:03}", i % 200));
        fs::create_dir_all(&sub)?;
        // Every 10th file repeats the content of the previous one.
        let seed = if i % 10 == 9 { i - 1 } else { i };
        let body = format!("file {seed} ").repeat(64 + seed % 512);
        bytes += body.len() as u64;
        fs::write(sub.join(format!("f{i}.txt")), body)?;
    }
    for i in 0..20 {
        let seed = if i % 2 == 1 { i - 1 } else { i };
        let block: Vec<u8> = (0..1024 * 1024)
            .map(|b| ((b * 31 + seed * 7) % 251) as u8)
            .collect();
        let body = block.repeat(big_mib);
        bytes += body.len() as u64;
        fs::write(dir.path().join(format!("big{i}.bin")), body)?;
    }
    println!(
        "setup: {} files, {:.1} MiB in {:.2?}",
        files + 20,
        bytes as f64 / 1048576.0,
        t.elapsed()
    );

    let threads = std::thread::available_parallelism().map_or(2, |n| n.get().clamp(2, 4));
    let cfg = ScanConfig {
        roots: vec![Root::new(dir.path().to_path_buf(), "bench")],
        downloads: None,
        exclude: vec![],
        threads,
    };
    let t = Instant::now();
    let r = scan(&cfg, &AtomicBool::new(false), &|_| {}).expect("not cancelled");
    let secs = t.elapsed().as_secs_f64();
    let copies: usize = r.groups.iter().map(|g| g.members.len() - 1).sum();
    println!(
        "scan: {} files, {} groups, {} redundant copies in {:.2} s ({:.0} files/s, {:.0} MiB/s of data analyzed, {threads} threads)",
        r.files.len(),
        r.groups.len(),
        copies,
        secs,
        r.files.len() as f64 / secs,
        bytes as f64 / 1048576.0 / secs
    );
    Ok(())
}
