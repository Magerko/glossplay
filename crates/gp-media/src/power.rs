//! Keeps the screen and the computer from going to sleep while a video is watched.
//!
//! Glossplay draws mpv's frames into its own OpenGL surface (`vo=libmpv`), so mpv has no window
//! of its own. mpv inhibits the screensaver in `w32_common.c` (the windowed VO) on
//! `VOCTRL_KILL_SCREENSAVER`; the `vo_libmpv` driver never handles that control and has no
//! `wakeup` either, so with `vo=libmpv` mpv never asks the OS to stay awake at all. The idle
//! timer of the desktop is left to run, and after a few minutes the screen blanks and the
//! computer sleeps, as if nobody were there. Each platform holds that timer off its own way.

/// Asks the system to keep the display on (`true`) or to stop asking (`false`).
///
/// The call is cheap and idempotent: a value equal to the last one changes nothing, so it is
/// safe to call every frame. On Windows the request belongs to the calling thread, so call it
/// from one that stays alive for as long as playback lasts — the UI thread.
pub fn keep_awake(on: bool) {
    imp::set(on);
}

#[cfg(windows)]
mod imp {
    use std::cell::Cell;
    use windows_sys::Win32::System::Power::{
        ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
    };

    thread_local! {
        /// What this thread last asked for, so the same request is not repeated every frame.
        static HELD: Cell<Option<bool>> = const { Cell::new(None) };
    }

    pub fn set(on: bool) {
        HELD.with(|held| {
            if held.get() == Some(on) {
                return;
            }
            // ES_DISPLAY_REQUIRED keeps the display on, ES_SYSTEM_REQUIRED keeps the computer
            // from sleeping; ES_CONTINUOUS makes them hold until they are cleared again.
            let flags = if on {
                ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED
            } else {
                ES_CONTINUOUS
            };
            if unsafe { SetThreadExecutionState(flags) } != 0 {
                held.set(Some(on));
            }
        });
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::cell::Cell;
    use std::ffi::{CString, c_char, c_void};

    type IoReturn = i32;
    type AssertionId = u32;
    /// `kIOPMAssertionLevelOn`.
    const ASSERTION_LEVEL_ON: u32 = 255;
    /// `kCFStringEncodingUTF8`.
    const CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;

    #[allow(non_snake_case)]
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithCString(
            alloc: *const c_void,
            c_str: *const c_char,
            encoding: u32,
        ) -> *const c_void;
        fn CFRelease(cf: *const c_void);
    }

    #[allow(non_snake_case)]
    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOPMAssertionCreateWithName(
            assertion_type: *const c_void,
            level: u32,
            name: *const c_void,
            id: *mut AssertionId,
        ) -> IoReturn;
        fn IOPMAssertionRelease(id: AssertionId) -> IoReturn;
    }

    thread_local! {
        static HELD: Cell<Option<AssertionId>> = const { Cell::new(None) };
    }

    /// A `CFString` that `drop_cf` frees; null when the string could not be made.
    fn cfstring(s: &str) -> *const c_void {
        let Ok(c) = CString::new(s) else {
            return std::ptr::null();
        };
        unsafe { CFStringCreateWithCString(std::ptr::null(), c.as_ptr(), CF_STRING_ENCODING_UTF8) }
    }

    unsafe fn drop_cf(s: *const c_void) {
        if !s.is_null() {
            unsafe { CFRelease(s) };
        }
    }

    pub fn set(on: bool) {
        HELD.with(|held| match (on, held.get()) {
            (true, None) => {
                let (kind, name) = (
                    cfstring("PreventUserIdleDisplaySleep"),
                    cfstring("Glossplay is playing a video"),
                );
                if kind.is_null() || name.is_null() {
                    unsafe {
                        drop_cf(kind);
                        drop_cf(name);
                    }
                    return;
                }
                let mut id: AssertionId = 0;
                let rc =
                    unsafe { IOPMAssertionCreateWithName(kind, ASSERTION_LEVEL_ON, name, &mut id) };
                unsafe {
                    drop_cf(kind);
                    drop_cf(name);
                }
                if rc == 0 {
                    held.set(Some(id));
                }
            }
            (false, Some(id)) => {
                unsafe { IOPMAssertionRelease(id) };
                held.set(None);
            }
            _ => {}
        });
    }
}

/// Linux and the BSDs: the session D-Bus `org.freedesktop.ScreenSaver` service, which both
/// X11 and Wayland desktops run. GNOME answers as `org.gnome.ScreenSaver`; the freedesktop name
/// is tried at both object paths its implementations use.
#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use std::sync::atomic::{AtomicU8, Ordering};
    use std::sync::{Mutex, OnceLock};
    use zbus::blocking::{Connection, Proxy};

    struct Hold {
        proxy: Proxy<'static>,
        cookie: u32,
    }

    #[derive(Default)]
    struct Slot {
        hold: Option<Hold>,
    }

    fn slot() -> &'static Mutex<Slot> {
        static SLOT: OnceLock<Mutex<Slot>> = OnceLock::new();
        SLOT.get_or_init(|| Mutex::new(Slot::default()))
    }

    /// The last request, so the per-frame call is one atomic read and nothing else. The D-Bus
    /// work (and, on a desktop without the service, the failed attempt) happens only when the
    /// value changes. 0 is "not asked yet", 1 off, 2 on.
    static LAST: AtomicU8 = AtomicU8::new(0);

    const CANDIDATES: &[(&str, &str, &str)] = &[
        (
            "org.freedesktop.ScreenSaver",
            "/org/freedesktop/ScreenSaver",
            "org.freedesktop.ScreenSaver",
        ),
        (
            "org.freedesktop.ScreenSaver",
            "/ScreenSaver",
            "org.freedesktop.ScreenSaver",
        ),
        (
            "org.gnome.ScreenSaver",
            "/org/gnome/ScreenSaver",
            "org.gnome.ScreenSaver",
        ),
    ];

    fn open() -> Option<Hold> {
        let conn = Connection::session().ok()?;
        for (dest, path, iface) in CANDIDATES {
            let proxy = match Proxy::new_owned(conn.clone(), *dest, *path, *iface) {
                Ok(p) => p,
                Err(_) => continue,
            };
            let cookie: u32 = match proxy.call("Inhibit", &("Glossplay", "Playing a video")) {
                Ok(c) => c,
                Err(_) => continue,
            };
            return Some(Hold { proxy, cookie });
        }
        None
    }

    pub fn set(on: bool) {
        let want = if on { 2 } else { 1 };
        if LAST.load(Ordering::Relaxed) == want {
            return;
        }
        LAST.store(want, Ordering::Relaxed);
        let mut slot = slot().lock().unwrap_or_else(|e| e.into_inner());
        if on {
            if slot.hold.is_none() {
                slot.hold = open();
            }
        } else if let Some(hold) = slot.hold.take() {
            let _ = hold.proxy.call_method("UnInhibit", &hold.cookie);
        }
    }
}

/// Anything else (wasm and the like): nothing to hold off, so this is a quiet no-op.
#[cfg(not(any(windows, unix)))]
mod imp {
    pub fn set(_on: bool) {}
}
