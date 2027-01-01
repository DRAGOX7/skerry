//! Windows' own components, for threads that work in the background.

use std::sync::Once;
use windows::Win32::System::Com::{CoIncrementMTAUsage, CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

/// Runs work that needs them. When the last such thread ends, Windows would unload the components they used, while this program
/// still remembers where they were. So the first one makes them stay.
pub fn with<T>(work: impl FnOnce() -> T) -> Option<T> {
    static STAY: Once = Once::new();
    unsafe {
        STAY.call_once(|| { let _ = CoIncrementMTAUsage(); });
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() { return None; }
        let r = work();
        CoUninitialize();
        Some(r)
    }
}

#[cfg(test)]
mod tests {
    /// Asks for one from a thread that ends, then uses it again.
    #[test]
    fn components_stay_after_the_thread_that_asked() {
        for _ in 0..20 {
            let year = || windows::Globalization::Calendar::new().unwrap().Year().unwrap();
            assert!(std::thread::spawn(move || super::with(year)).join().unwrap().unwrap() > 1000);
            assert!(year() > 1000);
        }
    }
}
