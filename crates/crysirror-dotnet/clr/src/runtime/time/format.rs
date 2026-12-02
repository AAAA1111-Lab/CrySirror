//! Gregorian formatting over UTF-16 with bounded, fallible output growth.
//! Calendar callbacks and mutable formatting inputs are observed exactly once.
use super::*;

#[derive(Clone)]
pub(crate) struct DateFormat {
    pub calendar: Option<Value>,
    pub owner: Option<Value>,
    pub short_date: Vec<u16>,
    pub long_date: Vec<u16>,
    pub short_time: Vec<u16>,
    pub long_time: Vec<u16>,
    pub month_day: Vec<u16>,
    pub year_month: Vec<u16>,
    pub full: Vec<u16>,
    pub date_separator: Vec<u16>,
    pub time_separator: Vec<u16>,
    pub am: Vec<u16>,
    pub pm: Vec<u16>,
    pub days: Vec<Vec<u16>>,
    pub abbreviated_days: Vec<Vec<u16>>,
    pub months: Vec<Vec<u16>>,
    pub abbreviated_months: Vec<Vec<u16>>,
    pub genitive_months: Vec<Vec<u16>>,
    pub abbreviated_genitive_months: Vec<Vec<u16>>,
    pub era: Vec<u16>,
}
fn units(value: &str) -> Vec<u16> { value.encode_utf16().collect() }
impl DateFormat {
    pub(crate) fn invariant() -> Self {
        let months: Vec<_> =
            ["January", "February", "March", "April", "May", "June", "July",
                                "August", "September", "October", "November", "December",
                                ""].into_iter().map(units).collect();
        let abbreviated_months: Vec<_> =
            ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep",
                                "Oct", "Nov", "Dec", ""].into_iter().map(units).collect();
        Self {
            calendar: None,
            owner: None,
            short_date: units("MM/dd/yyyy"),
            long_date: units("dddd, dd MMMM yyyy"),
            short_time: units("HH:mm"),
            long_time: units("HH:mm:ss"),
            month_day: units("MMMM dd"),
            year_month: units("yyyy MMMM"),
            full: units("dddd, dd MMMM yyyy HH:mm:ss"),
            date_separator: units("/"),
            time_separator: units(":"),
            am: units("AM"),
            pm: units("PM"),
            days: ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday",
                                "Friday", "Saturday"].into_iter().map(units).collect(),
            abbreviated_days: ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri",
                                "Sat"].into_iter().map(units).collect(),
            genitive_months: months.clone(),
            abbreviated_genitive_months: abbreviated_months.clone(),
            months,
            abbreviated_months,
            era: units("A.D."),
        }
    }
}

