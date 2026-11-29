//! `vi-runtime warm`: host pipelines made ahead of a run (`known_pipelines`), in
//! processes of their own: a compiler that crashes or hangs costs one pipeline.

use std::collections::HashSet;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use vi_hle::known_pipelines as known;

pub(crate) const DONE_FILE: &str = "warm-done-v2.txt";

/// Pipelines a process makes before another takes its place: the compiler's
/// and the translations' memory goes with it.
const AT_ONCE: usize = 40;
/// A pipeline that takes longer is taken for one the compiler hangs on.
const LONGEST: Duration = Duration::from_secs(180);

/// As the runs count one that takes long.
const SLOW_MS: f64 = 1000.0;

struct Progress {
    stage: &'static str,
    total: usize,
    last: Mutex<(usize, Instant)>,
}

impl Progress {
    fn start(stage: &'static str) -> Option<Self> {
        crate::preload_progress::enabled().then(|| {
            crate::preload_progress::emit(stage, 0, 0);
            Self {
                stage,
                total: 0,
                last: Mutex::new((0, Instant::now())),
            }
        })
    }

    fn set_total(&mut self, total: usize) {
        self.total = total;
        if total > 0 {
            crate::preload_progress::emit(self.stage, 0, total);
            self.last = Mutex::new((0, Instant::now()));
        }
    }

    fn report(&self, done: usize, finished: bool) {
        // Workers can report their counts out of order.
        let mut last = lock(&self.last);
        if done <= last.0
            || (!finished && done < self.total && last.1.elapsed() < Duration::from_millis(250))
        {
            return;
        }
        crate::preload_progress::emit(self.stage, done, self.total);
        *last = (done, Instant::now());
    }
}

fn folder() -> Result<PathBuf> {
    let cfg = vi_core::Config::load()?;
    Ok(cfg.cache_subdir("shaders")?.with_file_name("pipelines"))
}

fn optional_text(path: &Path) -> Result<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(error).with_context(|| format!("reading {}", path.display())),
    }
}

