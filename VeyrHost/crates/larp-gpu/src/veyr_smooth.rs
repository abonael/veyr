//! Veyr, 2026-12-23. Evens out frame times below the frame rate cap.
//!
//! With the processor at its limit the title alternates short and long
//! frames: 22 ms, 34 ms, 22 ms. The cap does nothing there, as every frame
//! is later than its tick. A short frame is held here until about the time
//! most recent frames needed, so that the next one starts evenly.
//!
//! Only the work of a frame is looked at, never the hold itself: a hold can
//! not make the next hold longer. Off unless `VEYR_SMOOTH` is set.
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const FRAMES: usize = 64;
/// Frames needed before the first hold.
const ENOUGH: usize = 24;
/// Longer ones are loading, a scene cut or a menu, not the usual pace.
const LONGEST_US: u32 = 80_000;
/// The share of recent frames, in percent, that were ready by the time a hold
/// ends. More is more even and a little slower. `VEYR_SMOOTH=40` to `80` sets it.
const SHARE: usize = 60;
/// A hold is a small correction.
const MOST: Duration = Duration::from_millis(12);

pub(crate) struct Pace {
    work: [u32; FRAMES],
    len: usize,
    at: usize,
    last: Option<Instant>,
}

impl Pace {
    pub(crate) const fn new() -> Self {
        Self { work: [0; FRAMES], len: 0, at: 0, last: None }
    }

    /// The time a flip asked for at `now` is best let go, `None` at once.
    pub(crate) fn hold(&mut self, now: Instant, share: usize) -> Option<Instant> {
        let last = self.last?;
        let work = u32::try_from(now.saturating_duration_since(last).as_micros()).unwrap_or(u32::MAX);
        if work > LONGEST_US {
            return None;
        }
        self.work[self.at] = work;
        self.at = (self.at + 1) % FRAMES;
        self.len = (self.len + 1).min(FRAMES);
        if self.len < ENOUGH {
            return None;
        }
        let mut sorted = self.work;
        let sorted = &mut sorted[..self.len];
        let index = (self.len * share / 100).min(self.len - 1);
        let (_, typical, _) = sorted.select_nth_unstable(index);
        let until = last + Duration::from_micros(u64::from(*typical));
        (until > now).then(|| until.min(now + MOST))
    }

    pub(crate) fn left(&mut self, at: Instant) {
        self.last = Some(at);
    }
}

fn parse(value: Option<&str>) -> Option<usize> {
    match value?.trim() {
        "1" => Some(SHARE),
        v => v.parse().ok().filter(|share| (40..=80).contains(share)),
    }
}

/// The share to hold for, `None` when it is off.
pub(crate) fn share() -> Option<usize> {
    static ON: OnceLock<Option<usize>> = OnceLock::new();
    *ON.get_or_init(|| {
        let share = parse(std::env::var("VEYR_SMOOTH").ok().as_deref());
        tracing::info!(?share, "Veyr: even frame times (VEYR_SMOOTH)");
        share
    })
}

pub(crate) static FLIP: Mutex<Pace> = Mutex::new(Pace::new());

#[cfg(test)]
mod tests {
    use super::*;

    fn run(works: impl Iterator<Item = u64>) -> Vec<u64> {
        let mut pace = Pace::new();
        let mut now = Instant::now();
        let mut out = Vec::new();
        pace.left(now);
        for w in works {
            let from = now;
            now += Duration::from_micros(w);
            if let Some(until) = pace.hold(now, SHARE) {
                now = until;
            }
            pace.left(now);
            out.push((now - from).as_micros() as u64);
        }
        out
    }

    #[test]
    fn alternating_frames_become_even() {
        let out = run((0..200).map(|i| if i % 2 == 0 { 22_000 } else { 30_000 }));
        assert!(out[150..].iter().all(|&f| f == 30_000), "{:?}", &out[150..160]);
    }

    #[test]
    fn a_steady_pace_is_never_slowed() {
        assert!(run((0..200).map(|_| 25_000)).iter().all(|&f| f == 25_000));
    }

    #[test]
    fn one_long_frame_changes_nothing_and_a_faster_scene_is_followed() {
        let out = run((0..400).map(|i| if i == 100 { 70_000 } else if i < 200 { 30_000 } else { 16_000 }));
        assert_eq!(out[101], 30_000);
        assert_eq!(*out.last().unwrap(), 16_000);
        assert!(out[200..].iter().filter(|&&f| f > 16_000).count() < FRAMES);
    }

    #[test]
    fn only_known_values_turn_it_on() {
        assert_eq!([None, Some("0"), Some("1"), Some("50"), Some("99"), Some("x")].map(parse),
            [None, None, Some(SHARE), Some(50), None, None]);
    }

    #[test]
    fn loading_is_left_alone() {
        assert!(run((0..100).map(|_| 200_000)).iter().all(|&f| f == 200_000));
    }
}
