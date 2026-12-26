//! Veyr, 2026-12-24: from larp-more-better 0.8.1, apps/larp/src/hooks.rs and
//! apps/larp/src/thread_policy.rs (GPL-3.0-or-later), without its tracing,
//! its queue policies and its spinning modes.
//!
//! How the title's job workers (`SysDependency`, title+0x221C1F0) sleep and
//! are woken. The title's producer reads and sets each worker's `awake` word
//! with plain loads and stores, so two producers can pick the same sleeper,
//! and it always signals the event, also for a worker that has not reached
//! its wait. Here a sleeper is claimed by one producer only, and a worker
//! that has not reached its wait yet is not signalled in the kernel.
//! Before it sleeps a worker looks once more at the pool linked to its own.
//! A sleep ends by itself after [`TIMEOUT_MS`], as the title's loop expects
//! to look again at any time.
//!
//! Off unless `VEYR_JOB_WAKE=1`: no gain on an i7-12700F. Both places are compared
//! byte for byte, and only on the build these offsets are for.

use std::sync::atomic::Ordering::{Acquire, Relaxed, Release, SeqCst};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, fence};
use std::time::{Duration, Instant};

const TITLE_IMAGE_BLAKE3: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// `wake_workers(pool, count)`.
const WAKE_RVA: usize = 0x04DA_4240;
const WAKE_ENTRY: [u8; 16] = [
    0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x8B, 0x71, 0x14, 0x48, 0x85, 0xF6,
];
/// `mov rcx, [rsi+0x18]; call 0x1784d0`: the worker's wait on its event.
const WAIT_RVA: usize = 0x0221_C3B9;
const WAIT_OLD: [u8; 9] = [0x48, 0x8B, 0x4E, 0x18, 0xE8, 0x0E, 0xC1, 0xF5, 0xFD];

const TIMEOUT_MS: u32 = 50;
/// Pools larger than this keep the title's own wake.
const MOST_SLOTS: usize = 64;

// The worker pool.
const POOL_QUEUES: usize = 0x08;
const POOL_WORKERS: usize = 0x14;
const POOL_TOP_PRIORITY: usize = 0x18;
const POOL_LINKED: usize = 0x30;
// A worker's slot in it.
const SLOT_SIZE: usize = 0x40;
const SLOT_POOL: usize = 0x08;
const SLOT_AWAKE: usize = 0x10;
// One priority's ring of jobs.
const QUEUE_STRIDE: usize = 0x6008;
const QUEUE_DEQUEUE: usize = 0x04;
const QUEUE_SEQS: usize = 0x08;
const QUEUE_MASK: u32 = 0x7FF;

const WAIT_OBJECT_0: u32 = 0;
const WAIT_TIMEOUT: u32 = 0x102;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateEventW(attributes: *const core::ffi::c_void, manual: i32, initial: i32, name: *const u16) -> usize;
    fn CloseHandle(handle: usize) -> i32;
    fn SetEvent(handle: usize) -> i32;
    fn WaitForSingleObject(handle: usize, ms: u32) -> u32;
}

static ORIG_WAKE: AtomicUsize = AtomicUsize::new(0);
static READY: AtomicBool = AtomicBool::new(false);
static ERRORS: AtomicU64 = AtomicU64::new(0);

/// One worker's own event. `ticket` is not 0 only while the worker is
/// between its last look at `awake` and the end of its wait.
#[repr(align(64))]
struct Record {
    slot: AtomicUsize,
    event: AtomicUsize,
    ticket: AtomicU64,
    generation: AtomicU64,
}

impl Record {
    const fn new() -> Self {
        Self {
            slot: AtomicUsize::new(0),
            event: AtomicUsize::new(0),
            ticket: AtomicU64::new(0),
            generation: AtomicU64::new(0),
        }
    }

    /// Only the worker that owns the slot calls this.
    fn next_ticket(&self) -> u64 {
        let t = self.generation.load(Relaxed).wrapping_add(1).max(1);
        self.generation.store(t, Relaxed);
        t
    }
}

static RECORDS: [Record; 256] = [const { Record::new() }; 256];