pub fn run(jobs: Option<usize>, limit: Option<usize>, again: bool, used: bool, these: Option<String>) -> Result<()> {
    let dir = folder()?;
    if let Some(these) = these {
        return make(&dir, &these);
    }
    let mut progress = Progress::start("pipelines");
    let began = Instant::now();
    // (A first preload on a PC no run has written pipelines down on yet: none known.)
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    vi_hle::known_pipelines::use_translations(dir.with_file_name("shaders"));
    // The driver keeps what is made here by program path: made by another copy of
    // this program, a pipeline is not made for this one.
    let fingerprint = {
        let program = std::env::current_exe().map(|p| p.to_string_lossy().to_lowercase()).unwrap_or_default();
        let mut h = blake3::Hasher::new();
        h.update(known::fingerprint().as_bytes());
        h.update(program.as_bytes());
        h.finalize().to_hex()[..16].to_owned()
    };
    // The old book also recorded refusals as successes. Keep its caches
    // available, but certify only genuinely successful results in this book.
    let done_file = dir.join(DONE_FILE);
    let keys = known::WarmCatalog::open(&dir).context("opening the pipeline catalog")?.keys();
    let listed = optional_text(&done_file)?;
    let mut done: HashSet<&str> = HashSet::new();
    for line in listed.lines() {
        if let Some((of, key)) = line.split_once(' ')
            && of == fingerprint
            && key.len() == 32
            && key.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            done.insert(key);
        }
    }
    let early = optional_text(&dir.join("early-pipelines.txt"))?;
    let early: HashSet<&str> = early.lines().collect();
    // Those earlier runs drew with first, the others in no order (by key).
    let mut all: Vec<usize> = (0..keys.len())
        .filter(|&n| {
            let key = keys[n].as_str();
            (again || !done.contains(key)) && (!used || early.contains(key))
        })
        .collect();
    all.sort_by_key(|&n| (!early.contains(keys[n].as_str()), &keys[n]));
    all.truncate(limit.unwrap_or(usize::MAX));
    if let Some(progress) = &mut progress {
        progress.set_total(all.len());
    }
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    let jobs = jobs.unwrap_or(cores * 2 / 3).max(1);
    println!(
        "{} pipelines known, {} made before ({fingerprint}); {} to make, {jobs} processes",
        keys.len(),
        done.len(),
        all.len()
    );
    let chunks: Vec<&[usize]> = all.chunks(AT_ONCE).collect();
    let next = AtomicUsize::new(0);
    let state = Mutex::new((Vec::<f64>::new(), 0usize, 0usize));
    let failure = Mutex::new(None);
    let done_out = Mutex::new(std::fs::OpenOptions::new().create(true).append(true).open(&done_file)?);
    // (Read back by the runs: these are made beside the others, not before.)
    let slow_out = Mutex::new(std::fs::OpenOptions::new().create(true).append(true).open(dir.join("slow-pipelines.txt"))?);
    std::thread::scope(|s| {
        for _ in 0..jobs.min(chunks.len()) {
            s.spawn(|| {
                while let Some(&chunk) = chunks.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if lock(&failure).is_some() {
                        return;
                    }
                    let mut rest = chunk;
                    while !rest.is_empty() {
                        let outcome = child(rest, |n, ms, there| {
                            if there {
                                if ms >= SLOW_MS {
                                    lock(&slow_out).write_all(format!("\n{} {ms:.0}\n", keys[n]).as_bytes())
                                        .context("recording a slow pipeline")?;
                                }
                                lock(&done_out).write_all(format!("\n{fingerprint} {}\n", keys[n]).as_bytes())
                                    .context("recording a warmed pipeline's result")?;
                            }
                            let mut state = lock(&state);
                            state.0.push(ms);
                            state.1 += usize::from(!there);
                            let count = state.0.len();
                            if count % 1000 == 0 {
                                println!("{count} of {}, {:.0} s", all.len(), began.elapsed().as_secs_f64());
                            }
                            let processed = count + state.2;
                            drop(state);
                            if let Some(progress) = &progress {
                                progress.report(processed, false);
                            }
                            Ok(())
                        });
                        let (made, ended) = match outcome {
                            Ok(outcome) => outcome,
                            Err(error) => {
                                lock(&failure).get_or_insert(error);
                                return;
                            }
                        };
                        rest = &rest[made.min(rest.len())..];
                        match (ended, rest.split_first()) {
                            (Some(why), Some((&n, after))) => {
                                // The one it was at.
                                println!("pipeline {n} {}: {why}", keys[n]);
                                let mut state = lock(&state);
                                state.2 += 1;
                                let processed = state.0.len() + state.2;
                                drop(state);
                                if let Some(progress) = &progress {
                                    progress.report(processed, false);
                                }
                                rest = after;
                            }
                            _ => break,
                        }
                    }
                }
            });
        }
    });
    lock(&slow_out).sync_data().context("saving slow pipelines")?;
    lock(&done_out).sync_data().context("saving progress of warmed pipelines")?;
    if let Some(error) = failure.into_inner().unwrap_or_else(|e| e.into_inner()) {
        return Err(error);
    }
    let (mut times, refused, crashed) = state.into_inner().unwrap_or_else(|e| e.into_inner());
    if let Some(progress) = &progress {
        progress.report(times.len() + crashed, true);
    }
    times.sort_by(f64::total_cmp);
    let at = |q: f64| times.get((times.len() as f64 * q) as usize).copied().unwrap_or(0.0);
    println!(
        "{} made in {:.0} s ({refused} have no host pipeline, {crashed} ended their process); ms each: median {:.1}, p90 {:.1}, p99 {:.1}, most {:.0}, sum {:.0} s",
        times.len() - refused,
        began.elapsed().as_secs_f64(),
        at(0.5),
        at(0.9),
        at(0.99),
        times.last().copied().unwrap_or(0.0),
        times.iter().sum::<f64>() / 1e3
    );
    anyhow::ensure!(crashed == 0, "{crashed} pipeline warm-up attempts were interrupted and can be retried");
    Ok(())
}

