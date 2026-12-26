//! Veyr, 2026-12-24: from larp-more-better 0.8.1 (GPL-3.0-or-later).
//!
//! A take from one of the title's element pools that comes back empty
//! instead of trapping.
//!
//! The take (title+0xC32580) pops the pool's lock-free free list and makes
//! an element in the slot. When the list is empty (head 0x1FFFE) or the
//! pool's storage was never made (its allocation came back null at boot),
//! it runs `int3` at title+0xC32642 and the process dies with
//! `0x80000003`. Its other way out, taken when the key it is asked for is
//! not known, returns 0, and every caller already checks for that: the
//! four calls (title+0x665418, +0x6655F4, +0x1BD8CCD, +0x549D228) test the
//! result before they touch it, and the one that hands it on
//! (title+0x1BD8C90) has a caller (+0x1BD8C2A) that tests it too. So the
//! trap is made a jump to that return, and the take is detoured to count
//! the empty returns that met a full or unbacked pool, said at the 1st,
//! 2nd, 4th, 8th and so on, with the pool's count and elements in use.
//!
//! Always on for the build it knows; nothing is placed unless both sites
//! hold the bytes the table says.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use larp_game::hooks::PoolFull;

struct At {
    base: usize,
    p: PoolFull,
}

static AT: OnceLock<At> = OnceLock::new();
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static EMPTY_TAKES: AtomicU64 = AtomicU64::new(0);

type Take = extern "system" fn(u32, usize, *const usize, usize, u32) -> usize;

/// The pool's header as the take reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Header {
    storage: usize,
    count: u32,
    in_use: u32,
    head: u32,
}

/// Why a take came back empty, when the pool is the reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Why {
    Full { count: u32, in_use: u32 },
    Unbacked { count: u32 },
}

impl Why {
    fn of(h: Header, empty: u32) -> Option<Self> {
        if h.storage == 0 {
            Some(Self::Unbacked { count: h.count })
        } else if h.head == empty {
            Some(Self::Full { count: h.count, in_use: h.in_use })
        } else {
            None
        }
    }

    fn text(self) -> String {
        match self {
            Self::Full { count, in_use } => format!("every element taken ({in_use} in use of {count})"),
            Self::Unbacked { count } => format!("the pool's storage for {count} elements was never made"),
        }
    }
}

/// Whether the `n`th empty take (from 1) is said: 1, 2, 4, 8 and so on.
fn said(n: u64) -> bool {
    n.is_power_of_two()
}

/// The header of the pool the title's global at `global` points at, or
/// `None` before the pool is made.
///
/// # Safety
/// `global` is a readable pointer-sized global, and a pool it points at has
/// the layout `p` gives.
unsafe fn header(global: usize, p: &PoolFull) -> Option<Header> {
    let pool = unsafe { (global as *const usize).read_volatile() };
    if pool == 0 {
        return None;
    }
    let u32_at = |offset: usize| unsafe { ((pool + offset) as *const u32).read_volatile() };
    Some(Header {
        storage: unsafe { ((pool + p.storage_at) as *const usize).read_volatile() },
        count: u32_at(p.count_at),
        in_use: u32_at(p.in_use_at),
        head: u32_at(p.head_at),
    })
}

fn note_empty() {
    let Some(at) = AT.get() else { return };
    let Some(h) = (unsafe { header(at.base + at.p.pool, &at.p) }) else { return };
    let Some(why) = Why::of(h, at.p.empty) else { return };
    let n = EMPTY_TAKES.fetch_add(1, Ordering::Relaxed) + 1;
    if said(n) {
        tracing::warn!(
            "pool full: a take from the title's pool (title+{:#x}) came back empty instead of trapping at title+{:#x}: {}; {n} so far (said at 1, 2, 4, 8, ...)",
            at.p.pool,
            at.p.trap.rva + 7,
            why.text(),
        );
    }
}

extern "system" fn take(kind: u32, source: usize, key: *const usize, flag: usize, extra: u32) -> usize {
    let original: Take = unsafe { std::mem::transmute(ORIGINAL.load(Ordering::Acquire)) };
    let got = original(kind, source, key, flag, extra);
    if got == 0 && !key.is_null() && unsafe { key.read() } != 0 {
        note_empty();
    }
    got
}

/// What was placed.
#[derive(Debug, PartialEq, Eq)]
enum Placed {
    Nothing(String),
    TrapOnly(String),
    TrapAndCount,
}

/// Compares both sites, publishes [`AT`], turns the trap, then detours the
/// take; a byte that differs places nothing, and a failed detour keeps the
/// turned trap (it stands alone) without the count.
fn place(
    take_bytes: &[u8],
    trap_bytes: &[u8],
    p: &PoolFull,
    publish: impl FnOnce(),
    turn_trap: impl FnOnce() -> Result<(), String>,
    detour_take: impl FnOnce() -> Result<(), String>,
) -> Placed {
    if take_bytes != p.take.entry {
        return Placed::Nothing(format!("title+{:#x} (the take) is not the code the table names", p.take.rva));
    }
    if trap_bytes != p.trap.old {
        return Placed::Nothing(format!("title+{:#x} (the trap) is not the code the table names", p.trap.rva));
    }
    publish();
    if let Err(e) = turn_trap() {
        return Placed::Nothing(format!("the trap at title+{:#x} not turned: {e}", p.trap.rva + 7));
    }
    match detour_take() {
        Ok(()) => Placed::TrapAndCount,
        Err(e) => Placed::TrapOnly(format!("the take at title+{:#x} not detoured: {e}", p.take.rva)),
    }
}

/// Turns the pool take's trap into its empty return and counts the empty
/// takes, in the image at `base`, if it is the build the table is for.
/// Call before the title runs.
pub fn install(blake3_hex: &str, base: usize) {
    let Some(p) = larp_game::hooks::hooks(blake3_hex).and_then(|h| h.pool_full) else {
        tracing::debug!("hook: none for this build (pool full)");
        return;
    };
    let take_bytes = unsafe { std::slice::from_raw_parts((base + p.take.rva) as *const u8, p.take.entry.len()) };
    let trap_bytes = unsafe { std::slice::from_raw_parts((base + p.trap.rva) as *const u8, p.trap.old.len()) };
    let placed = place(
        take_bytes,
        trap_bytes,
        &p,
        || {
            let _ = AT.set(At { base, p });
        },
        || unsafe { larp_loader::patch(base + p.trap.rva, p.trap.old, p.trap.new) }.map_err(|e| e.to_string()),
        || {
            unsafe { larp_loader::detour(base + p.take.rva, p.take.entry, p.take.rip_relative, take as *const () as usize, &ORIGINAL) }
                .map_err(|e| e.to_string())
        },
    );
    match placed {
        Placed::TrapAndCount => tracing::info!(
            "hook: a full pool's take returns empty instead of trapping at title+{:#x}; empty takes are counted",
            p.trap.rva + 7
        ),
        Placed::TrapOnly(why) => tracing::warn!(
            "hook: a full pool's take returns empty instead of trapping at title+{:#x}, but {why}; empty takes are not counted",
            p.trap.rva + 7
        ),
        Placed::Nothing(why) => tracing::warn!("hook: {why}; a full pool's take still traps"),
    }
}