/// The record of `slot`; `insert` takes a free one for a slot not seen yet.
fn lookup(records: &[Record], slot: usize, insert: bool) -> Option<&Record> {
    if slot == 0 {
        return None;
    }
    let mask = records.len() - 1;
    let start = (slot >> 6) & mask;
    for i in 0..records.len() {
        let r = &records[(start + i) & mask];
        match r.slot.load(SeqCst) {
            0 if !insert => return None,
            0 => match r.slot.compare_exchange(0, slot, SeqCst, Relaxed) {
                Ok(_) => return Some(r),
                Err(key) if key == slot => return Some(r),
                Err(_) => {}
            },
            key if key == slot => return Some(r),
            _ => {}
        }
    }
    None
}

fn note_error(what: &str) {
    let errors = ERRORS.fetch_add(1, Relaxed) + 1;
    if errors.is_power_of_two() {
        tracing::error!(errors, "job wake: {what} failed");
    }
}

/// After a claim of `awake` (0 to 1): signals the worker if it is in its
/// wait, or about to enter it past its last look.
fn signal(r: &Record, awake: &AtomicU32, set: impl FnOnce(usize) -> i32) -> bool {
    let t = r.ticket.load(SeqCst);
    if t != 0 && awake.load(SeqCst) == 1 && r.ticket.compare_exchange(t, 0, SeqCst, Relaxed).is_ok() {
        if set(r.event.load(Relaxed)) == 0 {
            note_error("SetEvent");
        }
        return true;
    }
    false
}

/// Claims sleeping workers until `ask` of them are awake, those already
/// awake counted. Returns how many were claimed.
fn wake_missing<'a>(n: usize, ask: i32, awake: impl Fn(usize) -> &'a AtomicU32, mut wake: impl FnMut(usize)) -> u32 {
    // The job was published by plain writes just before.
    fence(SeqCst);
    let mut need = i64::from(ask).min(n as i64);
    let mut asleep = [0u8; MOST_SLOTS];
    let mut sleepers = 0;
    for i in 0..n.min(MOST_SLOTS) {
        if awake(i).load(SeqCst) != 0 {
            need -= 1;
        } else {
            asleep[sleepers] = i as u8;
            sleepers += 1;
        }
    }
    let mut woken = 0;
    for &i in &asleep[..sleepers] {
        if need <= 0 {
            break;
        }
        let i = usize::from(i);
        if awake(i).compare_exchange(0, 1, SeqCst, Relaxed).is_ok() {
            wake(i);
            woken += 1;
        }
        // Another producer's claim put one more worker to work as well.
        need -= 1;
    }
    woken
}

extern "system" fn wake_workers(pool: usize, count: i32) {
    // SAFETY: the title's own pool, laid out as the constants say.
    unsafe {
        if READY.load(Acquire) && pool != 0 {
            let n = ((pool + POOL_WORKERS) as *const u32).read_volatile() as usize;
            let slots = (pool as *const usize).read_volatile();
            if n == 0 || slots == 0 {
                return;
            }
            if n <= MOST_SLOTS {
                let slot = |i: usize| slots + i * SLOT_SIZE;
                let word = |i: usize| &*((slot(i) + SLOT_AWAKE) as *const AtomicU32);
                wake_missing(n, count, word, |i| {
                    // A worker with no record has never slept here: it sees the claim before its first wait.
                    if let Some(r) = lookup(&RECORDS, slot(i), false) {
                        signal(r, word(i), |event| SetEvent(event));
                    }
                });
                return;
            }
        }
        // The function as it was.
        let original: extern "system" fn(usize, i32) = std::mem::transmute(ORIG_WAKE.load(Acquire));
        original(pool, count);
    }
}

/// Whether a priority's ring has a job a consumer can take now.
unsafe fn published(queue: usize) -> bool {
    unsafe {
        let at = (*((queue + QUEUE_DEQUEUE) as *const AtomicU32)).load(Acquire);
        let seq = &*((queue + QUEUE_SEQS + 4 * (at & QUEUE_MASK) as usize) as *const AtomicU32);
        seq.load(Acquire) == at.wrapping_add(1)
    }
}

/// Whether the pool linked to the one of `slot` has a job waiting.
unsafe fn linked_job(slot: usize) -> bool {
    fence(SeqCst);
    unsafe {
        let pool = ((slot + SLOT_POOL) as *const usize).read_volatile();
        if pool == 0 {
            return false;
        }
        let linked = (*((pool + POOL_LINKED) as *const AtomicUsize)).load(Acquire);
        if linked == 0 {
            return false;
        }
        let top = ((linked + POOL_TOP_PRIORITY) as *const i32).read_volatile();
        let queues = ((linked + POOL_QUEUES) as *const usize).read_volatile();
        top >= 0 && queues != 0 && (0..=top as usize).rev().any(|p| published(queues + p * QUEUE_STRIDE))
    }
}