/// `vi-runtime preload`'s last step: the pipelines a run makes while it loads
/// (the early list) and those that take a second or more, made again in this
/// process and stored in the host pipeline library the runs load at their
/// start. `run` made them in processes of their own first, so the driver has
/// them and they come quickly; those that ended a process are left out. Not
/// all the known ones: one process holding the compiler's memory for 88,000
/// pipelines is what `AT_ONCE` keeps `run` from.
pub fn into_library(jobs: Option<usize>) -> Result<()> {
    let mut progress = Progress::start("library");
    let dir = folder()?;
    let cfg = vi_core::Config::load()?;
    known::use_library(cfg.cache_subdir("shaders")?);
    let catalog = known::WarmCatalog::open(&dir).context("opening the pipeline catalog for the library")?;
    let keys = catalog.keys();
    let (early, slow) = (optional_text(&dir.join("early-pipelines.txt"))?, optional_text(&dir.join("slow-pipelines.txt"))?);
    let early: HashSet<&str> = early.lines().collect();
    let slow: HashSet<&str> = slow.lines().filter_map(|l| l.split(' ').next()).filter(|k| !k.is_empty()).collect();
    let mut all: Vec<usize> = (0..keys.len())
        .filter(|&n| {
            let key = keys[n].as_str();
            early.contains(key) || slow.contains(key)
        })
        .collect();
    all.sort_by_key(|&n| (!early.contains(keys[n].as_str()), &keys[n]));
    if let Some(progress) = &mut progress {
        progress.set_total(all.len());
    }
    let threads = jobs.unwrap_or_else(|| std::thread::available_parallelism().map_or(4, |n| n.get()) * 2 / 3).max(1);
    println!("into the pipeline library: {} pipelines (loading and slow ones), {threads} threads", all.len());
    let began = Instant::now();
    let (count, made) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let failure = Mutex::new(None);
    std::thread::scope(|s| {
        for t in 0..threads {
            let these: Vec<usize> = all.iter().copied().skip(t).step_by(threads).collect();
            let (count, made, total, catalog, progress, failure) = (&count, &made, all.len(), &catalog, &progress, &failure);
            s.spawn(move || {
                let result = catalog.make(&these, |_, came| {
                    let Some((_, there)) = came else { return };
                    made.fetch_add(usize::from(there), Ordering::Relaxed);
                    let n = count.fetch_add(1, Ordering::Relaxed) + 1;
                    if n.is_multiple_of(500) {
                        println!("{n} of {total} in the library, {:.0} s", began.elapsed().as_secs_f64());
                    }
                    // Keep the library stage open until it is saved.
                    if n < total
                        && let Some(progress) = progress
                    {
                        progress.report(n, false);
                    }
                });
                if let Err(error) = result {
                    lock(failure).get_or_insert(error);
                }
            });
        }
    });
    if let Some(error) = failure.into_inner().unwrap_or_else(|e| e.into_inner()) {
        return Err(error).context("building the host pipeline library");
    }
    anyhow::ensure!(count.load(Ordering::Relaxed) == all.len(), "the host pipeline library did not process every selected pipeline");
    if made.load(Ordering::Relaxed) != 0 {
        known::keep_library().context("saving the host pipeline library")?;
    }
    if let Some(progress) = &progress {
        progress.report(count.load(Ordering::Relaxed), true);
    }
    println!(
        "{} of {} in the pipeline library in {:.0} s",
        made.load(Ordering::Relaxed),
        all.len(),
        began.elapsed().as_secs_f64()
    );
    Ok(())
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Has a process make `these`; how many it made, and how it ended if not well.
fn child(
    these: &[usize],
    mut each: impl FnMut(usize, f64, bool) -> Result<()>,
) -> Result<(usize, Option<String>)> {
    let list: Vec<String> = these.iter().map(usize::to_string).collect();
    let mut process = std::env::current_exe()
        .and_then(|exe| {
            use std::os::windows::process::CommandExt;
            const IDLE_PRIORITY_CLASS: u32 = 0x40;
            Command::new(exe)
                .args(["warm", "--these", &list.join(",")])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::inherit())
                .creation_flags(IDLE_PRIORITY_CLASS)
                .spawn()
        })
        .context("starting the pipeline warm-up child")?;
    let Some(out) = process.stdout.take() else {
        let _ = process.kill();
        let _ = process.wait();
        anyhow::bail!("the pipeline warm-up child has no result pipe");
    };
    let process = Mutex::new(process);
    let (heard, over) = (Mutex::new(Instant::now()), AtomicBool::new(false));
    let hung = AtomicBool::new(false);
    let mut made = 0;
    let mut current = None;
    let reports = std::thread::scope(|s| {
        s.spawn(|| {
            while !over.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(500));
                if lock(&heard).elapsed() > LONGEST {
                    hung.store(true, Ordering::Relaxed);
                    let _ = lock(&process).kill();
                    return;
                }
            }
        });
        let reports = (|| -> Result<()> {
            for line in BufReader::new(out).lines() {
                let line = line.context("reading the pipeline warm-up results")?;
                *lock(&heard) = Instant::now();
                let expected = these.get(made).copied();
                if let Some(at) = line.strip_prefix("at ") {
                    let n = at.parse::<usize>().context("reading the active warm pipeline index")?;
                    anyhow::ensure!(Some(n) == expected, "unexpected active warm pipeline {n}");
                    current = Some(n);
                }
                if let Some((n, ms, there)) = made_record(&line, expected)? {
                    anyhow::ensure!(current == Some(n), "warm-up child reported a result without starting pipeline {n}");
                    each(n, ms, there)?;
                    made += 1;
                    current = None;
                }
            }
            Ok(())
        })();
        over.store(true, Ordering::Relaxed);
        if reports.is_err() {
            let _ = lock(&process).kill();
        }
        reports
    });
    let status = lock(&process).wait();
    reports?;
    let status = status.context("waiting for the pipeline warm-up child")?;
    if status.success() {
        anyhow::ensure!(
            made == these.len(),
            "warm-up child reported {made} of {} results",
            these.len()
        );
        return Ok((made, None));
    }
    let why = if hung.load(Ordering::Relaxed) {
        format!("hung for {} s", LONGEST.as_secs())
    } else {
        status.to_string()
    };
    anyhow::ensure!(current.is_some(), "pipeline warm-up stopped between results ({why})");
    Ok((made, Some(why)))
}

