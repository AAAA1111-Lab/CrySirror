//! Bounded reads of ICU's locale data. Calendar arithmetic and guest custom
//! patterns remain in Rust; this provider does not execute managed code.
use super::*;
use crate::runtime::time::format::DateFormat;
type DateOpen =
    unsafe extern "C" fn(i32, i32, *const c_char, *const u16, i32, *const u16,
        i32, *mut i32) -> *mut c_void;
type Pattern =
    unsafe extern "C" fn(*const c_void, i8, *mut u16, i32, *mut i32) -> i32;
type Symbols =
    unsafe extern "C" fn(*const c_void, i32, i32, *mut u16, i32, *mut i32)
        -> i32;
type Calendar = unsafe extern "C" fn(*const c_void) -> *const c_void;
type CalendarType =
    unsafe extern "C" fn(*const c_void, *mut i32) -> *const c_char;
type Attribute = unsafe extern "C" fn(*const c_void, i32) -> i32;
type DateFormatNative =
    unsafe extern "C" fn(*const c_void, f64, *mut u16, i32, *mut c_void,
        *mut i32) -> i32;
type BestPattern =
    unsafe extern "C" fn(*mut c_void, *const u16, i32, *mut u16, i32,
        *mut i32) -> i32;
pub(super) struct DateApi {
    open: DateOpen,
    close: Close,
    pattern: Pattern,
    symbols: Symbols,
    calendar: Calendar,
    calendar_type: CalendarType,
    attribute: Attribute,
    pattern_open: Open,
    pattern_close: Close,
    best: BestPattern,
    format: DateFormatNative,
}
pub(super) unsafe fn load(library: &NativeLibrary, suffix: &str)
    -> NativeResult<DateApi> { unsafe {
    Ok(DateApi {
            open: symbol(library, "udat_open", suffix)?,
            close: symbol(library, "udat_close", suffix)?,
            pattern: symbol(library, "udat_toPattern", suffix)?,
            symbols: symbol(library, "udat_getSymbols", suffix)?,
            calendar: symbol(library, "udat_getCalendar", suffix)?,
            calendar_type: symbol(library, "ucal_getType", suffix)?,
            attribute: symbol(library, "ucal_getAttribute", suffix)?,
            pattern_open: symbol(library, "udatpg_open", suffix)?,
            pattern_close: symbol(library, "udatpg_close", suffix)?,
            best: symbol(library, "udatpg_getBestPattern", suffix)?,
            format: symbol(library, "udat_format", suffix)?,
        })
}}
struct Handle {
    pointer: *mut c_void,
    close: Close,
}
impl Drop for Handle {
    fn drop(&mut self) { unsafe { (self.close)(self.pointer) } }
}
fn buffer(mut action: impl FnMut(*mut u16, i32, *mut i32) -> i32)
    -> Result<Vec<u16>> {
    let mut error = 0;
    let need = action(std::ptr::null_mut(), 0, &mut error);
    if error != 15 { status(error, "date data length")?; }
    if !(0..=32768).contains(&need) {
        return Err(Error::ResourceLimit("ICU date data exceeds the 32768-unit provider bound".into()));
    }
    let mut out = vec![0u16;need as usize+1];
    error = 0;
    let written = action(out.as_mut_ptr(), out.len() as i32, &mut error);
    status(error, "date data")?;
    if written < 0 || written > need {
        return Err(invalid("ICU date data size changed"));
    }
    out.truncate(written as usize);
    Ok(out)
}
fn open(api: &DateApi, name: &CString, time: i32, date: i32)
    -> Result<Handle> {
    let mut error = 0;
    let utc = [b'U' as u16, b'T' as u16, b'C' as u16];
    let pointer =
        unsafe {
            (api.open)(time, date, name.as_ptr(), utc.as_ptr(), 3,
                std::ptr::null(), 0, &mut error)
        };
    if pointer.is_null() {
        status(error, "date formatter open")?;
        return Err(Error::Host("ICU date formatter returned null".into()));
    }
    let handle = Handle { pointer, close: api.close };
    status(error, "date formatter open")?;
    Ok(handle)
}
fn pattern(api: &DateApi, name: &CString, time: i32, date: i32)
    -> Result<Vec<u16>> {
    let h = open(api, name, time, date)?;
    let value =
        buffer(|p, n, e| unsafe { (api.pattern)(h.pointer, 0, p, n, e) })?;
    convert(&value)
}
fn convert(input: &[u16]) -> Result<Vec<u16>> { convert_year(input, true) }
fn convert_year(input: &[u16], four: bool) -> Result<Vec<u16>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < input.len() {
        let ch = input[i];
        if ch == 39 {
            if input.get(i + 1) == Some(&39) {
                out.extend_from_slice(&[92, 39]);
                i += 2;
                continue;
            }
            out.push(39);
            i += 1;
            while i < input.len() {
                if input[i] == 39 {
                    if input.get(i + 1) == Some(&39) {
                        out.extend_from_slice(&[92, 39]);
                        i += 2;
                        continue;
                    }
                    break;
                }
                if input[i] == 92 { out.push(92); }
                out.push(input[i]);
                i += 1;
            }
            if i == input.len() {
                return Err(invalid("unclosed ICU date quote"));
            }
            out.push(39);
            i += 1;
            continue;
        }
        let mut count = 1;
        while input.get(i + count) == Some(&ch) { count += 1; }
        let (mapped, n) =
            match ch {
                121 =>
                    (121,
                        if count == 1 || four && count == 2 { 4 } else { count }),
                69 | 101 | 99 => (100, if count >= 4 { 4 } else { 3 }),
                97 | 98 | 66 => (116, 2),
                71 => (103, 1),
                76 => (77, count),
                72 | 104 | 109 | 115 | 100 | 77 => (ch, count),
                92 => (92, count * 2),
                _ => (ch, count),
            };
        out.extend(std::iter::repeat_n(mapped, n));
        i += count;
    }
    Ok(out)
}
fn separator(pattern: &[u16], tokens: &[u16]) -> Vec<u16> {
    let mut i = 0;
    let mut start = None;
    while i < pattern.len() {
        if tokens.contains(&pattern[i]) {
            if let Some(start) = start {
                let mut output = Vec::new();
                let mut p = start;
                let mut quoted = false;
                while p < i {
                    if pattern[p] == 39 {
                        quoted = !quoted;
                    } else if pattern[p] == 92 && p + 1 < i {
                        p += 1;
                        output.push(pattern[p]);
                    } else { output.push(pattern[p]); }
                    p += 1;
                }
                let _ = quoted;
                return output;
            }
            let ch = pattern[i];
            while i < pattern.len() && pattern[i] == ch { i += 1; }
            start = Some(i);
            continue;
        }
        if pattern[i] == 39 {
            i += 1;
            while i < pattern.len() && pattern[i] != 39 {
                if pattern[i] == 92 { i += 1; }
                i += 1;
            }
        }
        i += 1;
    }
    vec![]
}
pub(crate) struct DateData {
    pub format: DateFormat,
    pub shortest_days: Vec<Vec<u16>>,
    pub abbreviated_era: Vec<u16>,
    pub first_day: i32,
    pub week_rule: i32,
    pub patterns: Vec<Vec<Vec<u16>>>,
    pub native_calendar: Option<Vec<u16>>,
}
pub(crate) fn data(name: &str) -> Result<DateData> {
    if name.is_empty() {
        return Ok(DateData {
                    format: DateFormat::invariant(),
                    shortest_days: ["Su", "Mo", "Tu", "We", "Th", "Fr",
                                        "Sa"].into_iter().map(|x|
                                x.encode_utf16().collect()).collect(),
                    abbreviated_era: "AD".encode_utf16().collect(),
                    first_day: 0,
                    week_rule: 0,
                    native_calendar: Some("Gregorian Calendar".encode_utf16().collect()),
                    patterns: vec![vec!["MM/dd/yyyy","yyyy-MM-dd"],vec!["dddd, dd MMMM yyyy"],vec!["HH:mm","hh:mm tt","H:mm","h:mm tt"],vec!["HH:mm:ss"],vec!["yyyy MMMM"]].into_iter().map(|row|
                                row.into_iter().map(|s|
                                            s.encode_utf16().collect()).collect()).collect(),
                });
    }
    let culture_name = name;
    let profile76 = api()?.version[0] == 76;
    let api = &api()?.dates;
    let name = native_name(name)?;
    let handle = open(api, &name, -1, 0)?;
    let calendar = unsafe { (api.calendar)(handle.pointer) };
    if calendar.is_null() {
        return Err(invalid("ICU date calendar is null"));
    }
    let mut error = 0;
    let calendar_type = unsafe { (api.calendar_type)(calendar, &mut error) };
    status(error, "calendar type")?;
    if calendar_type.is_null() {
        return Err(invalid("ICU calendar type is null"));
    }
    let calendar_name =
        unsafe { std::ffi::CStr::from_ptr(calendar_type) }.to_bytes();
    if calendar_name != b"gregorian" {
        return Err(Error::Unsupported(format!("date formatter requires calendar arithmetic for {}",String::from_utf8_lossy(calendar_name))));
    }
    let symbol =
        |kind, index|
            buffer(|p, n, e|
                    unsafe {
                        (api.symbols)(handle.pointer, kind, index, p, n, e)
                    });
    let list =
        |kind, start, end| -> Result<Vec<Vec<u16>>>
            { (start..end).map(|index| symbol(kind, index)).collect() };
    let mut data = DateFormat::invariant();
    data.short_date = pattern(api, &name, -1, 3)?;
    data.long_date = pattern(api, &name, -1, 0)?;
    data.short_time = pattern(api, &name, 3, -1)?;
    data.long_time = pattern(api, &name, 2, -1)?;
    data.full = data.long_date.clone();
    data.full.push(32);
    data.full.extend_from_slice(&data.long_time);
    data.date_separator = separator(&data.short_date, &[121, 77, 100]);
    data.time_separator = separator(&data.long_time, &[72, 104, 109, 115]);
    data.am = symbol(5, 0)?;
    data.pm = symbol(5, 1)?;
    data.days = list(3, 1, 8)?;
    data.abbreviated_days = list(4, 1, 8)?;
    data.months = list(10, 0, 12)?;
    data.months.push(vec![]);
    data.abbreviated_months = list(11, 0, 12)?;
    data.abbreviated_months.push(vec![]);
    data.genitive_months = list(1, 0, 12)?;
    data.genitive_months.push(vec![]);
    data.abbreviated_genitive_months = list(2, 0, 12)?;
    data.abbreviated_genitive_months.push(vec![]);
    data.era = symbol(0, 1)?;
    let mut error = 0;
    let pointer = unsafe { (api.pattern_open)(name.as_ptr(), &mut error) };
    if pointer.is_null() {
        status(error, "date pattern generator")?;
        return Err(Error::Host("ICU date pattern generator returned null".into()));
    }
    let patterns = Handle { pointer, close: api.pattern_close };
    status(error, "date pattern generator")?;
    let best =
        |text: &str| -> Result<Vec<u16>>
            {
                let skeleton = text.encode_utf16().collect::<Vec<_>>();
                convert(&buffer(|p, n, e|
                                    unsafe {
                                        (api.best)(patterns.pointer, skeleton.as_ptr(),
                                            skeleton.len() as i32, p, n, e)
                                    })?)
            };
    data.month_day = best("MMMMd")?;
    data.year_month = best("yMMMM")?;
    let first_day = unsafe { (api.attribute)(calendar, 1) } - 1;
    let week_rule =
        match unsafe { (api.attribute)(calendar, 2) } {
            4 => 2,
            7 => 1,
            _ => 0,
        };
    // The narrow era used by CoreCLR is a locale datum that ICU's C symbol
    // enum does not expose; ask the fixed literal GGGGG for a fixed AD date.
    let era_pattern = [71u16; 5];
    let utc = [85u16, 84, 67];
    let mut error = 0;
    let pointer =
        unsafe {
            (api.open)(-2, -2, name.as_ptr(), utc.as_ptr(), 3,
                era_pattern.as_ptr(), 5, &mut error)
        };
    if pointer.is_null() {
        status(error, "narrow era data")?;
        return Err(Error::Host("ICU era formatter returned null".into()));
    }
    let era_handle = Handle { pointer, close: api.close };
    status(error, "narrow era data")?;
    let mut abbreviated_era =
        buffer(|p, n, e|
                    unsafe {
                        (api.format)(era_handle.pointer, 0.0, p, n,
                            std::ptr::null_mut(), e)
                    })?;
    let mut short_dates = vec![data.short_date.clone()];
    let medium = pattern(api, &name, -1, 2)?;
    if !short_dates.contains(&medium) { short_dates.push(medium); }
    let short_handle = open(api, &name, -1, 3)?;
    let raw_short =
        buffer(|p, n, e|
                    unsafe {
                        (api.pattern)(short_handle.pointer, 0, p, n, e)
                    })?;
    let original = convert_year(&raw_short, false)?;
    if !short_dates.contains(&original) { short_dates.push(original); }
    let mut long_dates = vec![data.long_date.clone()];
    let long = pattern(api, &name, -1, 1)?;
    if !long_dates.contains(&long) { long_dates.push(long); }
    let native_calendar =
        if profile76 {
            if let Some(locale) = date_locale_data::get(culture_name) {
                data.era = locale.era.encode_utf16().collect();
                abbreviated_era =
                    locale.abbreviated_era.encode_utf16().collect();
                short_dates =
                    locale.short_dates.iter().map(|v|
                                v.encode_utf16().collect()).collect();
                long_dates =
                    locale.long_dates.iter().map(|v|
                                v.encode_utf16().collect()).collect();
                data.short_date = short_dates[0].clone();
                data.long_date = long_dates[0].clone();
                data.date_separator =
                    separator(&data.short_date, &[121, 77, 100]);
                data.full = data.long_date.clone();
                data.full.push(32);
                data.full.extend_from_slice(&data.long_time);
                Some(locale.native_calendar.encode_utf16().collect())
            } else { None }
        } else { None };
    let patterns =
        vec![short_dates,long_dates,vec![data.short_time.clone()],vec![data.long_time.clone()],vec![data.year_month.clone()]];
    Ok(DateData {
            abbreviated_era,
            format: data,
            shortest_days: list(20, 1, 8)?,
            first_day,
            week_rule,
            patterns,
            native_calendar,
        })
}
