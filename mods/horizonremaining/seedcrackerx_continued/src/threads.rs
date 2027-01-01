//! What the mod's own threads have in common: how many the search may use, and that they step aside for the game.

/// How many threads a search uses at most, whatever the processor has: one unless the player asks for the fast search.
pub const GENTLE_THREADS: i32 = 1;
pub const FAST_THREADS: i32 = 2;

/// The threads of a search with that setting, never more than half of what the processor has.
pub fn search_threads(fast: bool) -> i32 {
    let half = std::thread::available_parallelism().map_or(1, |n| n.get() as i32 / 2);
    half.min(if fast { FAST_THREADS } else { GENTLE_THREADS }).max(1)
}

/// Puts the calling thread below the game's, so a search takes only time the game leaves over. Windows only; elsewhere the
/// thread keeps its priority.
pub fn lower_priority() {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentThread() -> *mut core::ffi::c_void;
            fn SetThreadPriority(thread: *mut core::ffi::c_void, priority: i32) -> i32;
        }
        const THREAD_PRIORITY_LOWEST: i32 = -2;
        // SAFETY: GetCurrentThread returns a pseudo handle that is always valid for the calling thread, and
        // SetThreadPriority only reads its two arguments.
        unsafe {
            SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST);
        }
    }
}
