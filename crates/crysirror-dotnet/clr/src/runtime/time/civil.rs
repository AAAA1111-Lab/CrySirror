// SPDX-License-Identifier: MPL-2.0
//! DateOnly and TimeOnly share the calendar and managed tick representation.
//! Neither carries an offset or participates in local-time conversion.
use super::*;

fn day_ticks(day: i64) -> Result<i64> {
    if !(0..=MAX_DATE / DAY).contains(&day) {
        return Err(range("invalid day number"));
    }
    Ok(day * DAY)
}
fn within_day(t: i64) -> Result<i64> {
    if !(0..DAY).contains(&t) {
        return Err(range("time outside one day"));
    }
    Ok(t)
}
fn clock_parts(t: i64) -> [i32; 5] {
    [
        (t / HOUR) as i32,
        (t / MINUTE % 60) as i32,
        (t / SECOND % 60) as i32,
        (t / 10000 % 1000) as i32,
        (t / 10 % 1000) as i32,
    ]
}

pub(super) fn standard_format(date: bool, c: u16) -> Result<Option<&'static str>> {
    let ch = char::from_u32(c.into()).ok_or_else(format_error)?;
    Ok(match (date, ch) {
        (true, 'o' | 'O') => Some("yyyy'-'MM'-'dd"),
        (true, 'r' | 'R') => Some("ddd', 'dd' 'MMM' 'yyyy"),
        (false, 'o' | 'O') => Some("HH':'mm':'ss'.'fffffff"),
        (false, 'r' | 'R') => Some("HH':'mm':'ss"),
        (true, 'd' | 'D' | 'm' | 'M' | 'y' | 'Y') | (false, 't' | 'T') => None,
        _ => return Err(format_error()),
    })
}
impl Runtime {
    fn civil_ticks(&self, value: &Value, name: &str) -> Result<i64> {
        let r = self.time_record(value)?;
        if self.base_type_name(&r.ty)? != name {
            return Err(invalid("wrong time operand type"));
        }
        self.time_get(value, TICKS)
    }
    fn civil_out(&mut self, dest: &Value, value: Value) -> Result<()> {
        let Value::ByRef(r) = dest else {
            return Err(invalid("expected byref time output"));
        };
        self.write_byref(r, value)
    }
    pub(super) fn civil_call(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
        name: &str,
    ) -> VmResult<Option<Value>> {
        let date = name == "System.DateOnly";
        let n = e.name.as_str();
        let p = self.external_key(e)?.parameter_types.clone();
        if args.len() != p.len() + usize::from(e.signature.has_this) {
            return Err(unsupported(e));
        }
        let a = &args[usize::from(e.signature.has_this)..];
        let t = if e.signature.has_this && n != ".ctor" {
            self.civil_ticks(&args[0], name)?
        } else {
            0
        };
        let value = match (n, a) {
            (".ctor", _) if e.signature.has_this => {
                let ticks = match a {
                    [y, m, d] if date => date_ticks(y.as_i32()?, m.as_i32()?, d.as_i32()?)?,
                    [y, m, d, cal] if date && p[3] == "System.Globalization.Calendar" => {
                        let mut parts = vec![Value::I32(0); 8];
                        parts[..3].clone_from_slice(&[y.clone(), m.clone(), d.clone()]);
                        let dt = self.calendar_to_datetime(cal, &parts)?;
                        self.civil_ticks(&dt, "System.DateTime")? / DAY * DAY
                    }
                    [ticks] if !date && p == ["System.Int64"] => within_day(ticks.as_i64()?)?,
                    [h, m] if !date => clock_ticks(&[h.clone(), m.clone(), Value::I32(0)])?,
                    _ if !date
                        && (3..=5).contains(&a.len())
                        && p.iter().all(|s| s == "System.Int32") =>
                    {
                        clock_ticks(a)?
                    }
                    _ => return Err(unsupported(e)),
                };
                let value = self.time_value(name, ticks, 0, 0);
                self.civil_out(&args[0], value)?;
                return Ok(None);
            }
            ("get_MinValue", []) => self.time_value(name, 0, 0, 0),
            ("get_MaxValue", []) => self.time_value(
                name,
                if date { MAX_DATE / DAY * DAY } else { DAY - 1 },
                0,
                0,
            ),
            ("FromDateTime", [dt]) => {
                let ticks = self.civil_ticks(dt, "System.DateTime")?;
                self.time_value(
                    name,
                    if date { ticks / DAY * DAY } else { ticks % DAY },
                    0,
                    0,
                )
            }
            ("FromDayNumber", [v]) if date => {
                self.time_value(name, day_ticks(i64::from(v.as_i32()?))?, 0, 0)
            }
            ("get_DayNumber", []) if date => Value::I32((t / DAY) as i32),
            ("get_DayOfWeek", []) if date => Value::I32(((t / DAY + 1) % 7) as i32),
            ("get_DayOfYear", []) if date => {
                Value::I32((t / DAY - days_before_year(date_parts(t)?.0) + 1) as i32)
            }
            ("get_Year", []) if date => Value::I32(date_parts(t)?.0),
            ("get_Month", []) if date => Value::I32(date_parts(t)?.1),
            ("get_Day", []) if date => Value::I32(date_parts(t)?.2),
            ("AddDays", [v]) if date => {
                self.time_value(name, day_ticks(t / DAY + i64::from(v.as_i32()?))?, 0, 0)
            }
            ("AddMonths" | "AddYears", [v]) if date => {
                self.time_value(name, shift_months(t, n, v.as_i32()?)?, 0, 0)
            }
            ("ToDateTime", [clock, ..]) if date && a.len() <= 2 => {
                let kind = if a.len() == 2 { a[1].as_i32()? } else { 0 };
                if !(0..=2).contains(&kind) {
                    return Err(managed("System.ArgumentException", "invalid DateTimeKind").into());
                }
                self.time_value(
                    "System.DateTime",
                    t + self.civil_ticks(clock, "System.TimeOnly")?,
                    kind,
                    0,
                )
            }
            ("FromTimeSpan", [span]) if !date => {
                self.time_value(name, within_day(self.timespan_ticks(span)?)?, 0, 0)
            }
            ("ToTimeSpan", []) if !date => self.time_value("System.TimeSpan", t, 0, 0),
            ("get_Ticks", []) if !date => Value::I64(t),
            (
                "get_Hour" | "get_Minute" | "get_Second" | "get_Millisecond" | "get_Microsecond"
                | "get_Nanosecond",
                [],
            ) if !date => {
                let [h, m, s, ms, us] = clock_parts(t);
                Value::I32(match n {
                    "get_Hour" => h,
                    "get_Minute" => m,
                    "get_Second" => s,
                    "get_Millisecond" => ms,
                    "get_Microsecond" => us,
                    _ => (t % 10 * 100) as i32,
                })
            }
            ("Add" | "AddHours" | "AddMinutes", [v, ..]) if !date && a.len() <= 2 => {
                let delta = match n {
                    "Add" => self.timespan_ticks(v)?,
                    _ => {
                        let ticks =
                            v.as_f64()? * if n == "AddHours" { HOUR } else { MINUTE } as f64;
                        // FCVTZS on the arm64 reference runtime truncates
                        // and saturates, with NaN converting to zero.
                        ticks as i64
                    }
                };
                // Split first so even a TimeSpan at Int64.MaxValue can wrap safely.
                let sum = t + delta.rem_euclid(DAY);
                if let Some(days) = a.get(1) {
                    self.civil_out(days, Value::I32((delta.div_euclid(DAY) + sum / DAY) as i32))?;
                }
                self.time_value(name, sum % DAY, 0, 0)
            }
            ("IsBetween", [start, end]) if !date => {
                let s = self.civil_ticks(start, name)?;
                let e = self.civil_ticks(end, name)?;
                Value::I32(i32::from((t - s).rem_euclid(DAY) < (e - s).rem_euclid(DAY)))
            }
            ("op_Subtraction", [x, y]) if !date => {
                let diff = self.civil_ticks(x, name)? - self.civil_ticks(y, name)?;
                self.time_value("System.TimeSpan", diff.rem_euclid(DAY), 0, 0)
            }
            ("Deconstruct", _) if date && a.len() == 3 || !date && (2..=5).contains(&a.len()) => {
                let parts = if date {
                    let (y, m, d) = date_parts(t)?;
                    [y, m, d, 0, 0]
                } else {
                    clock_parts(t)
                };
                for (dest, part) in a.iter().zip(parts) {
                    self.civil_out(dest, Value::I32(part))?;
                }
                return Ok(None);
            }
            (
                "op_Equality"
                | "op_Inequality"
                | "op_GreaterThan"
                | "op_GreaterThanOrEqual"
                | "op_LessThan"
                | "op_LessThanOrEqual",
                [x, y],
            ) => compare_value(n, self.civil_ticks(x, name)?, self.civil_ticks(y, name)?),
            ("Equals", [other]) => Value::I32(i32::from(
                self.time_equal(&args[0], other)?.unwrap_or(false),
            )),
            ("CompareTo", [Value::Null]) => Value::I32(1),
            ("CompareTo", [other]) => {
                let rhs = self.civil_ticks(other, name).map_err(|_| {
                    managed("System.ArgumentException", "incompatible time comparison")
                })?;
                Value::I32(t.cmp(&rhs) as i32)
            }
            ("GetHashCode", []) => Value::I32(if date {
                (t / DAY) as i32
            } else {
                hash_ticks(t)
            }),
            ("TryFormat", [dest, written, format, provider])
                if matches!(
                    p[0].as_str(),
                    "System.Span`1[System.Char]" | "System.Span`1[System.Byte]"
                ) =>
            {
                let fmt = self.span_char_text(format)?;
                let text = self.civil_text(date, t, &fmt, provider)?;
                let units = if p[0].contains("Byte") {
                    String::from_utf16_lossy(&text)
                        .bytes()
                        .map(|c| Value::I32(i32::from(c)))
                        .collect::<Vec<_>>()
                } else {
                    text.into_iter().map(|c| Value::I32(i32::from(c))).collect()
                };
                let (_, _, _, len) = self.span_parts(dest)?;
                let fits = units.len() <= len as usize;
                if fits {
                    self.span_write_values(dest, 0, &units)?;
                }
                self.civil_out(
                    written,
                    Value::I32(if fits { units.len() as i32 } else { 0 }),
                )?;
                Value::I32(i32::from(fits))
            }
            ("ToString", _) if a.len() <= 2 => {
                let (pattern, provider) = if p.first().is_some_and(|s| s == "System.String") {
                    (
                        if a[0] == Value::Null {
                            vec![]
                        } else {
                            self.string_value(&a[0])?.to_vec()
                        },
                        a.get(1),
                    )
                } else {
                    (vec![], a.first())
                };
                let text = self.civil_text(date, t, &pattern, provider.unwrap_or(&Value::Null))?;
                Value::Object(self.string_utf16(text)?)
            }
            ("ToShortDateString" | "ToLongDateString", []) if date => {
                let text = self.civil_text(
                    true,
                    t,
                    &[if n == "ToLongDateString" { 68 } else { 100 }],
                    &Value::Null,
                )?;
                Value::Object(self.string_utf16(text)?)
            }
            ("ToShortTimeString" | "ToLongTimeString", []) if !date => {
                let text = self.civil_text(
                    false,
                    t,
                    &[if n == "ToLongTimeString" { 84 } else { 116 }],
                    &Value::Null,
                )?;
                Value::Object(self.string_utf16(text)?)
            }
            _ => return Err(unsupported(e)),
        };
        Ok(Some(value))
    }

