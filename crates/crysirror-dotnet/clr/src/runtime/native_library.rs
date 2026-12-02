//! Checked ownership of native library handles. This is an OS facility, not a
//! promise that an arbitrary managed signature matches a platform calling ABI.

use std::ffi::CStr;
mod managed;
#[cfg(unix)]
use std::ffi::CString;
#[cfg(any(unix, windows))]
use std::ffi::{c_char, c_void};

pub(super) const AVAILABLE: bool = crate::platform::supports_dynamic_libraries();
pub(super) type NativeResult<T> = std::result::Result<T, String>;

#[derive(Debug)]
pub(super) struct NativeLibrary {
    #[cfg(any(unix, windows))]
    handle: usize,
    owned: bool,
}

impl NativeLibrary {
    pub(super) fn raw_handle(&self) -> usize {
        #[cfg(any(unix, windows))]
        { self.handle }
        #[cfg(not(any(unix, windows)))]
        { 0 }
    }
    /// Open exactly the named module using the operating system's loader.
    /// Callers own search/name policies and must validate the complete request
    /// before this operation: opening a library can run native constructors.
    pub(super) fn open(name: &str) -> NativeResult<Self> {
        validate_module_name(name)?;
        // CoreCLR PAL's FixLibCName maps the exact portable "libc" alias;
        // glibc's unversioned libc.so is a linker script, not a loadable ELF.
        let name = if name == "libc" && cfg!(all(target_os = "linux", target_env = "gnu")) { "libc.so.6" }
            else if name == "libc" && cfg!(target_vendor = "apple") { "/usr/lib/libc.dylib" }
            else if name == "libc" && cfg!(target_os = "freebsd") { "libc.so.7" }
            else if name == "libc" && cfg!(unix) { "libc.so" }
            else { name };
        #[cfg(unix)]
        {
            let name = CString::new(name).map_err(|_| "native module contains NUL")?;
            unsafe {
                let _ = dlerror();
                let handle = dlopen(name.as_ptr(), 2); // RTLD_NOW
                if handle.is_null() {
                    return Err(unix_error("native library could not be opened"));
                }
                Ok(Self {
                    handle: handle as usize,
                    owned: true,
                })
            }
        }
        #[cfg(windows)]
        {
            let wide = name.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
            let handle = unsafe { LoadLibraryW(wide.as_ptr()) };
            if handle.is_null() {
                return Err(std::io::Error::last_os_error().to_string());
            }
            Ok(Self {
                handle: handle as usize,
                owned: true,
            })
        }
        #[cfg(not(any(unix, windows)))]
        Err("native dynamic-library loading is unavailable on this target".into())
    }

    pub(super) fn current_process() -> NativeResult<Self> {
        #[cfg(unix)]
        unsafe {
            let _ = dlerror();
            let handle = dlopen(std::ptr::null(), 2);
            if handle.is_null() {
                return Err(unix_error("main process module unavailable"));
            }
            Ok(Self {
                handle: handle as usize,
                owned: true,
            })
        }
        #[cfg(windows)]
        {
            let handle = unsafe { GetModuleHandleW(std::ptr::null()) };
            if handle.is_null() {
                return Err(std::io::Error::last_os_error().to_string());
            }
            // GetModuleHandle does not acquire a loader reference. In
            // particular, never pass this borrowed handle to FreeLibrary.
            Ok(Self {
                handle: handle as usize,
                owned: false,
            })
        }
        #[cfg(not(any(unix, windows)))]
        Err("native process-symbol lookup is unavailable on this target".into())
    }

    pub(super) fn symbol(&self, name: &CStr) -> NativeResult<usize> {
        if name.to_bytes().is_empty() {
            return Err("native symbol name is empty".into());
        }
        #[cfg(unix)]
        unsafe {
            let _ = dlerror();
            let pointer = dlsym(self.handle as *mut c_void, name.as_ptr());
            let error = dlerror();
            if !error.is_null() {
                return Err(CStr::from_ptr(error).to_string_lossy().into_owned());
            }
            if pointer.is_null() {
                return Err(format!("native symbol {} is null", name.to_string_lossy()));
            }
            Ok(pointer as usize)
        }
        #[cfg(windows)]
        {
            let pointer = unsafe { GetProcAddress(self.handle as *mut c_void, name.as_ptr()) };
            if pointer.is_null() {
                return Err(std::io::Error::last_os_error().to_string());
            }
            Ok(pointer as usize)
        }
        #[cfg(not(any(unix, windows)))]
        Err("native symbol lookup is unavailable on this target".into())
    }
}

impl Drop for NativeLibrary {
    fn drop(&mut self) {
        if !self.owned {
            return;
        }
        #[cfg(unix)]
        unsafe {
            let _ = dlclose(self.handle as *mut c_void);
        }
        #[cfg(windows)]
        unsafe {
            let _ = FreeLibrary(self.handle as *mut c_void);
        }
    }
}

pub(super) fn validate_module_name(name: &str) -> NativeResult<()> {
    if name.is_empty() {
        return Err("native module name is empty".into());
    }
    if name.as_bytes().contains(&0) {
        return Err("native module name contains NUL".into());
    }
    Ok(())
}

#[cfg(unix)]
unsafe fn unix_error(fallback: &str) -> String { unsafe {
    let error = dlerror();
    if error.is_null() {
        fallback.to_owned()
    } else {
        CStr::from_ptr(error).to_string_lossy().into_owned()
    }
}}

#[cfg(unix)]
#[cfg_attr(
    all(
        any(target_os = "linux", target_os = "android"),
        not(target_env = "musl")
    ),
    link(name = "dl")
)]
unsafe extern "C" {
    fn dlopen(name: *const c_char, flags: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlerror() -> *const c_char;
    fn dlclose(handle: *mut c_void) -> i32;
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
    fn FreeLibrary(module: *mut c_void) -> i32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_names_are_rejected_without_a_loader_call() {
        for name in ["", "\0", "existing\0different", "路径\0.dll"] {
            assert!(validate_module_name(name).is_err());
            assert!(NativeLibrary::open(name).is_err());
        }
        for name in ["relative/module.so", "C:\\目录\\module.dll", "__Internal"] {
            assert!(validate_module_name(name).is_ok());
        }
    }

    #[cfg(all(unix, not(target_env = "musl")))]
    #[test]
    fn process_library_resolves_and_rejects_symbols() {
        let library = NativeLibrary::current_process().unwrap();
        let name = CString::new("strlen").unwrap();
        let address = library.symbol(&name).unwrap();
        let length: unsafe extern "C" fn(*const c_char) -> usize =
            unsafe { std::mem::transmute(address) };
        assert_eq!(unsafe { length(c"portable".as_ptr()) }, 8);
        assert!(library.symbol(c"").is_err());
        assert!(library
            .symbol(c"unity_clr_missing_symbol_b45b0843")
            .is_err());
    }
}
