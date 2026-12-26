//! `VEYR_SLOW_MS=n`: says every named step of ours that took `n` ms or
//! longer, on which thread, innermost first. Off (one load) otherwise.

use std::sync::OnceLock;
use std::time::Instant;

fn limit() -> u64 {
    static LIMIT: OnceLock<u64> = OnceLock::new();
    *LIMIT.get_or_init(|| {
        std::env::var("VEYR_SLOW_MS").ok().and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(0) * 1000
    })
}

pub(crate) struct Slow {
    what: &'static str,
    arg: u64,
    since: Option<Instant>,
}

#[inline]
pub(crate) fn step(what: &'static str, arg: u64) -> Slow {
    Slow { what, arg, since: (limit() != 0).then(Instant::now) }
}

impl Drop for Slow {
    #[inline]
    fn drop(&mut self) {
        if let Some(since) = self.since {
            let us = since.elapsed().as_micros() as u64;
            if us >= limit() {
                said(self.what, self.arg, us);
            }
        }
    }
}

#[cold]
fn said(what: &str, arg: u64, us: u64) {
    let thread = std::thread::current();
    tracing::warn!(what, arg, us, thread = thread.name().unwrap_or("title"), "slow step");
}

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// When each translating thread's call under way began (us from the first
/// look, 0: none), for the stacks of a call that is still blocked.
static BEGAN: [AtomicU64; 64] = [const { AtomicU64::new(0) }; 64];
static START: OnceLock<Instant> = OnceLock::new();

pub(crate) struct Watched(usize);

#[inline]
pub(crate) fn watched(lane: usize) -> Option<Watched> {
    if limit() == 0 {
        return None;
    }
    let start = START.get_or_init(|| {
        let _ = std::thread::Builder::new().name("veyr-slow".into()).spawn(look);
        Instant::now()
    });
    let lane = lane % BEGAN.len();
    BEGAN[lane].store(start.elapsed().as_micros() as u64 + 1, Relaxed);
    Some(Watched(lane))
}

impl Drop for Watched {
    fn drop(&mut self) {
        BEGAN[self.0].store(0, Relaxed);
    }
}

/// At most eight times, five seconds apart, once play is under way
/// (`VEYR_SLOW_FROM_S`): every thread's stack while a call has been under
/// way for two limits.
fn look() {
    let from = std::env::var("VEYR_SLOW_FROM_S").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(75u64);
    let mut left = 8;
    let mut next = from * 1_000_000;
    while left > 0 {
        std::thread::sleep(std::time::Duration::from_millis(3));
        let Some(start) = START.get() else { continue };
        let now = start.elapsed().as_micros() as u64;
        if now < next {
            continue;
        }
        for (lane, began) in BEGAN.iter().enumerate() {
            let at = began.load(Relaxed);
            if at != 0 && now.saturating_sub(at) > 2 * limit() && now.saturating_sub(at) < 2_000_000 {
                tracing::warn!(lane, us = now - at, "slow step: a list call still under way; every thread's stack follows");
                crate::stall::stacks_now();
                left -= 1;
                next = now + 5_000_000;
                break;
            }
        }
    }
}
