//! The title's busiest lock, its job queue's pop and its frame heap's
//! allocator, without what makes them slow when many threads meet there: a
//! `LOCK CMPXCHG` on every turn of the wait, no `PAUSE`, and a 64-bit `DIV`
//! inside the retry loop. Same results, same order.
//!
//! From larp-more-better 0.8.1 (`LARP_TTAS_SPINFIX`, apps/larp/src/hooks.rs),
//! GPL-3.0-or-later; adapted for Veyr 1.0.

use larp_game::hooks::Function;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

/// The build the sites below were read from.
const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// Hot spinlock, MPMC job-queue pop, and transient-heap contention fixes
/// (`LARP_TTAS_SPINFIX`, default off).
#[derive(Debug, Clone, Copy)]
struct SpinFixes {
    /// `sysCriticalSectionToken::Lock` (`0x4B40`): global recursive critical
    /// section with a raw 1,000-iteration `LOCK CMPXCHG` spinloop.
    critical_lock: Function,
    /// Slow waiter helper (`0xA7_C330`) called once spin budget expires.
    critical_slow_wait: usize,
    /// `GetCurrentThreadId` IAT thunk (`0x10D_65A0`) and TLS cache offset (`0x1454`).
    get_current_tid: usize,
    tls_tid_at: usize,
    /// Bounded 2048-slot MPMC job-queue pop (`0x4D9_DA60`) missing `PAUSE` on retries.
    mpmc_pop: Function,
    /// `g_frameheap` bump allocator (`0x3_1E30`) running 64-bit `DIV` GCD/modulo loops.
    frameheap_alloc: Function,
    frameheap_align_table: usize,
    frameheap_bias: usize,
    frameheap_base: usize,
    frameheap_buffers: usize,
    frameheap_buffer_stride: usize,
    frameheap_state: usize,
}

const SITES: SpinFixes = SpinFixes {
    // push r15, r14, rsi, rdi, rbp, rbx; sub rsp, 28h.
    critical_lock: Function {
        rva: 0x4B40,
        entry: &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x28],
        rip_relative: &[],
    },
    critical_slow_wait: 0xA7_C330,
    get_current_tid: 0x10D_65A0,
    tls_tid_at: 0x1454,
    // mov eax, [rcx+4]; mov r8d, eax; mov edx, eax.
    mpmc_pop: Function {
        rva: 0x4D9_DA60,
        entry: &[0x8B, 0x41, 0x04, 0x41, 0x89, 0xC0, 0x89, 0xC2],
        rip_relative: &[],
    },
    // push r15..rbx; sub rsp, 38h.
    frameheap_alloc: Function {
        rva: 0x3_1E30,
        entry: &[
            0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48,
            0x83, 0xEC, 0x38,
        ],
        rip_relative: &[],
    },
    frameheap_align_table: 0x620_85C0,
    frameheap_bias: 0x77A_E2A0,
    frameheap_base: 0x77A_E310,
    frameheap_buffers: 0x77A_E1D0,
    frameheap_buffer_stride: 0x18,
    frameheap_state: 0x77A_E340,
};

const TTAS_SPINFIX_OPT: &str = "LARP_TTAS_SPINFIX";
const CS_FREE_OWNER: u64 = 0xFFFF_FFFF_0000_0000;
const CS_TTAS_SPIN_CAP_DEFAULT: u32 = 1024;
/// Since Skylake a `PAUSE` on Intel takes about twice what it does on Zen.
const CS_TTAS_SPIN_CAP_INTEL_DEFAULT: u32 = 512;

fn is_intel() -> bool {
    // SAFETY: every x86-64 processor has CPUID.
    let id = std::arch::x86_64::__cpuid(0);
    (id.ebx, id.edx, id.ecx) == (0x756e_6547, 0x4965_6e69, 0x6c65_746e)
}