/// Sleeps until `awake` is claimed, a linked job shows, or the time is up.
fn park(r: &Record, awake: &AtomicU32, linked: impl Fn() -> bool, mut wait: impl FnMut(usize, u32) -> u32) {
    if awake.load(Acquire) != 0 {
        return;
    }
    let mut end: Option<Instant> = None;
    loop {
        // The ticket goes out before the last look at `awake`; the producer
        // claims `awake` before it looks at the ticket. One of the two sees
        // the other.
        r.ticket.store(r.next_ticket(), SeqCst);
        if awake.load(SeqCst) != 0 {
            r.ticket.store(0, SeqCst);
            return;
        }
        if linked() {
            awake.store(1, SeqCst);
            r.ticket.store(0, SeqCst);
            return;
        }
        let now = Instant::now();
        let end = *end.get_or_insert_with(|| now + Duration::from_millis(TIMEOUT_MS.into()));
        let left = end.saturating_duration_since(now).as_nanos().div_ceil(1_000_000) as u32;
        let said = if left == 0 { WAIT_TIMEOUT } else { wait(r.event.load(Relaxed), left) };
        r.ticket.store(0, SeqCst);
        if awake.load(SeqCst) != 0 {
            return;
        }
        if said == WAIT_OBJECT_0 {
            // A signal left from an earlier sleep.
            continue;
        }
        if said != WAIT_TIMEOUT {
            note_error("the wait");
        }
        return;
    }
}

extern "system" fn worker_wait(slot: usize) {
    // SAFETY: the calling worker's own slot.
    let awake = unsafe { &*((slot + SLOT_AWAKE) as *const AtomicU32) };
    match lookup(&RECORDS, slot, true) {
        Some(r) => park(r, awake, || unsafe { linked_job(slot) }, |event, ms| unsafe { WaitForSingleObject(event, ms) }),
        // More workers than records: look again soon, no signal will come.
        None => {
            if awake.load(SeqCst) == 0 {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }
}

fn wanted() -> bool {
    matches!(
        std::env::var("VEYR_JOB_WAKE").ok().as_deref().map(str::trim),
        Some("1" | "true" | "on" | "yes")
    )
}

fn make_events() -> bool {
    for (i, r) in RECORDS.iter().enumerate() {
        // SAFETY: an unnamed event that resets itself.
        let event = unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) };
        if event == 0 {
            for made in &RECORDS[..i] {
                unsafe { CloseHandle(made.event.swap(0, Relaxed)) };
            }
            return false;
        }
        r.event.store(event, Relaxed);
    }
    true
}

