// SPDX-License-Identifier: MPL-2.0
//! Library functions beyond the original AdvHD subset: metatables,
//! coroutines, protected calls with error values, chunk loading and
//! `require`, the Lua 5.1 compatibility functions, LuaJIT's `bit` library
//! and the parts of `os`/`debug` engine scripts use. The set opened follows
//! the VM's `Dialect`.
use crate::interp::{CoStatus, Host, Lua, LuaError, error_value};
use crate::stdlib::Builtin;
use crate::value::{Cell, Dialect, Value};
use anyhow::{Context, Result, bail, ensure};

fn arg(args: &[Value], n: usize) -> Value {
    args.get(n).cloned().unwrap_or_default()
}

fn int(args: &[Value], n: usize, name: &str) -> Result<i64> {
    match args.get(n) {
        Some(v) => v.to_number().and_then(|v| v.as_f64()).map(|f| f as i64)
            .with_context(|| format!("bad argument #{} to '{name}' (number expected, got {})", n + 1, v.type_name())),
        None => bail!("bad argument #{} to '{name}' (number expected, got no value)", n + 1),
    }
}

fn num(args: &[Value], n: usize, name: &str) -> Result<f64> {
    args.get(n).and_then(|v| v.to_number()).and_then(|v| v.as_f64())
        .with_context(|| format!("bad argument #{} to '{name}' (number expected)", n + 1))
}

fn out_num(lua: &Lua, v: f64) -> Value {
    if lua.dialect == Dialect::Lua53 && v.fract() == 0. && v.abs() < 9.2e18 { Value::Int(v as i64) } else { Value::Num(v) }
}

/// LuaJIT `bit` semantics: arguments wrap to signed 32-bit integers.
fn tobit(v: &Value) -> Result<i32> {
    let f = v.to_number().and_then(|n| n.as_f64()).context("bad argument to bit function (number expected)")?;
    // lj_num2bit: add 2^52+2^51 and take the low 32 bits.
    let bits = (f + 6_755_399_441_055_744.0).to_bits() as u32;
    Ok(bits as i32)
}

