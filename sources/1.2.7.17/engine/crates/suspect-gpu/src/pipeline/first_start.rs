//! The first start with an empty cache, in two steps. Off unless `SUSPECT_FIRST_START=steps`: whether the second one
//! gets done beside the game on a PC with little memory was not measured yet ([`IN_STEPS`]).
//!
//! The full prewarm tier holds the title until every pipeline it created is
//! made, some 60,000 at its menu and some 23,000 more once the start is
//! pressed, of which a place in the world draws with a few thousand. On a
//! first start the same pipelines are all made, in another order: the
//! essential ones (compute, culling, shadow bakes, and those that the cache
//! or the build's seed list knows a draw used) while the title is held, step
//! 1; the rest beside the title while it is played (`make::deferred_drain`),
//! or by a preload run, step 2.
//!
//! [`MARK`] in the pipelines' folder says that step 2 is not over. Without
//! it the next start would find the whole list, some 83,000 pipelines, and
//! hold the title for the ones the first start left. It is written only in a
//! folder with no list of creations: a player who already has a cache never
//! gets one, and nothing changes for them. The mark also says whether a
//! world was entered, because the title creates its second batch only then;
//! until it has, an empty queue does not mean that nothing is left.
//!
//! A preload run makes every pipeline that is listed whatever the mark says.
//! In one step the title is held for everything, as always. A run in one step,
//! or with another prewarm tier, takes a mark it finds out: nothing would
//! later.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

const MARK: &str = "first-start.txt";
/// Written in the mark once a world was entered.
const WORLD: &str = "world";
const ABOUT: &str = "The first start left pipelines to be made while the game is played. Goes by itself.\n";

/// Whether a first start goes in two steps when `SUSPECT_FIRST_START` does not say. Not before a run on 16 GB of memory
/// shows that the second step gets done while the game is played: it waits below 3 GB of free commit or 1.5 GB of free
/// memory (`make::Headroom`), and what it does not make before a place needs it is compiled in play, as a stutter.
const IN_STEPS: bool = false;

#[derive(Debug)]
pub(super) struct FirstStart {
    mark: PathBuf,
    /// Whether the title created its second batch, in this run or in an earlier one.
    world: AtomicBool,
    over: AtomicBool,
}

impl FirstStart {
    /// The first start `dir` is in, if any: one an earlier run began, or the one that begins now, because the title's
    /// creations were never listed there.
    fn of(dir: &Path) -> Option<Self> {
        let mark = dir.join(MARK);
        let world = match std::fs::read_to_string(&mark) {
            Ok(text) => text.lines().any(|line| line.trim() == WORLD),
            Err(_) if super::created::listed_in(dir) => return None,
            Err(_) => {
                let written = std::fs::create_dir_all(dir).and_then(|()| std::fs::write(&mark, ABOUT));
                if let Err(error) = written {
                    // The next start then holds the title for the whole list, as it always did.
                    tracing::warn!(%error, "pipelines: the first start's mark is not written");
                }
                false
            }
        };
        Some(Self { mark, world: AtomicBool::new(world), over: AtomicBool::new(false) })
    }

    /// A run that is not in steps leaves no mark behind: only one that is takes it out again, and until then the
    /// launcher says that the first start is not complete.
    fn take_out(dir: &Path) {
        match std::fs::remove_file(dir.join(MARK)) {
            Ok(()) => tracing::info!("pipelines: the first start's mark is taken out, this start is not in steps"),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => tracing::warn!(%error, "pipelines: the first start's mark stays"),
        }
    }

    pub(super) fn world_entered(&self) {
        if !self.world.swap(true, Ordering::Relaxed) && !self.over.load(Ordering::Relaxed) {
            let _ = std::fs::write(&self.mark, format!("{ABOUT}{WORLD}\n"));
        }
    }

    /// Nothing is left to make: from the next start on this is a cache like any other. Not before a world was entered.
    pub(super) fn nothing_left(&self) -> bool {
        if !self.world.load(Ordering::Relaxed) || self.over.swap(true, Ordering::Relaxed) {
            return false;
        }
        match std::fs::remove_file(&self.mark) {
            Ok(()) => tracing::info!("pipelines: the first start's second step is over, every listed pipeline was made"),
            Err(error) => tracing::warn!(%error, "pipelines: the first start's mark stays"),
        }
        true
    }

    pub(super) fn is_over(&self) -> bool {
        self.over.load(Ordering::Relaxed)
    }
}

fn parse_in_steps(value: Option<&str>) -> bool {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("full" | "0" | "off" | "false" | "no") => false,
        Some("steps" | "1" | "on" | "true" | "yes") => true,
        _ => IN_STEPS,
    }
}