#[derive(Debug)]
pub(super) enum FormatFailure { Runtime(Error), Callback(Trap), InvalidChar, }
pub(super) enum Request<'a> {
    Write(usize, &'a [u16]),
    Refresh(&'a mut Vec<u16>),
    Pattern(usize, &'a mut u16),
    Text(Value, &'static str, usize, &'a mut Vec<u16>),
    StringLength(usize),
    Admit(usize),
    Work(usize),
    Temporary(usize, bool),
    Calendar(Value, &'static str, i64, i32),
    LocalOffset(i64, i32),
    CurrentLocalOffset,
}
impl From<Error> for FormatFailure {
    fn from(error: Error) -> Self { Self::Runtime(error) }
}
type FormatResult<T> = std::result::Result<T, FormatFailure>;
impl FormatFailure {
    fn runtime(self) -> Trap {
        match self {
            Self::Runtime(e) => e.into(),
            Self::Callback(e) => e,
            Self::InvalidChar =>
                invalid("UTF-16 formatter attempted UTF-8 conversion").into(),
        }
    }
}
struct Sink<'a, 'b> {
    count: usize,
    trailing_periods: usize,
    output: Option<&'a mut Vec<u16>>,
    capacity: Option<usize>,
    spilled: bool,
    destination: Option<Vec<u16>>,
    access: Option<&'b mut dyn for<'r> FnMut(Request<'r>) -> VmResult<i32>>,
    utf8: bool,
    admit: Option<&'b mut dyn FnMut(usize, Option<usize>, usize)
    -> FormatResult<()>>,
}
impl Sink<'_, '_> {
    fn local_offset(&mut self, ticks: i64, kind: i32) -> FormatResult<i32> {
        let access = self.access.as_mut().ok_or_else(||
            Error::Unsupported("date formatter requires a local time-zone provider".into()))?;
        access(Request::LocalOffset(ticks, kind)).map_err(callback_failure)
    }
    fn current_local_offset(&mut self) -> FormatResult<i32> {
        let access = self.access.as_mut().ok_or_else(||
            Error::Unsupported("date formatter requires a local time-zone provider".into()))?;
        access(Request::CurrentLocalOffset).map_err(callback_failure)
    }
    fn admit(&mut self, size: usize) -> FormatResult<()> {
        let count =
            self.count.checked_add(size).ok_or_else(||
                        Error::ResourceLimit("date output length overflow".into()))?;
        let starts_spill =
            self.capacity.is_some_and(|capacity| count > capacity);
        let temporary =
            if starts_spill || self.spilled { Some(count) } else { None };
        if let Some(admit) = &mut self.admit {
            admit(size, temporary, count)?;
        }
        if starts_spill {
            self.capacity = None;
            self.spilled = true;
            if let (Some(output), Some(access)) =
                    (&mut self.output, &mut self.access) {
                access(Request::Refresh(output)).map_err(FormatFailure::Callback)?;
                self.trailing_periods =
                    output.iter().rev().take_while(|unit| **unit == 46).count();
            }
        }
        if let Some(output) = &mut self.output {
            output.try_reserve(size).map_err(|e|
                        Error::ResourceLimit(e.to_string()))?;
        }
        self.count = count;
        Ok(())
    }
    fn capture(&mut self, start: usize) -> FormatResult<()> {
        if self.capacity.is_none() { return Ok(()); }
        if let (Some(output), Some(destination)) =
                (&self.output, &mut self.destination) {
            if let Some(access) = &mut self.access {
                access(Request::Write(start,
                                &output[start..self.count])).map_err(FormatFailure::Callback)?;
            }
            if destination.len() < self.count {
                destination.try_reserve(self.count -
                                destination.len()).map_err(|e|
                            Error::ResourceLimit(e.to_string()))?;
                destination.resize(self.count, 0);
            }
            destination[start..self.count].copy_from_slice(&output[start..self.count]);
        }
        Ok(())
    }
    fn push(&mut self, text: &[u16]) -> FormatResult<()> {
        let length =
            if self.utf8 {
                let mut length = 0usize;
                for point in char::decode_utf16(text.iter().copied()) {
                    let point = point.map_err(|_| FormatFailure::InvalidChar)?;
                    length =
                        length.checked_add(point.len_utf8()).ok_or_else(||
                                    Error::ResourceLimit("date UTF-8 output length overflow".into()))?;
                }
                length
            } else { text.len() };
        let start = self.count;
        // Validate and admit the complete encoded length before any UTF-8
        // staging or output growth. Encoding writes directly to admitted storage.
        self.admit(length)?;
        let trailing =
            text.iter().rev().take_while(|unit| **unit == 46).count();
        self.trailing_periods =
            if trailing == text.len() {
                self.trailing_periods.saturating_add(trailing)
            } else { trailing };
        if let Some(output) = &mut self.output {
            if self.utf8 {
                for point in char::decode_utf16(text.iter().copied()) {
                    let point = point.map_err(|_| FormatFailure::InvalidChar)?;
                    let mut bytes = [0; 4];
                    output.extend(point.encode_utf8(&mut bytes).bytes().map(u16::from));
                }
            } else { output.extend_from_slice(text); }
        }
        self.capture(start)
    }
    fn info_text(&mut self, info: &DateFormat, property: &'static str,
        index: usize, fallback: &[u16], first_only: bool)
        -> FormatResult<()> {
        let mut live = Vec::new();
        let text =
            if let (Some(owner), Some(access)) =
                    (&info.owner, &mut self.access) {
                access(Request::Text(owner.clone(), property, index,
                                &mut live)).map_err(FormatFailure::Callback)?;
                &live[..]
            } else { fallback };
        self.push(if first_only { &text[..text.len().min(1)] } else { text })
    }
    fn ascii(&mut self, text: &str) -> FormatResult<()> {
        self.push(&text.bytes().map(u16::from).collect::<Vec<_>>())
    }
    fn number(&mut self, number: i64, width: usize) -> FormatResult<()> {
        let digits = number.to_string();
        let length = width.max(digits.len());
        let start = self.count;
        self.admit(length)?;
        self.trailing_periods = 0;
        if let Some(output) = &mut self.output {
            let padding = length - digits.len();
            output.resize(output.len() + padding, 48);
            output.extend(digits.bytes().map(u16::from));
        }
        self.capture(start)
    }
    fn remove_decimal(&mut self) -> FormatResult<()> {
        if self.capacity.is_some() {
            if let (Some(output), Some(access)) =
                    (&mut self.output, &mut self.access) {
                access(Request::Refresh(output)).map_err(FormatFailure::Callback)?;
                self.trailing_periods =
                    output.iter().rev().take_while(|unit| **unit == 46).count();
            }
        }
        if self.trailing_periods != 0 {
            self.count -= 1;
            self.trailing_periods -= 1;
            if let Some(output) = &mut self.output { output.pop(); }
        }
        Ok(())
    }
}

fn pattern_at(pattern: &[u16], index: usize, live: bool,
    sink: &mut Sink<'_, '_>) -> FormatResult<Option<u16>> {
    let Some(mut unit) =
        pattern.get(index).copied() else { return Ok(None); };
    if live {
        if let Some(access) = &mut sink.access {
            access(Request::Pattern(index,
                            &mut unit)).map_err(FormatFailure::Callback)?;
        }
    }
    Ok(Some(unit))
}
fn contains_numeric_day(pattern: &[u16], live: bool, sink: &mut Sink<'_, '_>)
    -> FormatResult<bool> {
    let mut i = 0;
    while let Some(token) = pattern_at(pattern, i, live, sink)? {
        match token {
            39 | 34 => {
                let quote = token;
                i += 1;
                while let Some(token) = pattern_at(pattern, i, live, sink)? {
                    if token == quote { break; }
                    if token == 92 { i += 1; }
                    i += 1;
                }
            }
            92 => i += 1,
            100 => {
                let start = i;
                while pattern_at(pattern, i, live, sink)? == Some(100) {
                    i += 1;
                }
                if i - start <= 2 { return Ok(true); }
                continue;
            }
            _ => (),
        }
        i += 1;
    }
    Ok(false)
}
fn custom(ticks: i64, pattern: &[u16], kind: i32, offset: Option<i32>,
    info: &DateFormat, sink: &mut Sink<'_, '_>, live_pattern: bool,
    mut part: impl FnMut(&'static str, i32) -> FormatResult<i32>)
    -> FormatResult<()> {
    let (year, month, day) = date_parts(ticks)?;
    let hour = ticks / HOUR % 24;
    let fraction = format!("{:07}", ticks % SECOND);
    let day_index = ((ticks / DAY + 1) % 7) as usize;
    let mut i = 0;
    while let Some(mut token) = pattern_at(pattern, i, live_pattern, sink)? {
        let percent = token == b'%' as u16;
        if percent {
            i += 1;
            token =
                pattern_at(pattern, i, live_pattern,
                                sink)?.ok_or_else(format_error)?;
            if token == b'%' as u16 { return Err(format_error().into()); }
        }
        if token == 39 || token == 34 {
            if percent { return Err(format_error().into()); }
            i += 1;
            loop {
                let mut current =
                    pattern_at(pattern, i, live_pattern,
                                    sink)?.ok_or_else(format_error)?;
                if current == token { break; }
                if current == 92 {
                    i += 1;
                    current =
                        pattern_at(pattern, i, live_pattern,
                                        sink)?.ok_or_else(format_error)?;
                }
                sink.push(&[current])?;
                i += 1;
            }
            i += 1;
            continue;
        }
        if token == 92 {
            if percent { return Err(format_error().into()); }
            i += 1;
            let current =
                pattern_at(pattern, i, live_pattern,
                                sink)?.ok_or_else(format_error)?;
            sink.push(&[current])?;
            i += 1;
            continue;
        }
        let mut count = 1;
        if !percent &&
                matches!(token,100|77|121|72|104|109|115|102|70|116|103|122) {
            while pattern_at(pattern, i + count, live_pattern, sink)? ==
                    Some(token) {
                count += 1;
            }
        }
        match token {
            100 =>
                if count <= 2 {
                    sink.number(i64::from(part("GetDayOfMonth", day)?), count)?;
                } else {
                    let index =
                        part("GetDayOfWeek", day_index as i32)? as usize;
                    let (property, names) =
                        if count == 3 {
                            ("AbbreviatedDayNames", &info.abbreviated_days)
                        } else { ("DayNames", &info.days) };
                    let fallback =
                        names.get(index).ok_or_else(||
                                    managed("System.ArgumentOutOfRangeException",
                                        "calendar returned an invalid day of week"))?;
                    sink.info_text(info, property, index, fallback, false)?;
                },
            77 => {
                let month = part("GetMonth", month)?;
                if count <= 2 {
                    sink.number(i64::from(month), count)?;
                } else {
                    let genitive =
                        contains_numeric_day(pattern, live_pattern, sink)?;
                    let (property, names) =
                        match (count == 3, genitive) {
                            (true, true) =>
                                ("AbbreviatedMonthGenitiveNames",
                                    &info.abbreviated_genitive_months),
                            (true, false) =>
                                ("AbbreviatedMonthNames", &info.abbreviated_months),
                            (false, true) =>
                                ("MonthGenitiveNames", &info.genitive_months),
                            (false, false) => ("MonthNames", &info.months),
                        };
                    let index = month.wrapping_sub(1) as usize;
                    let fallback =
                        names.get(index).ok_or_else(||
                                    managed("System.ArgumentOutOfRangeException",
                                        "calendar returned an invalid month"))?;
                    sink.info_text(info, property, index, fallback, false)?;
                }
            }
            121 => {
                let year = part("GetYear", year)?;
                sink.number(i64::from(if count <= 2 {
                                year % 100
                            } else { year }), count)?;
            }
            72 => sink.number(hour, count.min(2))?,
            104 =>
                sink.number(if hour % 12 == 0 { 12 } else { hour % 12 },
                        count.min(2))?,
            109 => sink.number(ticks / MINUTE % 60, count.min(2))?,
            115 => sink.number(ticks / SECOND % 60, count.min(2))?,
            102 | 70 => {
                if count > 7 { return Err(format_error().into()); }
                let mut digits = &fraction[..count];
                if token == 70 { digits = digits.trim_end_matches('0'); }
                if digits.is_empty() {
                    sink.remove_decimal()?;
                } else { sink.ascii(digits)?; }
            }
            116 => {
                let (property, text) =
                    if hour < 12 {
                        ("AMDesignator", &info.am)
                    } else { ("PMDesignator", &info.pm) };
                sink.info_text(info, property, 0, text, count == 1)?;
            }
            103 => {
                part("GetEra", 1)?;
                sink.info_text(info, "Era", 0, &info.era, false)?;
            }
            58 =>
                sink.info_text(info, "TimeSeparator", 0, &info.time_separator,
                        false)?,
            47 =>
                sink.info_text(info, "DateSeparator", 0, &info.date_separator,
                        false)?,
            75 =>
                if let Some(minutes) = offset {
                    sink.ascii(&offset_text(minutes))?;
                } else if kind == 1 {
                    sink.ascii("Z")?;
                } else if matches!(kind, 2 | 3) {
                    let minutes = sink.local_offset(ticks, kind)?;
                    sink.ascii(&offset_text(minutes))?;
                },
            122 => {
                let minutes =
                    if let Some(minutes) = offset {
                        minutes
                    } else if ticks < DAY {
                        sink.current_local_offset()?
                    } else if kind == 1 {
                        0
                    } else {
                        sink.local_offset(ticks, kind)?
                    };
                sink.ascii(if minutes < 0 { "-" } else { "+" })?;
                sink.number(i64::from(minutes.abs() / 60), count.min(2))?;
                if count >= 3 {
                    sink.ascii(":")?;
                    sink.number(i64::from(minutes.abs() % 60), 2)?;
                }
            }
            _ => sink.push(&[token])?,
        }
        i += count;
    }
    Ok(())
}

fn join(a: &[u16], b: &[u16]) -> Vec<u16> {
    let mut out = a.to_vec();
    out.push(32);
    out.extend_from_slice(b);
    out
}
fn prepare(ticks: i64, requested: &[u16], kind: i32, offset: Option<i32>,
    info: &DateFormat) -> Result<(i64, Vec<u16>, DateFormat)> {
    if requested.len() > 1 {
        return Ok((ticks, requested.to_vec(), info.clone()));
    }
    if requested.is_empty() {
        let mut pattern = join(&info.short_date, &info.long_time);
        if offset.is_some() { pattern.extend(units(" zzz")); }
        return Ok((ticks, pattern, info.clone()));
    }
    let mut ticks = ticks;
    let mut data = info.clone();
    let pattern =
        match requested[0] {
            100 => data.short_date.clone(),
            68 => data.long_date.clone(),
            102 => join(&data.long_date, &data.short_time),
            70 => data.full.clone(),
            103 => join(&data.short_date, &data.short_time),
            71 => join(&data.short_date, &data.long_time),
            109 | 77 => data.month_day.clone(),
            121 | 89 => data.year_month.clone(),
            116 => data.short_time.clone(),
            84 => data.long_time.clone(),
            111 | 79 => {
                data = DateFormat::invariant();
                units("yyyy'-'MM'-'dd'T'HH':'mm':'ss.fffffffK")
            }
            115 => {
                data = DateFormat::invariant();
                units("yyyy'-'MM'-'dd'T'HH':'mm':'ss")
            }
            114 | 82 => {
                data = DateFormat::invariant();
                if let Some(minutes) = offset {
                    ticks -= i64::from(minutes) * MINUTE;
                }
                units("ddd, dd MMM yyyy HH':'mm':'ss 'GMT'")
            }
            117 => {
                data = DateFormat::invariant();
                if let Some(minutes) = offset {
                    ticks -= i64::from(minutes) * MINUTE;
                }
                units("yyyy'-'MM'-'dd HH':'mm':'ss'Z'")
            }
            85 => {
                if offset.is_some() { return Err(format_error()); }
                if kind != 1 {
                    return Err(Error::Unsupported("universal DateTime formatting requires an explicit time-zone service".into()));
                }
                // The universal full format renders Gregorian date parts,
                // including when the provider's Gregorian subclass overrides
                // public GetYear/GetMonth/GetDay methods.
                data.calendar = None;
                data.full.clone()
            }
            _ => return Err(format_error()),
        };
    Ok((ticks, pattern, data))
}

fn callback_failure(error: Trap) -> FormatFailure {
    match error {
        Trap::Error(error) => FormatFailure::Runtime(error),
        other => FormatFailure::Callback(other),
    }
}
pub(super) fn render(ticks: i64, requested: &[u16], kind: i32,
    offset: Option<i32>, info: &DateFormat,
    mut context: impl for<'r> FnMut(Request<'r>) -> VmResult<i32>)
    -> VmResult<Vec<u16>> {
    let (ticks, kind) = if requested == [85] && offset.is_none() && kind != 1 {
        let minutes = context(Request::LocalOffset(ticks, kind))?;
        ((ticks - i64::from(minutes) * MINUTE).clamp(0, MAX_DATE), 1)
    } else { (ticks, kind) };
    let (ticks, pattern, data) =
        prepare(ticks, requested, kind, offset, info)?;
    context(Request::Work(pattern.len()))?;
    let context = std::cell::RefCell::new(&mut context);
    let mut output = Vec::new();
    let mut admit =
        |size, _temporary, count|
            {
                context.borrow_mut()(Request::StringLength(count)).map_err(callback_failure)?;
                context.borrow_mut()(Request::Admit(size)).map_err(callback_failure)?;
                Ok(())
            };
    let mut access = |request: Request<'_>| context.borrow_mut()(request);
    let mut sink =
        Sink {
            count: 0,
            trailing_periods: 0,
            output: Some(&mut output),
            capacity: None,
            spilled: false,
            destination: None,
            access: Some(&mut access),
            utf8: false,
            admit: Some(&mut admit),
        };
    custom(ticks, &pattern, kind, offset, &data, &mut sink, false,
                |name, fallback|
                    {
                        if let Some(calendar) = &data.calendar {
                            context.borrow_mut()(Request::Calendar(calendar.clone(),
                                        name, ticks, kind)).map_err(callback_failure)
                        } else { Ok(fallback) }
                    }).map_err(FormatFailure::runtime)?;
    Ok(output)
}

// Custom-format TryFormat exposes completed token writes when the destination
// spills to a temporary buffer or a later token fails. Calendar callbacks and
// later invalid tokens still execute after a spill. Standard O/R/s/u preflight.
pub(super) fn try_render(ticks: i64, requested: &[u16], kind: i32,
    offset: Option<i32>, info: &DateFormat, capacity: usize, utf8: bool,
    mut context: impl for<'r> FnMut(Request<'r>) -> VmResult<i32>)
    -> (Vec<u16>, FormatResult<Option<usize>>) {
    let (ticks, kind) = if requested == [85] && offset.is_none() && kind != 1 {
        let minutes = match context(Request::LocalOffset(ticks, kind)) {
            Ok(minutes) => minutes,
            Err(error) => return (vec![], Err(callback_failure(error))),
        };
        ((ticks - i64::from(minutes) * MINUTE).clamp(0, MAX_DATE), 1)
    } else { (ticks, kind) };
    let (ticks, pattern, data) =
        match prepare(ticks, requested, kind, offset, info) {
            Ok(value) => value,
            Err(e) => return (vec![], Err(e.into())),
        };
    if let Err(error) = context(Request::Work(pattern.len())) {
        return (vec![], Err(FormatFailure::Callback(error)));
    }
    if requested.len() == 1 && matches!(requested[0],111|79|114|82|115|117) {
        let mut count_access = |request: Request<'_>| context(request);
        let mut count =
            Sink {
                count: 0,
                trailing_periods: 0,
                output: None,
                capacity: None,
                spilled: false,
                destination: None,
                access: Some(&mut count_access),
                utf8,
                admit: None,
            };
        if let Err(error) =
                custom(ticks, &pattern, kind, offset, &data, &mut count,
                    false, |_, fallback| Ok(fallback)) {
            return (vec![], Err(error));
        }
        if count.count > capacity { return (vec![], Ok(None)); }
    }
    let mut output = Vec::new();
    let mut sink =
        Sink {
            count: 0,
            trailing_periods: 0,
            output: Some(&mut output),
            capacity: Some(capacity),
            spilled: false,
            destination: Some(Vec::new()),
            access: None,
            utf8,
            admit: None,
        };
    // Admission and calendar callbacks are sequential. A guest reentry creates
    // its own formatter context and never reuses this RefCell.
    let context = std::cell::RefCell::new(&mut context);
    let mut admit =
        |size, temporary, _count|
            {
                context.borrow_mut()(Request::Admit(size)).map_err(callback_failure)?;
                if let Some(count) = temporary {
                    context.borrow_mut()(Request::Temporary(count,
                                    utf8)).map_err(callback_failure)?;
                }
                Ok(())
            };
    let mut access = |request: Request<'_>| context.borrow_mut()(request);
    sink.admit = Some(&mut admit);
    sink.access = Some(&mut access);
    let result =
        match custom(ticks, &pattern, kind, offset, &data, &mut sink,
                requested.len() > 1,
                |name, fallback|
                    {
                        if let Some(calendar) = &data.calendar {
                            context.borrow_mut()(Request::Calendar(calendar.clone(),
                                        name, ticks, kind)).map_err(FormatFailure::Callback)
                        } else { Ok(fallback) }
                    }) {
            Ok(()) => Ok((sink.count <= capacity).then_some(sink.count)),
            Err(e) => Err(e),
        };
    let mut destination = sink.destination.take().unwrap_or_default();
    let spilled = sink.spilled;
    drop(sink);
    if let Ok(Some(written)) = result {
        if spilled {
            if let Err(error) =
                    context.borrow_mut()(Request::Write(0, &output[..written]))
                {
                return (destination, Err(FormatFailure::Callback(error)));
            }
            if destination.len() < written { destination.resize(written, 0); }
            destination[..written].copy_from_slice(&output[..written]);
        }
    }
    (destination, result)
}