pub fn open(lua: &mut Lua) {
    use Builtin::*;
    let g = |lua: &mut Lua, name: &str, id: Builtin| {
        let f = lua.builtin(id, vec![]);
        lua.set_global(name, f).expect("globals");
    };
    for (name, id) in [
        ("setmetatable", SetMetatable), ("getmetatable", GetMetatable), ("xpcall", XPCall), ("load", Load),
        ("loadstring", LoadString), ("require", Require), ("dofile", DoFile), ("collectgarbage", CollectGarbage),
    ] {
        g(lua, name, id);
    }
    if lua.dialect != Dialect::Lua53 {
        g(lua, "setfenv", SetFenv);
        g(lua, "getfenv", GetFenv);
        g(lua, "module", Module);
    }
    let co = lua.new_table();
    for (name, id) in [
        ("create", CoCreate), ("resume", CoResume), ("yield", CoYield), ("status", CoStatusFn), ("wrap", CoWrap),
        ("running", CoRunning), ("isyieldable", CoIsYieldable),
    ] {
        let f = lua.builtin(id, vec![]);
        lua.set_field(co, name, f).expect("coroutine");
    }
    lua.set_global("coroutine", Value::Table(co)).expect("globals");
    // math additions
    if let Value::Table(math) = lua.global("math") {
        for (name, id) in [
            ("pow", MathPow), ("ldexp", MathLdexp), ("frexp", MathFrexp), ("log10", MathLog10), ("atan", MathAtan),
            ("atan2", MathAtan2), ("tan", MathTan), ("asin", MathAsin), ("acos", MathAcos), ("sinh", MathSinh),
            ("cosh", MathCosh), ("tanh", MathTanh), ("deg", MathDeg), ("rad", MathRad), ("mod", MathFmodCompat),
        ] {
            let f = lua.builtin(id, vec![]);
            lua.set_field(math, name, f).expect("math");
        }
    }
    if let Value::Table(table) = lua.global("table") {
        for (name, id) in [("getn", TableGetn), ("maxn", TableMaxn), ("foreach", TableForeach), ("foreachi", TableForeachi), ("pack", TablePack)] {
            let f = lua.builtin(id, vec![]);
            lua.set_field(table, name, f).expect("table");
        }
    }
    if lua.dialect == Dialect::LuaJit {
        let bit = lua.new_table();
        for (name, id) in [
            ("tobit", BitToBit), ("tohex", BitToHex), ("bnot", BitNot), ("band", BitAnd), ("bor", BitOr), ("bxor", BitXor),
            ("lshift", BitLshift), ("rshift", BitRshift), ("arshift", BitArshift), ("rol", BitRol), ("ror", BitRor), ("bswap", BitBswap),
        ] {
            let f = lua.builtin(id, vec![]);
            lua.set_field(bit, name, f).expect("bit");
        }
        lua.set_global("bit", Value::Table(bit)).expect("globals");
        let jit = lua.new_table();
        let _ = lua.set_field(jit, "version", Value::str("LuaJIT 2.1.0-beta3"));
        let _ = lua.set_field(jit, "version_num", Value::Int(20100));
        let _ = lua.set_field(jit, "os", Value::str("Other"));
        let _ = lua.set_field(jit, "arch", Value::str("arm64"));
        let off = lua.builtin(NoOp, vec![]);
        for name in ["on", "off", "flush"] {
            let _ = lua.set_field(jit, name, off.clone());
        }
        lua.set_global("jit", Value::Table(jit)).expect("globals");
    }
    let os = lua.new_table();
    for (name, id) in [("time", OsTime), ("clock", OsClock), ("date", OsDate), ("getenv", OsGetenv), ("difftime", OsDifftime)] {
        let f = lua.builtin(id, vec![]);
        lua.set_field(os, name, f).expect("os");
    }
    lua.set_global("os", Value::Table(os)).expect("globals");
    let debug = lua.new_table();
    for (name, id) in [("traceback", DebugTraceback), ("getinfo", DebugGetinfo), ("getlocal", DebugGetlocal)] {
        let f = lua.builtin(id, vec![]);
        lua.set_field(debug, name, f).expect("debug");
    }
    lua.set_global("debug", Value::Table(debug)).expect("globals");
    let package = lua.new_table();
    let loaded = lua.loaded;
    let preload = lua.new_table();
    let _ = lua.set_field(package, "loaded", Value::Table(loaded));
    let _ = lua.set_field(package, "preload", Value::Table(preload));
    let _ = lua.set_field(package, "path", Value::str("?.lua;?/init.lua"));
    let _ = lua.set_field(package, "cpath", Value::str(""));
    lua.set_global("package", Value::Table(package)).expect("globals");
    let globals = lua.globals;
    let _ = lua.set_global("_G", Value::Table(globals));
    let version = match lua.dialect {
        Dialect::Lua53 => "Lua 5.3",
        _ => "Lua 5.1",
    };
    let _ = lua.set_global("_VERSION", Value::str(version));
    for (name, lib) in [("string", "string"), ("table", "table"), ("math", "math"), ("coroutine", "coroutine"), ("os", "os"), ("debug", "debug"), ("package", "package"), ("_G", "_G"), ("bit", "bit")] {
        let v = lua.global(lib);
        if !v.is_nil() {
            let _ = lua.set_field(loaded, name, v);
        }
    }
}

