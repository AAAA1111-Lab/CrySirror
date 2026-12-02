use super::*;

type OpenSearch = unsafe extern "C" fn(
    *const u16,
    i32,
    *const u16,
    i32,
    *const c_void,
    *mut c_void,
    *mut i32,
) -> *mut c_void;
type SearchStep = unsafe extern "C" fn(*mut c_void, *mut i32) -> i32;
type MatchedLength = unsafe extern "C" fn(*const c_void) -> i32;

pub(super) struct SearchApi {
    open: OpenSearch,
    close: Close,
    first: SearchStep,
    last: SearchStep,
    matched_length: MatchedLength,
}

pub(super) unsafe fn load(handle: &NativeLibrary, suffix: &str) -> NativeResult<SearchApi> {
    Ok(SearchApi {
        open: unsafe { symbol(handle, "usearch_openFromCollator", suffix)? },
        close: unsafe { symbol(handle, "usearch_close", suffix)? },
        first: unsafe { symbol(handle, "usearch_first", suffix)? },
        last: unsafe { symbol(handle, "usearch_last", suffix)? },
        matched_length: unsafe { symbol(handle, "usearch_getMatchedLength", suffix)? },
    })
}

pub(crate) fn find(
    name: &str,
    ignore_case: bool,
    text: &[u16],
    pattern: &[u16],
    last: bool,
) -> Result<i32> {
    if text.is_empty() {
        return Ok(
            if compare(name, i32::from(ignore_case), text, pattern)? == 0 {
                0
            } else {
                -1
            },
        );
    }
    let pattern_length = length(pattern)?;
    let text_length = length(text)?;
    with_collator(name, i32::from(ignore_case), |collator| {
        struct Search<'a> {
            pointer: *mut c_void,
            api: &'a SearchApi,
        }
        impl Drop for Search<'_> {
            fn drop(&mut self) {
                unsafe { (self.api.close)(self.pointer) }
            }
        }
        let api = &collator.api.search;
        let mut error = 0;
        let pointer = unsafe {
            (api.open)(
                pattern.as_ptr(),
                pattern_length,
                text.as_ptr(),
                text_length,
                collator.handle as *const c_void,
                std::ptr::null_mut(),
                &mut error,
            )
        };
        if error > 0 || pointer.is_null() {
            if !pointer.is_null() {
                unsafe { (api.close)(pointer) }
            }
            status(error, "collation search iterator")?;
            return Err(managed(
                "System.OutOfMemoryException",
                "collation search iterator",
            ));
        }
        let iterator = Search { pointer, api };
        let step = if last { api.last } else { api.first };
        let mut found = unsafe { step(iterator.pointer, &mut error) };
        status(error, "collation substring search")?;
        if last
            && found >= 0
            && found >= text_length - 2
            && unsafe { (api.matched_length)(iterator.pointer) } == 0
        {
            found = text_length
        }
        Ok(found)
    })
}
