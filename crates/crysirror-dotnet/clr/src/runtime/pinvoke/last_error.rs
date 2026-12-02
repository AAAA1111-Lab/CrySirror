//! Capture the native thread's error slot directly at the call boundary. The
//! managed cached value is separate: calls without SetLastError do not update it.

pub(super) const AVAILABLE: bool = cfg!(any(
    windows,
    target_os = "linux",
    target_os = "android",
    target_vendor = "apple",
    target_os = "freebsd",
    target_os = "dragonfly",
    target_os = "netbsd",
    target_os = "openbsd"
));

#[cfg(any(target_os = "linux", target_os = "android"))]
unsafe extern "C" {
    #[cfg_attr(target_os = "linux", link_name = "__errno_location")]
    #[cfg_attr(target_os = "android", link_name = "__errno")]
    fn errno_slot() -> *mut i32;
}

#[cfg(any(
    target_vendor = "apple",
    target_os = "freebsd",
    target_os = "dragonfly"
))]
unsafe extern "C" {
    #[link_name = "__error"]
    fn errno_slot() -> *mut i32;
}

#[cfg(any(target_os = "netbsd", target_os = "openbsd"))]
unsafe extern "C" {
    #[link_name = "__errno"]
    fn errno_slot() -> *mut i32;
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLastError() -> u32;
    fn SetLastError(error: u32);
}

#[inline]
pub(super) unsafe fn clear() { unsafe {
    #[cfg(any(
        target_os = "linux",
        target_os = "android",
        target_vendor = "apple",
        target_os = "freebsd",
        target_os = "dragonfly",
        target_os = "netbsd",
        target_os = "openbsd"
    ))]
    {
        *errno_slot() = 0;
    }
    #[cfg(windows)]
    {
        SetLastError(0);
    }
}}

#[inline]
pub(super) unsafe fn capture() -> i32 { unsafe {
    #[cfg(any(
        target_os = "linux",
        target_os = "android",
        target_vendor = "apple",
        target_os = "freebsd",
        target_os = "dragonfly",
        target_os = "netbsd",
        target_os = "openbsd"
    ))]
    {
        return *errno_slot();
    }
    #[cfg(windows)]
    {
        return GetLastError() as i32;
    }
    #[allow(unreachable_code)]
    0
}}