/// How often a contended lock is looked at before its thread sleeps:
/// `LARP_TTAS_SPIN_CAP`, else by processor.
fn cs_ttas_spin_cap() -> u32 {
    static CAP: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *CAP.get_or_init(|| {
        std::env::var("LARP_TTAS_SPIN_CAP")
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .filter(|&v| v <= 16_384)
            .unwrap_or(if is_intel() { CS_TTAS_SPIN_CAP_INTEL_DEFAULT } else { CS_TTAS_SPIN_CAP_DEFAULT })
    })
}
const MPMC_RING_MASK: u32 = 0x7FF;
const MPMC_RING_STRIDE: u32 = 0x800;

// Initialized once before any title entry is patched. Only the installer
// needs the duplicate-install guard.
static SPIN_CLAIMED: AtomicBool = AtomicBool::new(false);
static TLS_INDEX: AtomicU32 = AtomicU32::new(u32::MAX);
static TID_OFFSET: AtomicUsize = AtomicUsize::new(0);
static GET_TID: AtomicUsize = AtomicUsize::new(0);
static SLOW_WAIT: AtomicUsize = AtomicUsize::new(0);
static FRAMEHEAP_ALIGN_TABLE: AtomicUsize = AtomicUsize::new(0);
static FRAMEHEAP_BIAS: AtomicUsize = AtomicUsize::new(0);
static FRAMEHEAP_BASE: AtomicUsize = AtomicUsize::new(0);
static FRAMEHEAP_BUFFERS: AtomicUsize = AtomicUsize::new(0);
static FRAMEHEAP_STATE: AtomicUsize = AtomicUsize::new(0);
static FRAMEHEAP_BUFFER_STRIDE: AtomicUsize = AtomicUsize::new(0);
static FRAMEHEAP_ALLOC_ORIG: AtomicUsize = AtomicUsize::new(0);

fn ttas_spinfix_enabled() -> bool {
    // Off unless asked for: over six runs it made no measurable difference
    // (RTX 3060 Ti, i7-12700F: +0.25 ms a frame, give or take 1.2).
    std::env::var("LARP_TTAS_SPINFIX").is_ok_and(|v| matches!(v.trim(), "1" | "on" | "true" | "yes"))
}

#[cfg(all(target_arch = "x86_64", target_os = "windows"))]
#[inline]
fn current_tls_array() -> usize {
    let array: usize;
    // SAFETY: reads ThreadLocalStoragePointer from Win64 TEB `gs:[0x58]`.
    unsafe { std::arch::asm!("mov {}, gs:[0x58]", out(reg) array, options(nostack, readonly)) };
    array
}

#[cfg(not(all(target_arch = "x86_64", target_os = "windows")))]
#[inline]
fn current_tls_array() -> usize {
    0
}

#[cold]
#[inline(never)]
fn fetch_title_tid(slot: *mut u32, thunk: &AtomicUsize) -> u32 {
    // SAFETY: the installer publishes the title's thread ID thunk and
    // only a mapped, thread-local cache field is passed for writeback.
    let get_tid: extern "system" fn() -> u32 =
        unsafe { std::mem::transmute(thunk.load(Ordering::Relaxed)) };
    let tid = get_tid();
    if !slot.is_null() {
        unsafe { slot.write(tid) };
    }
    tid
}

#[inline(always)]
fn resolve_title_tid(
    index: u32,
    array: impl FnOnce() -> usize,
    offset: &AtomicUsize,
    thunk: &AtomicUsize,
) -> u32 {
    if index != u32::MAX {
        let tls = array();
        if tls != 0 {
            // SAFETY: the OS-assigned title TLS index selects this thread's block.
            let block = unsafe { *((tls as *const usize).add(index as usize)) };
            if block != 0 {
                let slot = (block + offset.load(Ordering::Relaxed)) as *mut u32;
                let cached = unsafe { slot.read() };
                if cached != u32::MAX {
                    return cached;
                }
                return fetch_title_tid(slot, thunk);
            }
        }
    }
    fetch_title_tid(std::ptr::null_mut(), thunk)
}

