#[cfg(target_os = "macos")]
pub(super) fn thread_ns() -> u64 {
    unsafe extern "C" {
        fn clock_gettime_nsec_np(clock: u32) -> u64;
    }
    // SAFETY: Darwin's CLOCK_THREAD_CPUTIME_ID from <time.h>. This
    // reads a supported clock on the calling thread with no pointers.
    unsafe { clock_gettime_nsec_np(16) }
}

#[cfg(not(target_os = "macos"))]
pub(super) fn thread_ns() -> u64 {
    panic!("--cpu needs macOS");
}
