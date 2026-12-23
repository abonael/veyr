// Veyr, 2026-12-20. Windows adaptation of PengVIn 0.3.0,
// crates/pengvin-gpu/src/d3d12x/objects/warm/pacing.rs (GPL-3.0-or-later).
// Use the D3D12 host interval instead of sampling another presentation clock.
use std::sync::{
    OnceLock,
    atomic::{AtomicU64, Ordering::Relaxed},
};
use std::time::Instant;
static TYPICAL: AtomicU64 = AtomicU64::new(0);
static UNTIL: AtomicU64 = AtomicU64::new(0);
fn ticks() -> u64 {
    static CLOCK: OnceLock<Instant> = OnceLock::new();
    CLOCK.get_or_init(Instant::now).elapsed().as_micros() as u64
}
fn sample(typical: u64, delta: u64) -> (u64, bool) {
    let pause = typical > 0 && delta > typical * 3 / 2 + 2000;
    let next = if !(1000..=150000).contains(&delta) {
        typical
    } else if typical == 0 {
        delta
    } else {
        (typical * 31 + delta) / 32
    };
    (next, pause)
}
pub(crate) fn observe(delta: u32) {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    if !*ENABLED.get_or_init(|| std::env::var("VEYR_PACING").as_deref() == Ok("1")) {
        return;
    }
    let (next, slow) = sample(TYPICAL.load(Relaxed), u64::from(delta));
    TYPICAL.store(next, Relaxed);
    if slow {
        UNTIL.fetch_max(ticks() + 750000, Relaxed);
    }
}
pub(crate) fn limit(cap: usize, bulk: bool) -> usize {
    let until = UNTIL.load(Relaxed);
    if !bulk && cap > 1 && until > 0 && ticks() < until {
        1
    } else {
        cap
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pause_and_recover() {
        assert_eq!(sample(0, 33000), (33000, false));
        assert!(!sample(33000, 51500).1);
        assert!(sample(33000, 51501).1);
        assert_eq!(sample(33000, 180000), (33000, true));
        UNTIL.store(ticks() + 750000, Relaxed);
        assert_eq!(limit(3, false), 1);
        assert_eq!(limit(3, true), 3);
        UNTIL.store(0, Relaxed);
        assert_eq!(limit(3, false), 3);
        observe(33000);
    }
}
