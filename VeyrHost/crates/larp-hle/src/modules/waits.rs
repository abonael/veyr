//! The title's `Sleep`, passed to the host with the call's place in the
//! title noted for the frame's waits (`larp_gpu::framewaits`): its
//! polls sleep where its render thread ends a frame and where one of its
//! pools has run out, and only the place tells those apart.
#![allow(non_snake_case)]

use super::apu::workers;
use crate::{HleModule, hle_export, runtime};

/// `Sleep(ms)`: the return address is the place, and it is on the stack
/// only here, before any frame of ours.
#[unsafe(naked)]
extern "system" fn Sleep(_ms: u32) {
    core::arch::naked_asm!("mov rdx, [rsp]", "jmp {from}", from = sym sleep_from::<false>)
}

// Choose the entry point when registering imports. Regular Sleep calls
// have no audio bookkeeping, TLS lookups or extra timing checks.
#[unsafe(naked)]
extern "system" fn timed_Sleep(_ms: u32) {
    core::arch::naked_asm!("mov rdx, [rsp]", "jmp {from}", from = sym sleep_from::<true>)
}

/// `VEYR_POLL_US`: how long the title's shortest sleeps last, 100 to 2000
/// microseconds. Unset or 0 leaves them to Windows.
fn short_poll() -> Option<std::time::Duration> {
    static STEP: std::sync::OnceLock<Option<std::time::Duration>> = std::sync::OnceLock::new();
    *STEP.get_or_init(|| {
        let us: u64 = std::env::var("VEYR_POLL_US").ok()?.trim().parse().ok()?;
        (100..=2000).contains(&us).then(|| std::time::Duration::from_micros(us))
    })
}

/// `Sleep(ms)` called from `caller`.
extern "system" fn sleep_from<const TIMED: bool>(ms: u32, caller: usize) {
    // An offset past the image's end is a caller above the title, and
    // reads as one.
    let place = runtime::main_image()
        .and_then(|base| caller.checked_sub(base))
        .unwrap_or(0);
    // SAFETY: plain wait.
    let sleep = || match short_poll() {
        // Veyr: the title polls the end of its render frame with Sleep(1) and
        // Sleep(2). A host tick is coarser than the console's, so each poll
        // ends late. std sleeps on a high-resolution timer.
        Some(step) if !TIMED && matches!(ms, 1 | 2) => std::thread::sleep(step),
        _ => unsafe { windows_sys::Win32::System::Threading::Sleep(ms) },
    };
    larp_gpu::framewaits::title_sleep(place, ms, || {
        if TIMED {
            workers::timed_sleep(place, ms, sleep);
        } else {
            sleep();
        }
    });
}

pub(crate) fn module() -> HleModule {
    let mut export = hle_export!(Sleep);
    if workers::timing_enabled() {
        export.address = timed_Sleep as *const () as usize;
    }
    HleModule {
        name: "waits",
        dlls: &["kernel32.dll", "kernelbase.dll", "api-ms-win-core-synch-*"],
        exports: vec![export],
    }
}