fn made_record(line: &str, expected: Option<usize>) -> Result<Option<(usize, f64, bool)>> {
    let mut words = line.split_ascii_whitespace();
    if words.next() != Some("made") {
        return Ok(None);
    }
    let n: usize = words.next().context("missing warm pipeline index")?.parse()?;
    let ms: f64 = words.next().context("missing warm pipeline time")?.parse()?;
    let there = match words.next() {
        Some("1") => true,
        Some("0") => false,
        _ => anyhow::bail!("missing or invalid warm pipeline result"),
    };
    anyhow::ensure!(Some(n) == expected, "out-of-order warm pipeline result {n}");
    anyhow::ensure!(
        ms.is_finite() && ms >= 0.0 && words.next().is_none(),
        "invalid warm pipeline record"
    );
    Ok(Some((n, ms, there)))
}

/// What such a process does.
fn make(dir: &Path, these: &str) -> Result<()> {
    let these: Vec<usize> = these.split(',').map(|n| n.parse().context("--these")).collect::<Result<_>>()?;
    let cfg = vi_core::Config::load()?;
    vi_hle::known_pipelines::use_translations(cfg.cache_subdir("shaders")?);
    let mut out = std::io::stdout();
    known::make(dir, &these, |n, came| {
        let told = match came {
            None => writeln!(out, "at {n}"),
            Some((ms, there)) => writeln!(out, "made {n} {ms:.2} {}", u8::from(there)),
        };
        if told.and_then(|()| out.flush()).is_err() {
            // Whoever asked is gone.
            std::process::exit(1);
        }
    }).context("warming pipelines from the recorded catalog")?;
    // Without what a run's end does (nothing to save, the host's threads).
    let _ = out.flush();
    std::process::exit(0)
}

#[cfg(test)]
mod tests {
    use super::made_record;

    #[test]
    fn warm_child_records_keep_refusals_and_check_the_requested_index() {
        assert_eq!(made_record("at 4", Some(4)).unwrap(), None);
        assert_eq!(made_record("made 4 1.50 0", Some(4)).unwrap(), Some((4, 1.5, false)));
        assert_eq!(made_record("made 4 1.50 1", Some(4)).unwrap(), Some((4, 1.5, true)));
        assert!(made_record("made 4 1.50 1", Some(5)).is_err());
        assert!(made_record("made 4 1.50 1", None).is_err());
        assert!(made_record("made 4 1.50", Some(4)).is_err());
        assert!(made_record("made 4 1.50 2", Some(4)).is_err());
    }
}