pub fn call(lua: &mut Lua, host: &mut dyn Host, id: Builtin, state: &[Value], args: Vec<Value>) -> Result<Vec<Value>> {
    use Builtin::*;
    Ok(match id {
        NoOp => vec![],
        SetMetatable => {
            let Value::Table(t) = arg(&args, 0) else { bail!("bad argument #1 to 'setmetatable' (table expected)") };
            let meta = match arg(&args, 1) {
                Value::Nil => None,
                Value::Table(m) => Some(m),
                _ => bail!("bad argument #2 to 'setmetatable' (nil or table expected)"),
            };
            if let Some(old) = lua.table(t)?.meta {
                ensure!(lua.table(old)?.get_str("__metatable").is_nil(), "cannot change a protected metatable");
            }
            lua.table_mut(t)?.meta = meta;
            vec![Value::Table(t)]
        }
        GetMetatable => {
            let v = arg(&args, 0);
            match lua.metatable(&v) {
                Some(m) => {
                    let protected = lua.table(m)?.get_str("__metatable");
                    if protected.is_nil() { vec![Value::Table(m)] } else { vec![protected] }
                }
                None => vec![Value::Nil],
            }
        }
        XPCall => {
            let mut it = args.into_iter();
            let f = it.next().unwrap_or_default();
            let handler = it.next().unwrap_or_default();
            match lua.call(&f, it.collect(), host) {
                Ok(mut r) => {
                    r.insert(0, Value::Bool(true));
                    r
                }
                Err(e) => {
                    let value = error_value(&e);
                    let mut out = vec![Value::Bool(false)];
                    out.extend(lua.call(&handler, vec![value], host)?);
                    out
                }
            }
        }
        Load | LoadString => {
            let chunk = arg(&args, 0);
            let source = match &chunk {
                Value::Str(s) => s.to_vec(),
                Value::Function(_) => {
                    let mut out = Vec::new();
                    loop {
                        let piece = lua.call(&chunk, vec![], host)?.into_iter().next().unwrap_or_default();
                        match piece {
                            Value::Str(s) if !s.is_empty() => out.extend_from_slice(&s),
                            _ => break,
                        }
                    }
                    out
                }
                other => bail!("bad argument #1 to 'load' (string expected, got {})", other.type_name()),
            };
            let name = match arg(&args, 1) {
                Value::Str(s) => String::from_utf8_lossy(&s).into_owned(),
                _ => String::from_utf8_lossy(&source).into_owned(),
            };
            let proto = match crate::loader::load_any(&source, &name, lua.dialect) {
                Ok(p) => p,
                Err(e) => return Ok(vec![Value::Nil, error_value(&e)]),
            };
            let env = match args.get(3) {
                Some(v @ Value::Table(_)) if id == Load => v.clone(),
                _ => Value::Table(lua.globals),
            };
            vec![lua.load_with_env(proto, env)?]
        }
        Require => {
            let name = String::from_utf8_lossy(arg(&args, 0).as_bytes().context("bad argument #1 to 'require' (string expected)")?).into_owned();
            let loaded = lua.loaded;
            let cached = lua.table(loaded)?.get_str(&name);
            if !cached.is_nil() {
                return Ok(vec![cached]);
            }
            let preload = match lua.global("package") {
                Value::Table(p) => lua.table(p)?.get_str("preload"),
                _ => Value::Nil,
            };
            let mut loader = match preload {
                Value::Table(p) => lua.table(p)?.get_str(&name),
                _ => Value::Nil,
            };
            if loader.is_nil() {
                loader = host.require(lua, &name)?.with_context(|| format!("module '{name}' not found"))?;
            }
            // `require` is a C frame between the caller and the module chunk.
            let result = lua.call_native(&loader, vec![Value::str(&name)], args.clone(), host)?.into_iter().next().unwrap_or_default();
            let cached = lua.table(loaded)?.get_str(&name);
            let value = if !result.is_nil() { result } else if !cached.is_nil() { cached } else { Value::Bool(true) };
            lua.table_mut(loaded)?.set(&Value::str(&name), value.clone())?;
            vec![value]
        }
        DoFile => {
            let name = String::from_utf8_lossy(arg(&args, 0).as_bytes().context("dofile name")?).into_owned();
            let chunk = host.require(lua, &name)?.with_context(|| format!("cannot open {name}"))?;
            lua.call(&chunk, vec![], host)?
        }
        CollectGarbage => match arg(&args, 0).as_bytes() {
            Some(b"count") => vec![Value::Num(lua.tables.live() as f64 * 0.0625), Value::Int(0)],
            _ => vec![Value::Int(0)],
        },
        SetFenv => {
            let (target, env) = (arg(&args, 0), arg(&args, 1));
            ensure!(matches!(env, Value::Table(_)), "bad argument #2 to 'setfenv' (table expected)");
            let f = match target {
                Value::Function(f) => Some(f),
                Value::Int(_) | Value::Num(_) => None,
                _ => bail!("bad argument #1 to 'setfenv'"),
            };
            if let Some(f) = f {
                // Rebind this closure's environment upvalue to a fresh cell.
                if let Some(Some(index)) = lua.funcs.get(f.0).map(|func| match func {
                    crate::value::Function::Lua { proto, .. } => proto.env_upvalue,
                    _ => None,
                }) {
                    let cell = lua.cells.insert(Cell::Closed(env.clone()));
                    if let Some(crate::value::Function::Lua { upvalues, .. }) = lua.funcs.get_mut(f.0) {
                        upvalues[usize::from(index)] = cell;
                    }
                }
            } else if let Value::Table(t) = env {
                // setfenv(0/1, t): the global table of the running code.
                lua.globals = t;
            }
            vec![target]
        }
        GetFenv => {
            let target = arg(&args, 0);
            let env = match target {
                Value::Function(f) => lua.function_env(f).map(|c| lua.cell_get(c)),
                _ => None,
            };
            vec![env.unwrap_or(Value::Table(lua.globals))]
        }
        Module => {
            // Lua 5.1 module(name, ...): package.loaded[name] = table, set as globals path.
            let name = String::from_utf8_lossy(arg(&args, 0).as_bytes().context("bad argument #1 to 'module'")?).into_owned();
            let loaded = lua.loaded;
            let existing = lua.table(loaded)?.get_str(&name);
            let module = match existing {
                Value::Table(t) => t,
                _ => {
                    let mut cur = lua.globals;
                    for part in name.split('.') {
                        let next = lua.table(cur)?.get_str(part);
                        cur = match next {
                            Value::Table(t) => t,
                            _ => {
                                let t = lua.new_table();
                                lua.table_mut(cur)?.set(&Value::str(part), Value::Table(t))?;
                                t
                            }
                        };
                    }
                    cur
                }
            };
            lua.set_field(module, "_NAME", Value::str(&name))?;
            lua.set_field(module, "_M", Value::Table(module))?;
            lua.table_mut(loaded)?.set(&Value::str(&name), Value::Table(module))?;
            for opt in args.iter().skip(1) {
                lua.call(opt, vec![Value::Table(module)], host)?;
            }
            vec![]
        }
        CoCreate => {
            let f = arg(&args, 0);
            ensure!(matches!(f, Value::Function(_)), "bad argument #1 to 'create' (function expected)");
            vec![lua.create_thread(f)]
        }
        CoResume => {
            let mut it = args.into_iter();
            let Some(Value::Thread(co)) = it.next() else { bail!("bad argument #1 to 'resume' (coroutine expected)") };
            match lua.resume(co, it.collect(), host)? {
                Ok(mut values) => {
                    values.insert(0, Value::Bool(true));
                    values
                }
                Err(e) => vec![Value::Bool(false), e],
            }
        }
        CoYield => {
            lua.request_yield(args)?;
            vec![]
        }
        CoStatusFn => {
            let Value::Thread(co) = arg(&args, 0) else { bail!("bad argument #1 to 'status' (coroutine expected)") };
            vec![Value::str(match lua.thread_status(co) {
                CoStatus::Suspended => "suspended",
                CoStatus::Running => "running",
                CoStatus::Normal => "normal",
                CoStatus::Dead => "dead",
            })]
        }
        CoWrap => {
            let co = lua.create_thread(arg(&args, 0));
            vec![lua.builtin(CoWrapCall, vec![co])]
        }
        CoWrapCall => {
            let Some(Value::Thread(co)) = state.first().cloned() else { bail!("coroutine.wrap state") };
            match lua.resume(co, args, host)? {
                Ok(values) => values,
                Err(e) => return Err(anyhow::Error::new(LuaError(e))),
            }
        }
        CoRunning => match lua.running_thread() {
            Some(t) => vec![Value::Thread(t), Value::Bool(false)],
            None if lua.dialect == Dialect::Lua53 => vec![Value::Nil, Value::Bool(true)],
            None => vec![Value::Nil],
        },
        CoIsYieldable => vec![Value::Bool(lua.yieldable())],
        MathPow => vec![Value::Num(num(&args, 0, "pow")?.powf(num(&args, 1, "pow")?))],
        MathLdexp => vec![Value::Num(num(&args, 0, "ldexp")? * 2f64.powi(int(&args, 1, "ldexp")? as i32))],
        MathFrexp => {
            let x = num(&args, 0, "frexp")?;
            if x == 0. || !x.is_finite() {
                vec![Value::Num(x), Value::Int(0)]
            } else {
                let e = x.abs().log2().floor() as i32 + 1;
                vec![Value::Num(x / 2f64.powi(e)), Value::Int(i64::from(e))]
            }
        }
        MathLog10 => vec![Value::Num(num(&args, 0, "log10")?.log10())],
        MathAtan => match args.get(1) {
            Some(Value::Nil) | None => vec![Value::Num(num(&args, 0, "atan")?.atan())],
            Some(_) => vec![Value::Num(num(&args, 0, "atan")?.atan2(num(&args, 1, "atan")?))],
        },
        MathAtan2 => vec![Value::Num(num(&args, 0, "atan2")?.atan2(num(&args, 1, "atan2")?))],
        MathTan => vec![Value::Num(num(&args, 0, "tan")?.tan())],
        MathAsin => vec![Value::Num(num(&args, 0, "asin")?.asin())],
        MathAcos => vec![Value::Num(num(&args, 0, "acos")?.acos())],
        MathSinh => vec![Value::Num(num(&args, 0, "sinh")?.sinh())],
        MathCosh => vec![Value::Num(num(&args, 0, "cosh")?.cosh())],
        MathTanh => vec![Value::Num(num(&args, 0, "tanh")?.tanh())],
        MathDeg => vec![Value::Num(num(&args, 0, "deg")?.to_degrees())],
        MathRad => vec![Value::Num(num(&args, 0, "rad")?.to_radians())],
        MathFmodCompat => vec![Value::Num(num(&args, 0, "mod")? % num(&args, 1, "mod")?)],
        TableGetn => {
            let Value::Table(t) = arg(&args, 0) else { bail!("bad argument #1 to 'getn' (table expected)") };
            vec![Value::Int(lua.table(t)?.len())]
        }
        TableMaxn => {
            let Value::Table(t) = arg(&args, 0) else { bail!("bad argument #1 to 'maxn' (table expected)") };
            let mut max = 0f64;
            for (k, _) in lua.table(t)?.values() {
                if let Some(v) = k.as_f64() {
                    max = max.max(v);
                }
            }
            vec![out_num(lua, max)]
        }
        TableForeach | TableForeachi => {
            let Value::Table(t) = arg(&args, 0) else { bail!("bad argument #1 to 'foreach' (table expected)") };
            let f = arg(&args, 1);
            let pairs: Vec<(Value, Value)> = if id == TableForeachi {
                let n = lua.table(t)?.len();
                (1..=n).map(|i| (Value::Int(i), lua.table(t).map(|t| t.get_int(i)).unwrap_or_default())).collect()
            } else {
                lua.table(t)?.values().filter(|(_, v)| !v.is_nil()).map(|(k, v)| (k, v.clone())).collect()
            };
            for (k, v) in pairs {
                let r = lua.call(&f, vec![k, v], host)?;
                if let Some(v) = r.into_iter().next().filter(|v| !v.is_nil()) {
                    return Ok(vec![v]);
                }
            }
            vec![]
        }
        TablePack => {
            let t = lua.new_table();
            let n = args.len();
            for (i, v) in args.into_iter().enumerate() {
                lua.table_mut(t)?.set(&Value::Int(i as i64 + 1), v)?;
            }
            lua.set_field(t, "n", Value::Int(n as i64))?;
            vec![Value::Table(t)]
        }
        BitToBit => vec![Value::Num(f64::from(tobit(&arg(&args, 0))?))],
        BitToHex => {
            let x = tobit(&arg(&args, 0))? as u32;
            let n = match args.get(1) {
                Some(v) if !v.is_nil() => tobit(v)?,
                _ => 8,
            };
            let upper = n < 0;
            let n = n.unsigned_abs().min(8) as usize;
            let text = if upper { format!("{x:08X}") } else { format!("{x:08x}") };
            vec![Value::str(&text[8 - n..])]
        }
        BitNot => vec![Value::Num(f64::from(!tobit(&arg(&args, 0))?))],
        BitAnd | BitOr | BitXor => {
            let mut acc = tobit(&arg(&args, 0))?;
            for v in args.iter().skip(1) {
                let x = tobit(v)?;
                acc = match id {
                    BitAnd => acc & x,
                    BitOr => acc | x,
                    _ => acc ^ x,
                };
            }
            vec![Value::Num(f64::from(acc))]
        }
        BitLshift | BitRshift | BitArshift | BitRol | BitRor => {
            let x = tobit(&arg(&args, 0))?;
            let n = (tobit(&arg(&args, 1))? & 31) as u32;
            let v = match id {
                BitLshift => ((x as u32) << n) as i32,
                BitRshift => ((x as u32) >> n) as i32,
                BitArshift => x >> n,
                BitRol => (x as u32).rotate_left(n) as i32,
                _ => (x as u32).rotate_right(n) as i32,
            };
            vec![Value::Num(f64::from(v))]
        }
        BitBswap => vec![Value::Num(f64::from(tobit(&arg(&args, 0))?.swap_bytes()))],
        OsTime => {
            match arg(&args, 0) {
                Value::Table(t) => {
                    let field = |k: &str, d: i64| lua.table(t).ok().and_then(|t| t.get_str(k).as_f64()).map_or(d, |v| v as i64);
                    let (y, m, d) = (field("year", 1970), field("month", 1), field("day", 1));
                    let (h, mi, s) = (field("hour", 12), field("min", 0), field("sec", 0));
                    vec![out_num(lua, (days_from_civil(y, m, d) * 86400 + h * 3600 + mi * 60 + s) as f64)]
                }
                _ => {
                    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                    vec![out_num(lua, now as f64)]
                }
            }
        }
        OsClock => {
            static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
            vec![Value::Num(START.get_or_init(std::time::Instant::now).elapsed().as_secs_f64())]
        }
        OsDifftime => vec![Value::Num(num(&args, 0, "difftime")? - args.get(1).and_then(|v| v.as_f64()).unwrap_or(0.))],
        OsDate => {
            let format = match arg(&args, 0) {
                Value::Str(s) => String::from_utf8_lossy(&s).into_owned(),
                _ => "%c".into(),
            };
            let t = match args.get(1).and_then(|v| v.as_f64()) {
                Some(t) => t as i64,
                None => std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0),
            };
            let format = format.strip_prefix('!').unwrap_or(&format).to_string();
            let (y, m, d) = civil_from_days(t.div_euclid(86400));
            let secs = t.rem_euclid(86400);
            let (h, mi, s) = (secs / 3600, secs / 60 % 60, secs % 60);
            let wday = (t.div_euclid(86400) + 4).rem_euclid(7) + 1;
            if format.starts_with("*t") {
                let tab = lua.new_table();
                for (k, v) in [("year", y), ("month", m), ("day", d), ("hour", h), ("min", mi), ("sec", s), ("wday", wday)] {
                    lua.set_field(tab, k, Value::Int(v))?;
                }
                lua.set_field(tab, "isdst", Value::Bool(false))?;
                vec![Value::Table(tab)]
            } else {
                let mut out = String::new();
                let mut chars = format.chars();
                while let Some(c) = chars.next() {
                    if c != '%' {
                        out.push(c);
                        continue;
                    }
                    match chars.next() {
                        Some('Y') => out.push_str(&y.to_string()),
                        Some('y') => out.push_str(&format!("{:02}", y % 100)),
                        Some('m') => out.push_str(&format!("{m:02}")),
                        Some('d') => out.push_str(&format!("{d:02}")),
                        Some('H') => out.push_str(&format!("{h:02}")),
                        Some('M') => out.push_str(&format!("{mi:02}")),
                        Some('S') => out.push_str(&format!("{s:02}")),
                        Some('c') => out.push_str(&format!("{y:04}-{m:02}-{d:02} {h:02}:{mi:02}:{s:02}")),
                        Some('x') => out.push_str(&format!("{m:02}/{d:02}/{:02}", y % 100)),
                        Some('X') => out.push_str(&format!("{h:02}:{mi:02}:{s:02}")),
                        Some('%') => out.push('%'),
                        Some(other) => {
                            out.push('%');
                            out.push(other);
                        }
                        None => out.push('%'),
                    }
                }
                vec![Value::str(&out)]
            }
        }
        OsGetenv => vec![Value::Nil],
        DebugTraceback => {
            let message = arg(&args, 0);
            let trace = lua.traceback();
            match message {
                Value::Str(s) => vec![Value::str(&format!("{}\n{trace}", String::from_utf8_lossy(&s)))],
                Value::Nil => vec![Value::str(&trace)],
                other => vec![other],
            }
        }
        DebugGetinfo => {
            let t = lua.new_table();
            let level = arg(&args, 0).as_i64().unwrap_or(1).max(1) as usize;
            let at = lua.location(level).unwrap_or_default();
            let (src, line) = at.trim_end_matches(':').rsplit_once(':').unwrap_or(("?", "0"));
            lua.set_field(t, "short_src", Value::str(src))?;
            lua.set_field(t, "source", Value::str(&format!("@{src}")))?;
            lua.set_field(t, "currentline", Value::Int(line.parse().unwrap_or(0)))?;
            lua.set_field(t, "what", Value::str("Lua"))?;
            vec![Value::Table(t)]
        }
        DebugGetlocal => {
            // Chunks carry no local names; active slots read as Lua 5.1's
            // "(*temporary)".
            let level = arg(&args, 0).as_i64().unwrap_or(1).max(1) as usize;
            let n = arg(&args, 1).as_i64().unwrap_or(1);
            match lua.frame_local(level, n) {
                Some(v) => vec![Value::str("(*temporary)"), v],
                None => vec![Value::Nil],
            }
        }
        other => bail!("library function {other:?} is not an extension"),
    })
}

/// Days since 1970-01-01 of a proleptic Gregorian date.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}