    pub(super) fn civil_text(
        &mut self,
        date: bool,
        t: i64,
        pattern: &[u16],
        provider: &Value,
    ) -> VmResult<Vec<u16>> {
        let pattern = if pattern.is_empty() {
            if date { &[100u16][..] } else { &[116u16][..] }
        } else {
            pattern
        };
        if let &[c] = pattern {
            let invariant = standard_format(date, c)?;
            if let Some(fmt) = invariant {
                return self.time_format_date(
                    t,
                    &fmt.encode_utf16().collect::<Vec<_>>(),
                    0,
                    None,
                    &format::DateFormat::invariant(),
                );
            }
        } else {
            let mut quoted = None;
            let mut iter = pattern.iter().copied();
            while let Some(c) = iter.next() {
                if c == b'\\' as u16 {
                    iter.next();
                    continue;
                }
                if let Some(q) = quoted {
                    if q == c {
                        quoted = None
                    }
                    continue;
                }
                if c == 34 || c == 39 {
                    quoted = Some(c);
                    continue;
                }
                let forbidden = if date { "fhHmsFtzK:" } else { "dMygzK/" };
                if c < 128 && forbidden.contains(c as u8 as char) {
                    return Err(format_error().into());
                }
            }
        }
        let data = self.globalization_date_format(provider)?;
        self.time_format_date(t, pattern, 0, None, &data)
    }
}
