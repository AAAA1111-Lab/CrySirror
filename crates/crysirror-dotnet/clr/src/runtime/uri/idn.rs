//! Bounded Unicode normalization and IDNA through the existing system-ICU
//! dependency. The URI parser itself never delegates to an external runtime.
use super::parser::Failure;
use crate::runtime::native_library::{self, NativeLibrary};
use std::ffi::{c_void, CString};
use std::sync::OnceLock;
type NResult<T> = std::result::Result<T, String>;
type Version = unsafe extern "C" fn(*mut u8);
type Normalizer = unsafe extern "C" fn(*mut i32) -> *const c_void;
type Normalize =
    unsafe extern "C" fn(*const c_void, *const u16, i32, *mut u16, i32,
        *mut i32) -> i32;
type IsNormalized =
    unsafe extern "C" fn(*const c_void, *const u16, i32, *mut i32) -> i8;
type Open = unsafe extern "C" fn(u32, *mut i32) -> *mut c_void;
type Close = unsafe extern "C" fn(*mut c_void);
type Convert =
    unsafe extern "C" fn(*const c_void, *const u16, i32, *mut u16, i32,
        *mut Info, *mut i32) -> i32;
type Lower = unsafe extern "C" fn(i32) -> i32;
#[repr(C)]
struct Info {
    size: i16,
    transitional: i8,
    reserved: i8,
    errors: u32,
    reserved2: i32,
    reserved3: i32,
}
impl Info {
    fn new() -> Self {
        Self {
            size: std::mem::size_of::<Self>() as i16,
            transitional: 0,
            reserved: 0,
            errors: 0,
            reserved2: 0,
            reserved3: 0,
        }
    }
}
struct Api {
    _libraries: Vec<NativeLibrary>,
    nfc: Normalizer,
    nfd: Normalizer,
    nfkc: Normalizer,
    nfkd: Normalizer,
    normalize: Normalize,
    is_normalized: IsNormalized,
    open: Open,
    close: Close,
    ascii: Convert,
    unicode: Convert,
    lower: Lower,
    description: String,
}
static API: OnceLock<NResult<Api>> = OnceLock::new();
unsafe fn symbol<T: Copy>(lib: &NativeLibrary, name: &str, suffix: &str)
    -> NResult<T> { unsafe {
    let name =
        CString::new(format!("{name}{suffix}")).map_err(|_|
                    "ICU symbol name")?;
    let pointer = lib.symbol(&name)?;
    if std::mem::size_of::<T>() != std::mem::size_of_val(&pointer) {
        return Err("ICU function pointer representation".into());
    }
    Ok(std::mem::transmute_copy(&pointer))
}}
fn candidate(common: &str, collation: &str, major: Option<u8>)
    -> NResult<Api> {
    native_library::validate_module_name(common)?;
    native_library::validate_module_name(collation)?;
    let a = NativeLibrary::open(common)?;
    let b = NativeLibrary::open(collation)?;
    let suffixes =
        if let Some(n) = major {
            vec![format!("_{n}")]
        } else {
            std::iter::once(String::new()).chain((54..=255).rev().map(|n|
                            format!("_{n}"))).collect()
        };
    for suffix in suffixes {
        let Ok(version) =
            (unsafe {
                    symbol::<Version>(&a, "u_getVersion", &suffix)
                }) else { continue; };
        let mut v = [0u8; 4];
        unsafe { version(v.as_mut_ptr()); }
        if v[0] < 54 || major.is_some_and(|m| m != v[0]) { continue; }
        let mut uv = [0u8; 4];
        unsafe {
            symbol::<Version>(&a, "u_getUnicodeVersion",
                        &suffix)?(uv.as_mut_ptr());
        }
        return unsafe {
                Ok(Api {
                        nfc: symbol(&a, "unorm2_getNFCInstance", &suffix)?,
                        nfd: symbol(&a, "unorm2_getNFDInstance", &suffix)?,
                        nfkc: symbol(&a, "unorm2_getNFKCInstance", &suffix)?,
                        nfkd: symbol(&a, "unorm2_getNFKDInstance", &suffix)?,
                        normalize: symbol(&a, "unorm2_normalize", &suffix)?,
                        is_normalized: symbol(&a, "unorm2_isNormalized", &suffix)?,
                        open: symbol(&a, "uidna_openUTS46", &suffix)?,
                        close: symbol(&a, "uidna_close", &suffix)?,
                        ascii: symbol(&a, "uidna_nameToASCII", &suffix)?,
                        unicode: symbol(&a, "uidna_nameToUnicode", &suffix)?,
                        lower: symbol(&a, "u_tolower", &suffix)?,
                        description: format!("system-icu {}.{}.{}; Unicode {}.{}.{}; NFC and UTS46; libraries {common} + {collation}",v[0],v[1],v[2],uv[0],uv[1],uv[2]),
                        _libraries: vec![a,b],
                    })
            };
    }
    Err("ICU >=54 version entry point is unavailable or mismatched".into())
}
fn load() -> NResult<Api> {
    if !native_library::AVAILABLE {
        return Err("this target has no dynamic ICU loader; URI Unicode provider is required".into());
    }
    match (std::env::var_os("UNITY_CLR_ICU_COMMON"),
            std::env::var_os("UNITY_CLR_ICU_COLLATION")) {
        (None, None) => (),
        (Some(a), Some(b)) => {
            let a =
                a.into_string().map_err(|_|
                            "ICU common provider name is not Unicode")?;
            let b =
                b.into_string().map_err(|_|
                            "ICU collation provider name is not Unicode")?;
            return candidate(&a, &b,
                        None).map_err(|e|
                        format!("configured ICU URI provider unavailable: {e}"));
        }
        _ =>
            return Err("UNITY_CLR_ICU_COMMON and UNITY_CLR_ICU_COLLATION must both be specified".into()),
    }
    let mut last = String::new();
    for n in (54..=100).rev() {
        let (a, b) =
            if cfg!(windows) {
                (format!("icuuc{n}.dll"), format!("icuin{n}.dll"))
            } else if cfg!(target_vendor="apple") {
                (format!("libicuuc.{n}.dylib"),
                    format!("libicui18n.{n}.dylib"))
            } else {
                (format!("libicuuc.so.{n}"), format!("libicui18n.so.{n}"))
            };
        match candidate(&a, &b, Some(n)) {
            Ok(api) => return Ok(api),
            Err(e) => last = e,
        }
    }
    let fallbacks: &[(&str, &str)] =
        if cfg!(windows) {
            &[("icuuc.dll", "icuin.dll"), ("icu.dll", "icu.dll")]
        } else if cfg!(target_vendor="apple") {
            &[("libicuuc.dylib", "libicui18n.dylib"),
                        ("/usr/lib/libicucore.A.dylib",
                            "/usr/lib/libicucore.A.dylib")]
        } else { &[("libicuuc.so", "libicui18n.so")] };
    for &(a, b) in fallbacks {
        match candidate(a, b, None) {
            Ok(api) => return Ok(api),
            Err(e) => last = e,
        }
    }
    Err(format!("system ICU URI Unicode provider unavailable: {last}"))
}
fn api() -> Result<&'static Api, Failure> {
    API.get_or_init(load).as_ref().map_err(|_| Failure::Provider)
}
pub(super) fn description() -> String {
    match API.get_or_init(load) {
        Ok(api) => api.description.clone(),
        Err(message) => message.clone(),
    }
}
fn bounded_buffer(n: i32) -> Result<Vec<u16>, Failure> {
    if !(0..=65519).contains(&n) { return Err(Failure::Format); }
    Ok(vec![0;n as usize])
}
pub(super) fn canonical_host(host: &str) -> Result<String, Failure> {
    if host.is_ascii() { return Ok(host.to_ascii_lowercase()); }
    let host =
        host.chars().filter(|c|
                    !matches!(*c,'\u{200e}'|'\u{200f}'|'\u{202a}'..='\u{202e}')).collect::<String>();
    if host.is_ascii() { return Ok(host.to_ascii_lowercase()); }
    let api = api()?;
    let input = host.encode_utf16().collect::<Vec<_>>();
    if input.len() > 65519 { return Err(Failure::Format); }
    let mut error = 0;
    let nfc = unsafe { (api.nfc)(&mut error) };
    if error > 0 || nfc.is_null() { return Err(Failure::Provider); }
    let required =
        unsafe {
            (api.normalize)(nfc, input.as_ptr(), input.len() as i32,
                std::ptr::null_mut(), 0, &mut error)
        };
    if error > 0 && error != 15 { return Err(Failure::Format); }
    let mut output = bounded_buffer(required)?;
    error = 0;
    let n =
        unsafe {
            (api.normalize)(nfc, input.as_ptr(), input.len() as i32,
                output.as_mut_ptr(), required, &mut error)
        };
    if error > 0 || n != required { return Err(Failure::Format); }
    let mut value = String::from_utf16(&output).map_err(|_| Failure::Format)?;
    // CoreCLR's URI host lowercasing is triggered by an ASCII uppercase
    // letter; fullwidth-only uppercase host spellings are preserved.
    if value.bytes().any(|c| c.is_ascii_uppercase()) {
        value =
            value.chars().map(|c|
                        char::from_u32(unsafe { (api.lower)(c as i32) } as
                                    u32).unwrap_or(c)).collect();
    }
    Ok(value)
}
struct Handle<'a> {
    api: &'a Api,
    value: *mut c_void,
}
impl Drop for Handle<'_> {
    fn drop(&mut self) { unsafe { (self.api.close)(self.value); } }
}
fn convert(host: &str, unicode: bool) -> Result<String, Failure> {
    let api = api()?;
    let input =
        host.chars().filter(|c|
                    !matches!(*c,'\u{200e}'|'\u{200f}'|'\u{202a}'..='\u{202e}')).collect::<String>();
    let input = input.encode_utf16().collect::<Vec<_>>();
    if input.len() > 65519 { return Err(Failure::Format); }
    let mut error = 0;
    // Nontransitional UTS46 with ContextJ checks; matches the fixed .NET8 ICU
    // profile. All Unicode data comes from the explicitly selected provider.
    let value = unsafe { (api.open)(8 | 16 | 32, &mut error) };
    if error > 0 || value.is_null() { return Err(Failure::Provider); }
    let handle = Handle { api, value };
    let call = if unicode { api.unicode } else { api.ascii };
    let mut info = Info::new();
    let required =
        unsafe {
            call(handle.value, input.as_ptr(), input.len() as i32,
                std::ptr::null_mut(), 0, &mut info, &mut error)
        };
    if error > 0 && error != 15 { return Err(Failure::Format); }
    if info.errors & !0x20 != 0 { return Err(Failure::Format); }
    let mut out = bounded_buffer(required)?;
    error = 0;
    info = Info::new();
    let n =
        unsafe {
            call(handle.value, input.as_ptr(), input.len() as i32,
                out.as_mut_ptr(), required, &mut info, &mut error)
        };
    if error > 0 || info.errors & !0x20 != 0 || n != required {
        return Err(Failure::Format);
    }
    let value = String::from_utf16(&out).map_err(|_| Failure::Format)?;
    if value.chars().any(|c| c.is_control() || "\\/?@#:[]".contains(c)) {
        return Err(Failure::Format);
    }
    Ok(value)
}
pub(super) fn ascii(host: &str) -> Result<String, Failure> {
    if host.is_ascii() { return Ok(host.to_ascii_lowercase()); }
    convert(host, false)
}
pub(super) fn unicode(host: &str) -> Result<String, Failure> {
    if host.is_ascii() && !host.split('.').any(|s| s.starts_with("xn--")) {
        return Ok(host.to_ascii_lowercase());
    }
    convert(host, true)
}
// Shared with String.Normalize / IsNormalized. Provider selection remains
// identical to URI Unicode behavior; callers admit work and managed output
// before requesting a native staging buffer.
fn normalization_api(form: i32)
    -> crate::Result<(&'static Api, *const c_void)> {
    let api =
        API.get_or_init(load).as_ref().map_err(|e|
                    crate::Error::Unsupported(e.clone()))?;
    let getter =
        match form {
            1 => api.nfc,
            2 => api.nfd,
            5 => api.nfkc,
            6 => api.nfkd,
            _ =>
                return Err(crate::Error::InvalidProgram("normalization form was not validated".into())),
        };
    let mut status = 0;
    let normalizer = unsafe { getter(&mut status) };
    if status > 0 || normalizer.is_null() {
        return Err(crate::Error::Host(format!("ICU normalization instance error {status}")));
    }
    Ok((api, normalizer))
}
fn normalization_length(input: &[u16]) -> crate::Result<i32> {
    i32::try_from(input.len()).map_err(|_|
            crate::Error::ResourceLimit("normalization input exceeds ICU length representation".into()))
}
pub(in crate::runtime) fn is_normalized(input: &[u16], form: i32)
    -> crate::Result<bool> {
    let length = normalization_length(input)?;
    let (api, normalizer) = normalization_api(form)?;
    let mut status = 0;
    let result =
        unsafe {
            (api.is_normalized)(normalizer, input.as_ptr(), length,
                &mut status)
        };
    if status > 0 {
        return Err(crate::Error::Host(format!("ICU is-normalized error {status}")));
    }
    Ok(result != 0)
}
pub(in crate::runtime) fn normalized_size(input: &[u16], form: i32)
    -> crate::Result<usize> {
    let length = normalization_length(input)?;
    let (api, normalizer) = normalization_api(form)?;
    let mut status = 0;
    let result =
        unsafe {
            (api.normalize)(normalizer, input.as_ptr(), length,
                std::ptr::null_mut(), 0, &mut status)
        };
    if status > 0 && status != 15 {
        return Err(crate::Error::Host(format!("ICU normalization size error {status}")));
    }
    usize::try_from(result).map_err(|_|
            crate::Error::ResourceLimit("normalization output length overflow".into()))
}
pub(in crate::runtime) fn normalize_exact(input: &[u16], form: i32,
    length: usize) -> crate::Result<Vec<u16>> {
    let source = normalization_length(input)?;
    let count =
        i32::try_from(length).map_err(|_|
                    crate::Error::ResourceLimit("normalization output exceeds ICU length representation".into()))?;
    let (api, normalizer) = normalization_api(form)?;
    let mut result = Vec::new();
    result.try_reserve_exact(length).map_err(|e|
                crate::Error::ResourceLimit(e.to_string()))?;
    result.resize(length, 0);
    let mut status = 0;
    let written =
        unsafe {
            (api.normalize)(normalizer, input.as_ptr(), source,
                result.as_mut_ptr(), count, &mut status)
        };
    if status > 0 || written != count {
        return Err(crate::Error::Host(format!("ICU normalization output error {status}, wrote {written}/{count}")));
    }
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_missing_provider_is_not_replaced_by_system_icu() {
        assert!(candidate("/no-such-uri-test-icu-common","/no-such-uri-test-icu-collation",None).is_err());
    }
    #[test]
    fn normalization_and_nontransitional_idn_have_fixed_observations() {
        assert_eq!(canonical_host("e\u{301}xample.test").unwrap(),"éxample.test");
        assert_eq!(ascii("faß.de").unwrap(),"xn--fa-hia.de");
        assert_eq!(ascii("ＦＯＯ.example").unwrap(),"foo.example");
    }
}