#[inline(always)]
fn try_cs(lock: usize, tid: u32) -> Result<(), u64> {
    // SAFETY: the guest token is aligned and only the owner writes depth.
    let owner = unsafe { &*(lock as *const AtomicU64) };
    let depth = (lock + 0x10) as *mut u32;
    let seen = owner.load(Ordering::Relaxed);
    if (seen >> 32) as u32 == tid {
        unsafe { depth.write(depth.read().wrapping_add(1)) };
        return Ok(());
    }
    if seen != CS_FREE_OWNER {
        return Err(seen);
    }
    owner.compare_exchange(
        CS_FREE_OWNER,
        ((tid as u64) << 32) | 1,
        Ordering::Acquire,
        Ordering::Relaxed,
    )?;
    unsafe { depth.write(1) };
    Ok(())
}

#[inline(always)]
fn acquire_critical_section_ttas(
    lock: usize,
    tid: u32,
    slow_wait: impl FnMut(usize, u32, u64) -> u64,
) {
    if let Err(observed) = try_cs(lock, tid) {
        contended(lock, tid, observed, slow_wait);
    }
}

#[cold]
#[inline(never)]
fn contended(
    lock: usize,
    tid: u32,
    mut observed: u64,
    mut slow_wait: impl FnMut(usize, u32, u64) -> u64,
) {
    let owner_word = unsafe { &*(lock as *const AtomicU64) };
    let recursion = (lock + 0x10) as *mut u32;
    let spin_cap = unsafe { *((lock + 0x1c) as *const u32) };
    let desired = ((tid as u64) << 32) | 1;
    let mut rem = spin_cap.min(cs_ttas_spin_cap());
    let mut backoff = 1u32;
    while rem > 0 {
        if observed == CS_FREE_OWNER {
            match owner_word.compare_exchange_weak(
                CS_FREE_OWNER,
                desired,
                Ordering::Acquire,
                Ordering::Relaxed,
            ) {
                Ok(_) => {
                    // SAFETY: lock just acquired by this thread.
                    unsafe { *recursion = 1 };
                    return;
                }
                Err(cur) => observed = cur,
            }
        } else {
            for _ in 0..backoff {
                std::hint::spin_loop();
            }
            if backoff < 4 {
                backoff <<= 1;
            }
            observed = owner_word.load(Ordering::Relaxed);
            rem -= 1;
        }
    }

    loop {
        while observed != CS_FREE_OWNER {
            let waited = slow_wait(lock, tid, observed);
            if (waited as u8) != 0 {
                return;
            }
            observed = owner_word.load(Ordering::Relaxed);
        }
        match owner_word.compare_exchange(
            CS_FREE_OWNER,
            desired,
            Ordering::Acquire,
            Ordering::Relaxed,
        ) {
            Ok(_) => {
                // SAFETY: lock just acquired by this thread.
                unsafe { *recursion = 1 };
                return;
            }
            Err(cur) => observed = cur,
        }
    }
}

extern "system" fn critical_lock_hook(lock: usize) {
    let tid = resolve_title_tid(
        TLS_INDEX.load(Ordering::Acquire),
        current_tls_array,
        &TID_OFFSET,
        &GET_TID,
    );
    acquire_critical_section_ttas(lock, tid, |l, t, obs| {
        // SAFETY: verified title slow waiter returns completion in AL.
        let slow_wait: extern "system" fn(usize, u32, u64) -> u64 =
            unsafe { std::mem::transmute(SLOW_WAIT.load(Ordering::Relaxed)) };
        slow_wait(l, t, obs)
    });
}