/// The first start this run is in. Asked first when the title creates its first pipeline, before any list is saved.
/// `asked_all`: the prewarm tier that was asked for is the full one, and what it would leave out is made in the
/// background. With another tier the player already has a short start, chosen by themselves.
pub(super) fn begin(asked_all: impl FnOnce() -> bool) -> Option<&'static FirstStart> {
    STATE
        .get_or_init(|| {
            let on = parse_in_steps(std::env::var("SUSPECT_FIRST_START").ok().as_deref());
            let steps = on && asked_all();
            let first = super::blobs::dir().and_then(|dir| {
                if !steps {
                    FirstStart::take_out(dir);
                }
                steps.then(|| FirstStart::of(dir)).flatten()
            });
            tracing::info!(
                on,
                first_start = first.is_some(),
                world_entered = first.as_ref().is_some_and(|f| f.world.load(Ordering::Relaxed)),
                "pipelines: whether a first start makes the essential ones before play and the rest beside it \
                 (SUSPECT_FIRST_START=steps) or all of them before play (full)"
            );
            first
        })
        .as_ref()
}

static STATE: OnceLock<Option<FirstStart>> = OnceLock::new();

/// The first start this run is in, once [`begin`] has looked.
pub(super) fn current() -> Option<&'static FirstStart> {
    STATE.get()?.as_ref()
}

#[cfg(test)]
mod tests {
    use super::super::created::FILE as LIST;
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("suspect-first-start-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn mark(&self) -> Option<String> {
            std::fs::read_to_string(self.0.join(MARK)).ok()
        }

        /// A list of creations as a run leaves it: its tag and something behind it.
        fn list(&self) -> Vec<u8> {
            std::fs::write(self.0.join(LIST), b"VICPSOS1 and records").unwrap();
            std::fs::read(self.0.join(LIST)).unwrap()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn an_empty_folder_is_a_first_start_until_a_world_was_entered_and_nothing_is_left() {
        let dir = Folder::new("steps");
        let first = FirstStart::of(&dir.0).expect("nothing was ever listed here");
        assert_eq!(dir.mark().as_deref(), Some(ABOUT));
        assert!(!first.nothing_left(), "the title has not created its second batch");
        assert!(dir.mark().is_some());

        // The next start, after one that only reached the menu and saved its list.
        dir.list();
        let second = FirstStart::of(&dir.0).expect("the first start is not over");
        assert!(!second.nothing_left());
        second.world_entered();
        drop(second);

        let third = FirstStart::of(&dir.0).expect("the rest was not made yet");
        assert!(!third.is_over());
        assert!(third.nothing_left(), "a world was entered in the run before");
        assert!(third.is_over() && !third.nothing_left(), "said once");
        assert_eq!(dir.mark(), None);
        third.world_entered();
        assert_eq!(dir.mark(), None, "a world entered later does not bring it back");
        assert!(FirstStart::of(&dir.0).is_none(), "now it is a cache like any other");
    }

    /// The player this must not reach: the one who has a cache.
    #[test]
    fn a_cache_with_a_list_is_no_first_start_and_nothing_is_written_in_it() {
        let dir = Folder::new("a-cache");
        let before = dir.list();
        assert!(FirstStart::of(&dir.0).is_none());
        let files: Vec<_> = std::fs::read_dir(&dir.0).unwrap().map(|f| f.unwrap().file_name()).collect();
        assert_eq!(files, [LIST]);
        assert_eq!(std::fs::read(dir.0.join(LIST)).unwrap(), before);
    }

    /// A run ended before it listed anything leaves at most the file's tag: still a first start.
    #[test]
    fn a_list_with_nothing_in_it_does_not_count_as_a_cache() {
        let dir = Folder::new("tag-alone");
        std::fs::write(dir.0.join(LIST), b"VICPSOS1").unwrap();
        assert!(FirstStart::of(&dir.0).is_some());
    }

    /// The mark is of a start in two steps. Any other run leaves none behind: nothing would take it out later, and the
    /// launcher would speak of an unfinished first start for ever.
    #[test]
    fn a_run_that_is_not_in_steps_takes_the_mark_of_an_earlier_one_out() {
        if crate::overlay::ingame::tests::run_in_child_of(
            "pipeline::first_start::tests",
            "a_run_that_is_not_in_steps_takes_the_mark_of_an_earlier_one_out",
        ) {
            return;
        }
        let dir = Folder::new("other-tier");
        let list = dir.list();
        std::fs::write(dir.0.join(MARK), ABOUT).unwrap();
        super::super::blobs::use_pipeline_cache(dir.0.clone());
        assert!(begin(|| false).is_none(), "the player has another tier");
        assert_eq!(dir.mark(), None);
        assert_eq!(std::fs::read(dir.0.join(LIST)).unwrap(), list);
    }

    #[test]
    fn a_first_start_is_in_one_step_unless_the_variable_asks_for_two() {
        assert!(!IN_STEPS, "not before the second step was measured on 16 GB");
        for full in ["full", " FULL ", "0", "off", "no"] {
            assert!(!parse_in_steps(Some(full)), "{full}");
        }
        for steps in ["steps", "1", "On"] {
            assert!(parse_in_steps(Some(steps)), "{steps}");
        }
        for other in [None, Some(""), Some("maybe")] {
            assert_eq!(parse_in_steps(other), IN_STEPS);
        }
    }
}
