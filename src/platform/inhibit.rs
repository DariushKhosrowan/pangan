//! Idle-inhibit during focus sessions, so the screen does not lock/sleep.
//! Linux: logind `org.freedesktop.login1.Manager.Inhibit` via zbus.
//! Windows: `SetThreadExecutionState`.
//! macOS: `caffeinate -d` subprocess.

/// Guard that keeps an inhibit active until dropped.
pub struct InhibitGuard {
    #[cfg(target_os = "linux")]
    _fd: Option<zbus::zvariant::OwnedFd>,
    #[cfg(target_os = "windows")]
    _dummy: (),
    #[cfg(target_os = "macos")]
    _assertion: Option<macos_io_assertion::IOAssertionHandle>,
}

/// Acquire an idle-inhibit. Returns `None` if unavailable (harmless).
pub fn acquire() -> Option<InhibitGuard> {
    #[cfg(target_os = "linux")]
    {
        use zbus::blocking::Connection;
        let conn = Connection::system().ok()?;
        let reply = conn
            .call_method(
                Some("org.freedesktop.login1"),
                "/org/freedesktop/login1",
                Some("org.freedesktop.login1.Manager"),
                "Inhibit",
                &("sleep", "پنگان", "نشست کار ژرف روان است", "block"),
            )
            .ok()?;
        let fd: zbus::zvariant::OwnedFd = reply.body().deserialize().ok()?;
        Some(InhibitGuard { _fd: Some(fd) })
    }

    #[cfg(target_os = "windows")]
    {
        #[link(name = "powrprof")]
        extern "system" {
            fn SetThreadExecutionState(es_flags: u32) -> u32;
        }
        const ES_CONTINUOUS: u32 = 0x8000_0000;
        const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
        unsafe {
            SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
        }
        Some(InhibitGuard { _dummy: () })
    }

    #[cfg(target_os = "macos")]
    {
        // Pure-Rust IOKit power assertion — no `caffeinate` subprocess.
        macos_io_assertion::acquire_prevent_display_sleep().map(|h| InhibitGuard {
            _assertion: Some(h),
        })
    }

    // Mobile: no idle-inhibit API; nothing to do. Present so the guard type
    // and function remain defined (and the library stays compilable) on
    // Android/iOS targets.
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        None
    }
}

impl Drop for InhibitGuard {
    fn drop(&mut self) {
        #[cfg(target_os = "windows")]
        {
            #[link(name = "powrprof")]
            extern "system" {
                fn SetThreadExecutionState(es_flags: u32) -> u32;
            }
            const ES_CONTINUOUS: u32 = 0x8000_0000;
            unsafe {
                SetThreadExecutionState(ES_CONTINUOUS);
            }
        }
        #[cfg(target_os = "macos")]
        {
            if let Some(h) = self._assertion.take() {
                macos_io_assertion::release_prevent_display_sleep(h);
            }
        }
        // Linux: dropping the OwnedFd releases the logind inhibit.
    }
}

/// IOKit power-assertion FFI (macOS). Replaces the `caffeinate -d`
/// subprocess with a direct, pure-Rust call into IOKit's
/// `IOPMAssertionCreateWithName` / `IOPMAssertionRelease` API.
#[cfg(target_os = "macos")]
mod macos_io_assertion {
    use std::ffi::CString;

    /// Opaque handle to an active power assertion.
    pub struct IOAssertionHandle {
        id: u32,
    }

    #[link(name = "IOKit.framework")]
    extern "C" {
        fn IOPMAssertionCreateWithName(
            assertion_type: *const i8,
            level: u32,
            name: *const i8,
            id: *mut u32,
        ) -> i32;
        fn IOPMAssertionRelease(id: u32) -> i32;
    }

    /// `kIOPMAssertionTypePreventUserIdleDisplaySleep` — keeps the display
    /// awake and the user session unlocked during a focus block.
    const ASSERTION_TYPE: &[u8] = b"PreventUserIdleDisplaySleep\0";

    pub fn acquire_prevent_display_sleep() -> Option<IOAssertionHandle> {
        let c_type = CString::new(ASSERTION_TYPE).ok()?;
        let c_name = CString::new("Pangan focus session").ok()?;
        let mut id: u32 = 0;
        // kIOPMAssertionLevelOn = 255.
        let rc =
            unsafe { IOPMAssertionCreateWithName(c_type.as_ptr(), 255, c_name.as_ptr(), &mut id) };
        if rc == 0 && id != 0 {
            Some(IOAssertionHandle { id })
        } else {
            None
        }
    }

    pub fn release_prevent_display_sleep(h: IOAssertionHandle) {
        unsafe {
            IOPMAssertionRelease(h.id);
        }
    }
}