/// Bounded 2048-slot Vyukov MPMC queue pop matching `0x4D9DA60`, adding `PAUSE` on contention retries.
#[inline]
extern "system" fn mpmc_pop_hook(queue: usize) -> u64 {
    // SAFETY: `queue` layout verified at `0x4D9DA60`.
    let dequeue_pos = unsafe { &*((queue + 0x04) as *const std::sync::atomic::AtomicU32) };
    let seqs = (queue + 0x08) as *const std::sync::atomic::AtomicU32;
    let items = (queue + 0x2008) as *const u64;

    let mut pos = dequeue_pos.load(Ordering::Relaxed);
    loop {
        let idx = (pos & MPMC_RING_MASK) as usize;
        // SAFETY: `idx < 2048`.
        let seq_cell = unsafe { &*seqs.add(idx) };
        let expected = pos.wrapping_add(1);
        let seq = seq_cell.load(Ordering::Acquire);
        let diff = seq.wrapping_sub(expected) as i32;
        if diff == 0 {
            match dequeue_pos.compare_exchange_weak(
                pos,
                expected,
                Ordering::AcqRel,
                Ordering::Relaxed,
            ) {
                Ok(_) => {
                    // SAFETY: slot `idx` is exclusively claimed by this consumer until `seq_cell` store.
                    let item = unsafe { *items.add(idx) };
                    seq_cell.store(pos.wrapping_add(MPMC_RING_STRIDE), Ordering::Release);
                    return item;
                }
                Err(new_pos) => {
                    std::hint::spin_loop();
                    pos = new_pos;
                }
            }
        } else if diff < 0 {
            return 0;
        } else {
            std::hint::spin_loop();
            pos = dequeue_pos.load(Ordering::Relaxed);
        }
    }
}

#[inline]
fn binary_gcd_u64(mut u: u64, mut v: u64) -> u64 {
    if u == 0 {
        return v;
    }
    if v == 0 {
        return u;
    }
    let shift = (u | v).trailing_zeros();
    u >>= u.trailing_zeros();
    loop {
        v >>= v.trailing_zeros();
        if u > v {
            std::mem::swap(&mut u, &mut v);
        }
        v -= u;
        if v == 0 {
            return u << shift;
        }
    }
}

#[inline]
fn frameheap_lcm_exact(table_align: u64, caller_align: u64) -> Option<u64> {
    if table_align == 0 || caller_align == 0 {
        return None;
    }
    if table_align.is_power_of_two()
        && caller_align.is_power_of_two()
        && (table_align.trailing_zeros() + caller_align.trailing_zeros() < 64)
    {
        return Some(table_align.max(caller_align));
    }
    if table_align == 0x30 && caller_align.is_power_of_two() && caller_align <= (1u64 << 57) {
        return Some(if caller_align <= 16 { 0x30 } else { caller_align * 3 });
    }
    let g = binary_gcd_u64(table_align, caller_align);
    let lcm = table_align.wrapping_mul(caller_align) / g;
    (lcm != 0).then_some(lcm)
}

#[inline]
fn rem_fast_u64(x: u64, align: u64) -> u64 {
    if align.is_power_of_two() {
        x & (align - 1)
    } else if align == 0x30 {
        x % 0x30
    } else if align == 0x60 {
        x % 0x60
    } else if align == 0xC0 {
        x % 0xC0
    } else {
        x % align
    }
}

#[inline]
fn frameheap_align_up_exact(off: u64, delta: u64, align: u64) -> u64 {
    let sum = delta.wrapping_add(off);
    if rem_fast_u64(sum, align) == 0 {
        off
    } else {
        let a = align.wrapping_add(sum).wrapping_sub(1);
        let b = align.wrapping_add(off).wrapping_sub(1);
        b.wrapping_sub(rem_fast_u64(a, align))
    }
}

#[inline]
fn frameheap_align_down_exact(off: u64, delta: u64, align: u64) -> u64 {
    let sum = delta.wrapping_add(off);
    off.wrapping_sub(rem_fast_u64(sum, align))
}

