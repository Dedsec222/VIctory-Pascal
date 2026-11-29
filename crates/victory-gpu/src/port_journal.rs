//! Early descriptor-heap synchronisation at title submit (`VICTORY_HEAP_SYNC_AT_SUBMIT=1`
//! or `VICTORY_PORT_JOURNAL=1`, off by default; read in [`on`]).
//!
//! Ported from upstream VIctory Renderer Port #7 (early heap-sync half, GPL-3.0-or-later):
//! a round of the heap-sync thread is requested when the title submits ([`round_after`]),
//! so it runs while the submission waits in the submit lane, and the lane waits for that
//! round (or a later one if a wait on its queue completed in memory or a host step wrote
//! descriptor-heap memory while preparing via [`prep_wrote`]).

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Whether early heap synchronisation at submit is enabled.
pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var_os("VICTORY_HEAP_SYNC_AT_SUBMIT").is_some_and(|v| v == "1")
            || std::env::var_os("VICTORY_PORT_JOURNAL").is_some_and(|v| v == "1")
    })
}

/// With rounds `asked` requested and `done` finished (one runs at a time, in
/// order; round `k` begins only once `k - 1` is done and `k` has been asked
/// for): returns the round number that begins strictly after now, and whether
/// it must be requested (`asked + 1`). A round already requested and not yet
/// started (`asked >= done + 2`) begins after now without asking again.
pub(crate) fn round_after(asked: u64, done: u64) -> (u64, bool) {
    if asked >= done + 2 {
        (asked, false)
    } else {
        (asked + 1, true)
    }
}

thread_local! {
    /// On the submitting lane: the heap-sync round needed by the submission
    /// currently being prepared (0: none known, fall back to a fresh round).
    static MARK: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Sets the heap-sync round needed by the submission about to be prepared.
pub(crate) fn set_mark(mark: u64) {
    MARK.set(mark);
}

fn mark() -> u64 {
    MARK.get()
}

/// Minimum round every subsequent submission needs after a preparation step
/// wrote (or may have written) into a shader-visible descriptor heap.
static PREP_FLOOR: AtomicU64 = AtomicU64::new(0);

/// Records that a preparation step wrote (or may have written) title memory
/// belonging to a descriptor heap.
pub(crate) fn prep_wrote() {
    PREP_FLOOR.fetch_max(crate::descriptor::round_mark(), Relaxed);
    STATS[PREP_WRITES].fetch_add(1, Relaxed);
}

/// The round needed by the submission being prepared (`mark`, at least
/// `PREP_FLOOR`), or 0 when disabled or unmarked.
pub(crate) fn needed() -> u64 {
    if !on() {
        return 0;
    }
    match mark() {
        0 => {
            STATS[NO_MARK].fetch_add(1, Relaxed);
            0
        }
        m => m.max(PREP_FLOOR.load(Relaxed)),
    }
}

pub(crate) static STATS: [AtomicU64; 9] = [const { AtomicU64::new(0) }; 9];
pub(crate) const ROUNDS_ASKED: usize = 0;
pub(crate) const EARLY_ROUNDS: usize = 1;
const PREP_WRITES: usize = 2;
const HEAPS_NS_ON: usize = 3;
const HEAPS_NS_OFF: usize = 4;
const HEAPS_ON: usize = 5;
const HEAPS_OFF: usize = 6;
const NO_MARK: usize = 7;
pub(crate) const LATE_ROUNDS: usize = 8;

/// Records how long the submit lane waited for heap synchronisation.
pub(crate) fn heaps_waited(ns: u64, enabled: bool) {
    let (time, count) = if enabled {
        (HEAPS_NS_ON, HEAPS_ON)
    } else {
        (HEAPS_NS_OFF, HEAPS_OFF)
    };
    STATS[time].fetch_add(ns, Relaxed);
    STATS[count].fetch_add(1, Relaxed);
}

/// Logs per-frame early heap-sync statistics alongside the periodic frame line.
pub(crate) fn line(frames: f64) {
    let s: Vec<f64> = STATS.iter().map(|s| s.swap(0, Relaxed) as f64).collect();
    if !on() {
        return;
    }
    let f = frames.max(1.0);
    let (on_ms, off_ms) = (s[HEAPS_NS_ON] / 1e6 / f, s[HEAPS_NS_OFF] / 1e6 / f);
    tracing::info!(
        "early heap sync (VICTORY_HEAP_SYNC_AT_SUBMIT) per frame: lane waited {on_ms:.2} ms ({:.1} preparings) with \
         switch, {off_ms:.2} ms ({:.1}) without; {:.1} rounds asked at submit, {:.1} found theirs asked earlier, \
         {:.1} asked late, {:.1} unmarked; {:.1} prep writes to heap",
        s[HEAPS_ON] / f,
        s[HEAPS_OFF] / f,
        s[ROUNDS_ASKED] / f,
        s[EARLY_ROUNDS] / f,
        s[LATE_ROUNDS] / f,
        s[NO_MARK] / f,
        s[PREP_WRITES] / f,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_round_is_one_that_begins_after_now() {
        assert_eq!(round_after(0, 0), (1, true));
        assert_eq!(round_after(3, 2), (4, true));
        assert_eq!(round_after(5, 2), (5, false));
        assert_eq!(round_after(4, 2), (4, false));
        assert_eq!(round_after(7, 7), (8, true));
    }

    #[test]
    fn the_round_given_begins_after_the_call() {
        let (mut asked, mut done) = (0u64, 0u64);
        let mut began: std::collections::HashMap<u64, u64> = Default::default();
        let mut given: Vec<(u64, u64)> = Vec::new();
        let mut running: Option<u64> = None;
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        for call in 1..5000u64 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            match seed % 3 {
                0 => {
                    let (round, ask) = round_after(asked, done);
                    if ask {
                        asked += 1;
                    }
                    given.push((call, round));
                }
                1 => {
                    if let Some(r) = running.take() {
                        done = r;
                    }
                }
                _ => {
                    if running.is_none() && asked > done {
                        running = Some(done + 1);
                        began.insert(done + 1, call);
                    }
                }
            }
        }
        for (call, round) in given {
            if let Some(&at) = began.get(&round) {
                assert!(
                    at > call,
                    "round {round} began at {at}, before the call at {call}"
                );
            }
        }
    }
}