/// Places both hooks. Call before the title runs, after every hook that
/// compares the first bytes of `wake_workers`.
pub fn install(blake3_hex: &str, base: usize) {
    if !wanted() {
        tracing::info!("job wake: the title's own (VEYR_JOB_WAKE is off)");
        return;
    }
    if !blake3_hex.eq_ignore_ascii_case(TITLE_IMAGE_BLAKE3) {
        tracing::info!("job wake: none for this build");
        return;
    }
    // SAFETY: mapped code of the build the offsets are for.
    let same = |rva: usize, bytes: &[u8]| unsafe { std::slice::from_raw_parts((base + rva) as *const u8, bytes.len()) == bytes };
    if !same(WAKE_RVA, &WAKE_ENTRY) || !same(WAIT_RVA, &WAIT_OLD) {
        tracing::warn!("job wake: not placed, the title's code is not as the table says");
        return;
    }
    if !make_events() {
        tracing::warn!("job wake: not placed, no events: {}", std::io::Error::last_os_error());
        return;
    }
    // `mov rcx, rsi; jmp [rip]`: the slot is the hook's argument.
    let mut stub = vec![0x48, 0x89, 0xF1, 0xFF, 0x25, 0, 0, 0, 0];
    stub.extend((worker_wait as *const () as usize as u64).to_le_bytes());
    // SAFETY: both places were just compared and no title thread runs yet.
    // The wake detour alone only calls the original until READY.
    unsafe {
        if let Err(e) = larp_loader::detour(base + WAKE_RVA, &WAKE_ENTRY, &[], wake_workers as *const () as usize, &ORIG_WAKE) {
            tracing::warn!("job wake: wake not placed: {e}");
            return;
        }
        if let Err(e) = larp_loader::call_stub(base + WAIT_RVA, &WAIT_OLD, &stub) {
            tracing::warn!("job wake: wait not placed: {e}");
            return;
        }
    }
    READY.store(true, Release);
    tracing::info!("job wake: workers are woken only when too few are awake (VEYR_JOB_WAKE)");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wakes_only_what_is_missing() {
        let words: [AtomicU32; 5] = [1, 0, 1, 0, 0].map(AtomicU32::new);
        let mut woken = vec![];
        assert_eq!(wake_missing(5, 2, |i| &words[i], |i| woken.push(i)), 0);
        assert_eq!(wake_missing(5, 3, |i| &words[i], |i| woken.push(i)), 1);
        assert_eq!(wake_missing(5, 99, |i| &words[i], |i| woken.push(i)), 2);
        assert_eq!(wake_missing(5, i32::MIN, |i| &words[i], |i| woken.push(i)), 0);
        assert_eq!(woken, [1, 3, 4]);
    }

    #[test]
    fn a_worker_not_waiting_is_not_signalled() {
        let r = Record::new();
        let awake = AtomicU32::new(1);
        assert!(!signal(&r, &awake, |_| panic!("no kernel call")));
        r.ticket.store(7, SeqCst);
        assert!(signal(&r, &awake, |_| 1));
        assert_eq!(r.ticket.load(SeqCst), 0);
    }

    #[test]
    fn park_ends_on_claim_linked_job_and_time() {
        let r = Record::new();
        let awake = AtomicU32::new(0);
        // Claimed during the wait, after one stale signal.
        let mut calls = 0;
        park(&r, &awake, || false, |_, _| {
            calls += 1;
            if calls == 2 {
                awake.store(1, SeqCst);
            }
            WAIT_OBJECT_0
        });
        assert_eq!((calls, r.ticket.load(SeqCst)), (2, 0));
        awake.store(0, SeqCst);
        park(&r, &awake, || true, |_, _| panic!("does not sleep"));
        assert_eq!(awake.load(SeqCst), 1);
        awake.store(0, SeqCst);
        park(&r, &awake, || false, |_, _| WAIT_TIMEOUT);
        assert_eq!((awake.load(SeqCst), r.ticket.load(SeqCst)), (0, 0));
    }

    #[test]
    fn records_are_found_again() {
        let records = [const { Record::new() }; 4];
        assert!(lookup(&records, 0x40, false).is_none());
        for slot in [0x40, 0x140, 0x240, 0x340] {
            assert!(lookup(&records, slot, true).is_some());
        }
        assert!(lookup(&records, 0x440, true).is_none());
        assert_eq!(lookup(&records, 0x240, false).unwrap().slot.load(SeqCst), 0x240);
    }

    /// Producers and parked workers over many rounds: no claim may be lost.
    #[test]
    fn no_wake_is_lost() {
        use std::sync::{Condvar, Mutex};
        struct Event(Mutex<bool>, Condvar);
        let event = Event(Mutex::new(false), Condvar::new());
        let (r, awake) = (Record::new(), AtomicU32::new(0));
        let rounds = 200_000;
        std::thread::scope(|s| {
            s.spawn(|| {
                for _ in 0..rounds {
                    while awake.compare_exchange(0, 1, SeqCst, Relaxed).is_err() {
                        std::hint::spin_loop();
                    }
                    signal(&r, &awake, |_| {
                        *event.0.lock().unwrap() = true;
                        event.1.notify_one();
                        1
                    });
                }
            });
            for _ in 0..rounds {
                park(&r, &awake, || false, |_, _| {
                    let guard = event.0.lock().unwrap();
                    let (mut set, time) = event.1.wait_timeout_while(guard, Duration::from_secs(5), |set| !*set).unwrap();
                    assert!(!time.timed_out(), "a wake was lost");
                    *set = false;
                    WAIT_OBJECT_0
                });
                assert_eq!(awake.load(SeqCst), 1);
                awake.store(0, SeqCst);
            }
        });
    }
}