#[inline]
fn frameheap_bump_cas(
    state_slot: &std::sync::atomic::AtomicU64,
    size32: u32,
    is_reverse: bool,
    delta: u64,
    lcm: u64,
) -> Option<u32> {
    let mut state = state_slot.load(Ordering::Relaxed);
    if !is_reverse {
        loop {
            let low32 = state as u32 as u64;
            let high32 = (state >> 32) as u32;
            let aligned = frameheap_align_up_exact(low32, delta, lcm) as u32;
            let end = aligned.wrapping_add(size32);
            if (end as i32) > (high32 as i32) {
                return None;
            }
            let next = (end as i32 as i64 as u64) | (state & 0xFFFF_FFFF_0000_0000);
            match state_slot.compare_exchange_weak(
                state,
                next,
                Ordering::AcqRel,
                Ordering::Relaxed,
            ) {
                Ok(_) => return Some(aligned),
                Err(cur) => {
                    std::hint::spin_loop();
                    state = cur;
                }
            }
        }
    } else {
        loop {
            let top = ((state >> 32) as u32).wrapping_sub(size32) & 0xFFFF_FF80;
            let aligned = frameheap_align_down_exact(top as u64, delta, lcm) as u32;
            if (state as i32) > (aligned as i32) {
                return None;
            }
            let next = (state as i32 as i64 as u64) | ((aligned as u64) << 32);
            match state_slot.compare_exchange_weak(
                state,
                next,
                Ordering::AcqRel,
                Ordering::Relaxed,
            ) {
                Ok(_) => return Some(aligned),
                Err(cur) => {
                    std::hint::spin_loop();
                    state = cur;
                }
            }
        }
    }
}

#[cold]
#[inline(never)]
fn frameheap_fallback(size: u64, reverse: u64, class: u64, align: u64, heap: u64) -> u64 {
    let trampoline = FRAMEHEAP_ALLOC_ORIG.load(Ordering::Acquire);
    assert_ne!(trampoline, 0, "missing frameheap trampoline");
    // SAFETY: installed before title execution with the stock five-argument ABI.
    let original: extern "system" fn(u64, u64, u64, u64, u64) -> u64 =
        unsafe { std::mem::transmute(trampoline) };
    original(size, reverse, class, align, heap)
}

extern "system" fn frameheap_alloc_hook(
    size: u64,
    is_reverse: u64,
    class_idx: u64,
    caller_align: u64,
    heap_idx: u64,
) -> u64 {
    let class = (class_idx as u32) as usize;
    // SAFETY: `frameheap_align_table` holds `u64` alignment entries indexed by `class_idx`.
    let table_align =
        unsafe { *((FRAMEHEAP_ALIGN_TABLE.load(Ordering::Relaxed) + class * 8) as *const u64) };
    let Some(lcm) = frameheap_lcm_exact(table_align, caller_align) else {
        return frameheap_fallback(size, is_reverse, class_idx, caller_align, heap_idx);
    };

    let heap = (heap_idx as u32) as usize;
    // SAFETY: `g_frameheap` arrays are indexed by `heap_idx` (`u32`).
    let (delta, heap_base, state_slot) = unsafe {
        let bias = *((FRAMEHEAP_BIAS.load(Ordering::Relaxed) + heap * 4) as *const u32) as u64;
        let heap_base = *((FRAMEHEAP_BASE.load(Ordering::Relaxed) + heap * 8) as *const u64);
        let buf_base = *((FRAMEHEAP_BUFFERS.load(Ordering::Relaxed)
            + heap * FRAMEHEAP_BUFFER_STRIDE.load(Ordering::Relaxed))
            as *const u64);
        let state_slot = &*((FRAMEHEAP_STATE.load(Ordering::Relaxed) + heap * 8)
            as *const std::sync::atomic::AtomicU64);
        (
            bias.wrapping_add(heap_base).wrapping_sub(buf_base),
            heap_base,
            state_slot,
        )
    };

    match frameheap_bump_cas(state_slot, size as u32, (is_reverse as u8) != 0, delta, lcm) {
        Some(offset) => (offset as u64).wrapping_add(heap_base),
        None => frameheap_fallback(size, is_reverse, class_idx, caller_align, heap_idx),
    }
}

