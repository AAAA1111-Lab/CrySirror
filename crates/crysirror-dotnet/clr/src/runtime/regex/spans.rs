//! Span inputs retain their managed backing owner. Enumerator copies carry
//! independent cursors and reread mutable span contents on each MoveNext.
use super::*;

pub(super) fn operation(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    p: &[&str],
    r: &str,
) -> VmResult<Option<Value>> {
    let method = e.name.as_str();
    let instance = e.signature.has_this;
    let expected = match method {
        "Count" => "System.Int32",
        "IsMatch" => "System.Boolean",
        "EnumerateMatches" => VALUE_ENUM,
        _ => return Err(unsupported(e)),
    };
    if r != expected || p.first() != Some(&CHAR_SPAN) {
        return Err(unsupported(e));
    }
    let (regex, input, start) = if instance {
        if p != [CHAR_SPAN] && p != [CHAR_SPAN, "System.Int32"] {
            return Err(unsupported(e));
        }
        (
            args[0].clone(),
            args[1].clone(),
            args.get(2).map(Value::as_i32).transpose()?,
        )
    } else {
        if p.len() < 2
            || p[1] != "System.String"
            || !(p[2..].is_empty()
                || p[2..] == [OPTIONS_TYPE]
                || p[2..] == [OPTIONS_TYPE, "System.TimeSpan"])
        {
            return Err(unsupported(e));
        }
        let default = if p.len() == 3 {
            Some(defaults::get(vm)?)
        } else {
            None
        };
        let options = args.get(2).map(Value::as_i32).transpose()?.unwrap_or(0);
        string_arg(vm, &args[1], "pattern")?;
        engine::validate_options(options)?;
        let ticks = if let Some(ticks) = default {
            validate_timeout_ticks(ticks)?
        } else {
            timeout(vm, args.get(3))?
        };
        (
            create(vm, args[1].clone(), options, ticks, None)?,
            args[0].clone(),
            None,
        )
    };
    let units = vm.span_char_text(&input)?;
    let options = number(vm, &regex, OPTIONS)?;
    let start = start.unwrap_or(if options & engine::RTL != 0 {
        units.len() as i32
    } else {
        0
    });
    checked_region(&units, start, None)?;
    if method == "EnumerateMatches" {
        return Ok(Some(record(
            vm,
            VALUE_ENUM,
            &[
                (OWNER, regex),
                (INPUT, input),
                (NEXT, Value::I32(start)),
                (SCAN_START, Value::I32(start)),
                (INDEX, Value::I32(0)),
                (LENGTH, Value::I32(0)),
            ],
        )));
    }
    runner::batch(vm, &regex, &input, method == "Count", |vm, session| {
        let mut at = start as usize;
        let mut count = 0;
        let mut anchor = at;
        loop {
            let found = find(
                vm,
                &regex,
                &units,
                &input,
                0,
                units.len(),
                at,
                anchor,
                if method == "IsMatch" { 0 } else { 1 },
                session,
            )?;
            if method == "IsMatch" {
                return Ok(Some(Value::I32(i32::from(found.is_some()))));
            }
            let Some(found) = found else { break };
            count += 1;
            let Some(next) = next_start(options, &found, 0, units.len()) else {
                break;
            };
            anchor = continuation_start(options, &found);
            at = next;
        }
        Ok(Some(Value::I32(count)))
    })
}

pub(super) fn value_call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    owner: &str,
    p: &[&str],
    r: &str,
) -> VmResult<Option<Value>> {
    if !e.signature.has_this || !p.is_empty() {
        return Err(unsupported(e));
    }
    let receiver = &args[0];
    if owner == VALUE_MATCH && r == "System.Int32" {
        let token = match e.name.as_str() {
            "get_Index" => INDEX,
            "get_Length" => LENGTH,
            _ => return Err(unsupported(e)),
        };
        return Ok(Some(Value::I32(number(vm, receiver, token)?)));
    }
    if owner == VALUE_ENUM {
        match (e.name.as_str(), r) {
            ("GetEnumerator", VALUE_ENUM) => return Ok(Some(vm.deref(receiver)?)),
            ("get_Current", VALUE_MATCH) => {
                let index = number(vm, receiver, INDEX)?;
                let length = number(vm, receiver, LENGTH)?;
                return Ok(Some(record(
                    vm,
                    VALUE_MATCH,
                    &[(INDEX, Value::I32(index)), (LENGTH, Value::I32(length))],
                )));
            }
            ("MoveNext", "System.Boolean") => {
                let regex = get(vm, receiver, OWNER)?;
                if matches!(regex, Value::Null) {
                    return Err(managed(
                        "System.NullReferenceException",
                        "Uninitialized Regex enumerator.",
                    )
                    .into());
                }
                let start = number(vm, receiver, NEXT)?;
                if start < 0 {
                    return Ok(Some(Value::I32(0)));
                }
                let input = get(vm, receiver, INPUT)?;
                let units = vm.span_char_text(&input)?;
                let anchor = number(vm, receiver, SCAN_START)? as usize;
                let Some(found) = find(
                    vm,
                    &regex,
                    &units,
                    &input,
                    0,
                    units.len(),
                    start as usize,
                    anchor,
                    1,
                    None,
                )?
                else {
                    set(vm, receiver, NEXT, Value::I32(-1))?;
                    return Ok(Some(Value::I32(0)));
                };
                let options = number(vm, &regex, OPTIONS)?;
                let anchor = continuation_start(options, &found);
                set(vm, receiver, SCAN_START, Value::I32(anchor as i32))?;
                let next = next_start(options, &found, 0, units.len())
                    .map(|n| n as i32)
                    .unwrap_or(-1);
                set(vm, receiver, NEXT, Value::I32(next))?;
                set(vm, receiver, INDEX, Value::I32(found.start as i32))?;
                set(
                    vm,
                    receiver,
                    LENGTH,
                    Value::I32((found.end - found.start) as i32),
                )?;
                return Ok(Some(Value::I32(1)));
            }
            _ => {}
        }
    }
    Err(unsupported(e))
}
