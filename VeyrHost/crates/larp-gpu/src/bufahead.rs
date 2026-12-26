//! `VEYR_BUFFER_AHEAD` (on; `0` turns it off): host copies of title buffers
//! made ahead of the draw that reads them.
//!
//! A buffer's host copy is made at its first use, which is a recording
//! thread's draw: a cut to a new view then makes many at once, inside the
//! frame. The title writes a buffer's view before it draws with it, so the
//! written range goes to one thread below normal priority that makes the copy
//! first. The draw finds it made, or makes it as before.
//!
//! The idea and its limits are larp-more-better's `LARP_BUFFER_AHEAD`
//! (GPL-3.0-or-later); this is a smaller form of it. Only a buffer the title
//! registered and that has no copy yet is made (`crate::shadow::find_ahead`).

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Most made in one frame: copies, and their bytes.
const FRAME_N: u64 = 32;
const FRAME_BYTES: u64 = 32 << 20;
const MOST_QUEUED: usize = 4_096;
const MOST_NOTED: usize = 32_768;
/// A range written again within this is not asked about again.
const AGAIN: Duration = Duration::from_secs(2);

static QUEUE: Mutex<VecDeque<(u64, u64)>> = Mutex::new(VecDeque::new());
static WAKE: Condvar = Condvar::new();
static NOTED: Mutex<Option<HashMap<u64, (u64, Instant)>>> = Mutex::new(None);
/// Copies made, their bytes, the time they took, ranges left for the draw.
static MADE: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);
static NANOS: AtomicU64 = AtomicU64::new(0);
static LEFT: AtomicU64 = AtomicU64::new(0);

pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("VEYR_BUFFER_AHEAD").is_ok_and(|v| v.trim() == "0"))
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetThreadPriority(thread: *mut std::ffi::c_void, priority: i32) -> i32;
    fn GetCurrentThread() -> *mut std::ffi::c_void;
}

/// The title wrote a view of the buffer range `[address, address + len)`.
pub(crate) fn written(address: u64, len: u64) {
    if address == 0 || len == 0 {
        return;
    }
    {
        let now = Instant::now();
        let mut noted = NOTED.lock().unwrap_or_else(|e| e.into_inner());
        let noted = noted.get_or_insert_with(HashMap::new);
        if noted.get(&address).is_some_and(|&(l, at)| l == len && now.saturating_duration_since(at) < AGAIN) {
            return;
        }
        if noted.len() >= MOST_NOTED {
            noted.clear();
        }
        noted.insert(address, (len, now));
    }
    static ONCE: OnceLock<bool> = OnceLock::new();
    let running = *ONCE.get_or_init(|| {
        tracing::info!("Veyr: buffers a view was written for are copied ahead of their draw (VEYR_BUFFER_AHEAD=0 turns it off)");
        std::thread::Builder::new().name("veyr-bufahead".into()).spawn(worker).is_ok()
    });
    if !running {
        return;
    }
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    if queue.len() >= MOST_QUEUED {
        LEFT.fetch_add(1, Relaxed);
        return;
    }
    queue.push_back((address, len));
    drop(queue);
    WAKE.notify_one();
}

fn worker() {
    // SAFETY: the calling thread's own pseudo handle; -1 is
    // THREAD_PRIORITY_BELOW_NORMAL, under the recording threads.
    unsafe { SetThreadPriority(GetCurrentThread(), -1) };
    let (mut frame, mut count, mut bytes) = (0u64, 0u64, 0u64);
    let mut told = Instant::now();
    loop {
        let next = {
            let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
            if queue.is_empty() {
                queue = WAKE.wait_timeout(queue, Duration::from_millis(500)).unwrap_or_else(|e| e.into_inner()).0;
            }
            queue.pop_front()
        };
        if told.elapsed() >= Duration::from_secs(10) {
            told = Instant::now();
            let made = MADE.swap(0, Relaxed);
            let left = LEFT.swap(0, Relaxed);
            let (size, ns) = (BYTES.swap(0, Relaxed), NANOS.swap(0, Relaxed));
            if made + left > 0 {
                tracing::info!(made, mb = size >> 20, ms = ns / 1_000_000, left, "Veyr: buffer copies made ahead of their draw, last 10 s");
            }
        }
        let Some((address, len)) = next else { continue };
        let now = crate::frame::current();
        if now != frame {
            (frame, count, bytes) = (now, 0, 0);
        }
        if count >= FRAME_N || bytes.saturating_add(len) > FRAME_BYTES {
            LEFT.fetch_add(1, Relaxed);
            continue;
        }
        let began = Instant::now();
        if crate::shadow::find_ahead(address, len) {
            count += 1;
            bytes += len;
            MADE.fetch_add(1, Relaxed);
            BYTES.fetch_add(len, Relaxed);
            NANOS.fetch_add(began.elapsed().as_nanos() as u64, Relaxed);
        }
    }
}