/// Installs the three, before the title runs and after every hook that
/// compares the lock's first bytes. `LARP_TTAS_SPINFIX=1` puts them in.
pub fn install(blake3_hex: &str, base: usize) {
    if !ttas_spinfix_enabled() {
        tracing::info!("hook: {TTAS_SPINFIX_OPT} off");
        return;
    }
    if blake3_hex != BUILD {
        tracing::warn!("hook: none for this build ({TTAS_SPINFIX_OPT})");
        return;
    }
    let fixes = SITES;
    if SPIN_CLAIMED.swap(true, Ordering::Relaxed) {
        return;
    }
    TID_OFFSET.store(fixes.tls_tid_at, Ordering::Relaxed);
    GET_TID.store(base + fixes.get_current_tid, Ordering::Relaxed);
    SLOW_WAIT.store(base + fixes.critical_slow_wait, Ordering::Relaxed);
    FRAMEHEAP_ALIGN_TABLE.store(base + fixes.frameheap_align_table, Ordering::Relaxed);
    FRAMEHEAP_BIAS.store(base + fixes.frameheap_bias, Ordering::Relaxed);
    FRAMEHEAP_BASE.store(base + fixes.frameheap_base, Ordering::Relaxed);
    FRAMEHEAP_BUFFERS.store(base + fixes.frameheap_buffers, Ordering::Relaxed);
    FRAMEHEAP_STATE.store(base + fixes.frameheap_state, Ordering::Relaxed);
    FRAMEHEAP_BUFFER_STRIDE.store(fixes.frameheap_buffer_stride, Ordering::Relaxed);
    TLS_INDEX.store(
        larp_loader::title_tls_index().unwrap_or(u32::MAX),
        Ordering::Release,
    );

    // SAFETY: known mapped image, before title execution. State is published above.
    let [lock_ok, mpmc_ok, heap_ok] = unsafe { install_spin_sites(base, &fixes, &FRAMEHEAP_ALLOC_ORIG) };
    match (&lock_ok, &mpmc_ok, &heap_ok) {
        (Ok(()), Ok(()), Ok(())) => tracing::info!(
            "hook: {TTAS_SPINFIX_OPT} active (0x{:x} TTAS lock, 0x{:x} MPMC pause, 0x{:x} DIV-free frameheap)",
            fixes.critical_lock.rva,
            fixes.mpmc_pop.rva,
            fixes.frameheap_alloc.rva
        ),
        _ => tracing::warn!(
            "hook: {TTAS_SPINFIX_OPT} partial status: lock={lock_ok:?}, mpmc={mpmc_ok:?}, frameheap={heap_ok:?}"
        ),
    }
}

/// Each loader call compares its own exact entry bytes before writing. A mismatch
/// returns OtherCode for that site and leaves the other two independent.
///
/// # Safety
/// The three sites must be mapped and idle. Publish the hook state and the
/// frameheap trampoline slot before allowing any title code to run.
unsafe fn install_spin_sites(
    base: usize,
    fixes: &SpinFixes,
    original: &AtomicUsize,
) -> [Result<(), larp_loader::DetourError>; 3] {
    // SAFETY: mapped title sites with matching hook signatures, as required above.
    unsafe {
        [
            larp_loader::replace(
                base + fixes.critical_lock.rva,
                fixes.critical_lock.entry,
                critical_lock_hook as *const () as usize,
            ),
            larp_loader::replace(
                base + fixes.mpmc_pop.rva,
                fixes.mpmc_pop.entry,
                mpmc_pop_hook as *const () as usize,
            ),
            larp_loader::detour(
                base + fixes.frameheap_alloc.rva,
                fixes.frameheap_alloc.entry,
                fixes.frameheap_alloc.rip_relative,
                frameheap_alloc_hook as *const () as usize,
                original,
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[repr(C, align(64))]
    struct Lock([AtomicU64; 4]);

    #[test]
    fn the_lock_excludes_recurses_and_waits() {
        // owner +0, depth +10h, spin count +1Ch.
        let lock = Lock([AtomicU64::new(CS_FREE_OWNER), AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(8 << 32)]);
        let at = &raw const lock as usize;
        let mut shared = 0u64;
        let count = &raw mut shared as usize;
        std::thread::scope(|s| {
            for tid in 1..=4u32 {
                s.spawn(move || {
                    let slow = |_: usize, _: u32, _: u64| {
                        std::thread::yield_now();
                        0
                    };
                    for _ in 0..50_000 {
                        acquire_critical_section_ttas(at, tid, slow);
                        acquire_critical_section_ttas(at, tid, slow);
                        unsafe {
                            assert_eq!(((at + 0x10) as *const u32).read(), 2);
                            *(count as *mut u64) += 1;
                            ((at + 0x10) as *mut u32).write(0);
                            (*(at as *const AtomicU64)).store(CS_FREE_OWNER, Ordering::Release);
                        }
                    }
                });
            }
        });
        assert_eq!(shared, 200_000);
    }

    #[test]
    fn the_queue_gives_each_item_once() {
        let mut queue = vec![0u64; (0x2008 + 2048 * 8) / 8 + 1];
        let at = queue.as_mut_ptr() as usize;
        for i in 0..1500u32 {
            unsafe {
                ((at + 8 + i as usize * 4) as *mut u32).write(i + 1);
                ((at + 0x2008 + i as usize * 8) as *mut u64).write(u64::from(i) + 1);
            }
        }
        let sum: u64 = std::thread::scope(|s| {
            let all: Vec<_> = (0..4)
                .map(|_| {
                    s.spawn(move || {
                        let mut sum = 0;
                        loop {
                            match mpmc_pop_hook(at) {
                                0 => return sum,
                                item => sum += item,
                            }
                        }
                    })
                })
                .collect();
            all.into_iter().map(|t| t.join().unwrap()).sum()
        });
        assert_eq!(sum, 1500 * 1501 / 2);
        drop(queue);
    }

    #[test]
    fn frame_heap_places_as_the_title_does() {
        // The title's own arithmetic: Euclid's LCM, then the rounded offset.
        fn gcd(a: u64, b: u64) -> u64 {
            if b == 0 { a } else { gcd(b, a % b) }
        }
        for table in [1, 16, 0x30, 0x60, 0xC0, 256, 0x1000, 0x10000] {
            for caller in [1, 4, 16, 0x30, 64, 256, 0x10000] {
                let lcm = table * caller / gcd(table, caller);
                assert_eq!(frameheap_lcm_exact(table, caller), Some(lcm));
                for off in [0u64, 1, 0x7F, 0x80, 0x1234, 0xF_FFFF] {
                    for delta in [0u64, 0x20, 0x130] {
                        let sum = off + delta;
                        assert_eq!(frameheap_align_up_exact(off, delta, lcm), sum.div_ceil(lcm) * lcm - delta);
                        if sum % lcm <= off {
                            assert_eq!(frameheap_align_down_exact(off, delta, lcm), sum / lcm * lcm - delta);
                        }
                    }
                }
            }
        }
        assert_eq!(frameheap_lcm_exact(0, 16), None);
        let state = AtomicU64::new(0x1000 << 32);
        assert_eq!(frameheap_bump_cas(&state, 0x100, false, 0, 256), Some(0));
        assert_eq!(frameheap_bump_cas(&state, 0x100, false, 0, 256), Some(0x100));
        assert_eq!(frameheap_bump_cas(&state, 0x100, true, 0, 256), Some(0xF00));
        assert_eq!(frameheap_bump_cas(&state, 0x2000, false, 0, 256), None);
    }
}
