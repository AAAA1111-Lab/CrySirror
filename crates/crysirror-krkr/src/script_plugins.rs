// SPDX-License-Identifier: MPL-2.0
//! krkr2_extra_plugin a2b1f666, javascript and squirrel Main.cpp.
//! Contexts live on their TJS owner, never in global/static VM slots.
use crate::natives::Rt;
use boa_engine::{Context, JsString, JsValue, Source, object::JsObject, property::PropertyKey};
use crysirror_squirrel::{Callable, Interpreter};
use crysirror_tjs2::{
    Result, TjsError,
    runtime::Variant as V,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(crate) struct State {
    js: Option<Context>,
    callbacks: BTreeMap<usize, JsObject>,
    builtins: BTreeSet<String>,
    sq: Option<Interpreter>,
}
impl State {
    pub(crate) fn invalidate(&mut self, id: usize) {
        self.callbacks.remove(&id);
    }
}
fn err(e: impl std::fmt::Display) -> TjsError {
    TjsError::runtime(e.to_string())
}
fn args(rt: &Rt, a: &[V]) -> Result<Vec<Value>> {
    if a.len() > 64 {
        return Err(err("script argument limit"));
    }
    let mut count = 0;
    fn value(rt: &Rt, v: &V, depth: u32, count: &mut usize) -> Result<Value> {
        *count += 1;
        if depth >= 16 || *count > 16384 {
            return Err(err("script argument size or nesting limit"));
        }
        Ok(match v {
            V::Integer(i) => Value::from(*i),
            V::Real(f) => Value::from(*f),
            V::String(s) => Value::String(s.clone()),
            V::Void | V::Null => Value::Null,
            _ => {
                let h = v
                    .object_handle()
                    .ok_or_else(|| err("unsupported script argument"))?;
                if rt.object_is_callable(h) {
                    return Err(err("cannot copy a TJS callback into a guest VM"));
                }
                if let Some(items) = rt.array_elements(h) {
                    Value::Array(
                        items
                            .iter()
                            .map(|x| value(rt, x, depth + 1, count))
                            .collect::<Result<_>>()?,
                    )
                } else {
                    let mut map = serde_json::Map::new();
                    for (k, x) in rt.object_members(h) {
                        map.insert(k, value(rt, &x, depth + 1, count)?);
                    }
                    Value::Object(map)
                }
            }
        })
    }
    a.iter().map(|v| value(rt, v, 0, &mut count)).collect()
}
fn sq_value(rt: &mut Rt, v: Value) -> Result<V> {
    Ok(match v {
        Value::Null => V::Null,
        Value::Bool(b) => V::Integer(b.into()),
        Value::Number(n) => n
            .as_i64()
            .map_or_else(|| V::Real(n.as_f64().unwrap_or_default()), V::Integer),
        Value::String(s) => V::String(s),
        Value::Array(items) => {
            let a = items
                .into_iter()
                .map(|v| sq_value(rt, v))
                .collect::<Result<_>>()?;
            V::Object(rt.alloc_array_object(a))
        }
        Value::Object(map) => {
            if map.len() == 1
                && let Some(id) = map.get("$function").and_then(Value::as_u64)
            {
                return Ok(sq_function(rt, id.try_into().map_err(err)?));
            }
            let h = rt.alloc_dictionary_object();
            for (k, v) in map {
                let v = sq_value(rt, v)?;
                rt.set_object_member(h, k, v);
            }
            V::Object(h)
        }
    })
}
fn sq_invoke(rt: &mut Rt, target: Callable<'_>, a: &[V]) -> Result<V> {
    let args = args(rt, a)?;
    let value = rt
        .host_mut()
        .scripts
        .sq
        .as_mut()
        .ok_or_else(|| err("Squirrel not linked"))?
        .invoke(target, &args, 1_000_000)
        .map_err(err)?;
    sq_value(rt, value)
}
fn sq_function(rt: &mut Rt, id: u32) -> V {
    V::Object(rt.alloc_native_function(move |rt: &mut Rt, _, a: Vec<V>| {
        sq_invoke(rt, Callable::Closure(id), &a)
    }))
}
fn input(rt: &mut Rt, a: &[V], storage: bool) -> Result<String> {
    let text = a
        .first()
        .ok_or_else(TjsError::bad_param_count)?
        .to_tjs_string()?;
    if storage {
        rt.read_storage_text(&text, "")
    } else {
        Ok(text)
    }
}
pub(crate) fn squirrel(rt: &mut Rt) -> Result<()> {
    if rt.host().scripts.sq.is_some() {
        return Ok(());
    }
    let scripts = rt
        .global_member("Scripts")
        .object_handle()
        .ok_or_else(|| err("Scripts missing"))?;
    rt.host_mut().scripts.sq = Some(
        Interpreter::new(|_| anyhow::bail!("no host syscall on this Squirrel session"))
            .map_err(err)?,
    );
    for name in [
        "execSQ",
        "execStorageSQ",
        "loadSQ",
        "loadStorageSQ",
        "callSQ",
    ] {
        rt.register_object_native(scripts, name, move |rt: &mut Rt, _, a: Vec<V>| {
            let src = input(rt, &a, name.contains("Storage"))?;
            if name.starts_with("load") {
                let id = rt
                    .host_mut()
                    .scripts
                    .sq
                    .as_mut()
                    .unwrap()
                    .compile(&src)
                    .map_err(err)?;
                return Ok(sq_function(rt, id));
            }
            let target = if name == "callSQ" {
                Callable::Global(&src)
            } else {
                Callable::Source(&src)
            };
            sq_invoke(rt, target, &a[1..])
        });
    }
    let class = rt.alloc_native_constructor(|rt: &mut Rt, _, a: Vec<V>| {
        let name = input(rt, &a, false)?;
        let h = rt.alloc_ordinary_object();
        rt.add_object_class_info(h, "SQFunction");
        rt.register_object_native(h, "call", move |rt: &mut Rt, _, a: Vec<V>| {
            sq_invoke(rt, Callable::Global(&name), &a)
        });
        Ok(V::Object(h))
    });
    rt.add_object_class_info(class, "SQFunction");
    rt.set_global_member("SQFunction", V::Object(class));
    Ok(())
}
fn context(rt: &mut Rt) -> &mut Context {
    rt.host_mut()
        .scripts
        .js
        .as_mut()
        .expect("installed JS context")
}
fn js_value(rt: &mut Rt, v: JsValue, depth: u32, nodes: &mut usize) -> Result<V> {
    *nodes += 1;
    if depth > 24 || *nodes > 16384 {
        return Err(err("cyclic or oversized JavaScript result"));
    }
    if let Some(f) = v.as_callable() {
        if rt.host().scripts.callbacks.len() >= 4096 {
            return Err(err("JavaScript callback budget"));
        }
        let id = std::sync::Arc::new(std::sync::OnceLock::new());
        let key = id.clone();
        let h = rt.alloc_native_function(move |rt: &mut Rt, _, a: Vec<V>| {
            let f = rt
                .host()
                .scripts
                .callbacks
                .get(key.get().unwrap())
                .cloned()
                .ok_or_else(|| err("expired JS callback"))?;
            let values = args(rt, &a)?;
            let cx = context(rt);
            let a = values
                .iter()
                .map(|x| JsValue::from_json(x, cx).map_err(err))
                .collect::<Result<Vec<_>>>()?;
            let v = f.call(&JsValue::undefined(), &a, cx).map_err(err)?;
            js_value(rt, v, 0, &mut 0)
        });
        id.set(h.0).unwrap();
        rt.host_mut().scripts.callbacks.insert(h.0, f);
        return Ok(V::Object(h));
    }
    if let Some(o) = v.as_object() {
        if o.is_array() {
            let n = o
                .get(boa_engine::js_string!("length"), context(rt))
                .map_err(err)?
                .as_number()
                .unwrap_or_default() as usize;
            if n > 16384 {
                return Err(err("JavaScript array limit"));
            }
            let mut a = Vec::with_capacity(n);
            for i in 0..n {
                let v = o.get(i as u32, context(rt)).map_err(err)?;
                a.push(js_value(rt, v, depth + 1, nodes)?);
            }
            return Ok(V::Object(rt.alloc_array_object(a)));
        }
        let h = rt.alloc_dictionary_object();
        for key in o.own_property_keys(context(rt)).map_err(err)? {
            if matches!(key, PropertyKey::Symbol(_)) {
                continue;
            }
            let v = o.get(key.clone(), context(rt)).map_err(err)?;
            let v = js_value(rt, v, depth + 1, nodes)?;
            rt.set_object_member(h, key.to_string(), v);
        }
        return Ok(V::Object(h));
    }
    Ok(if v.is_undefined() {
        V::Void
    } else if v.is_null() {
        V::Null
    } else if let Some(s) = v.as_string() {
        V::String(s.to_std_string_escaped())
    } else if let Some(b) = v.as_boolean() {
        V::Integer(b.into())
    } else if let Some(n) = v.as_number() {
        if n.fract() == 0. && n.abs() <= 9007199254740991. {
            V::Integer(n as i64)
        } else {
            V::Real(n)
        }
    } else {
        return Err(err("unsupported JavaScript value"));
    })
}
fn expose_globals(rt: &mut Rt) -> Result<()> {
    let Some(h) = rt.global_member("jsglobal").object_handle() else {
        return Ok(());
    };
    let o = context(rt).global_object();
    for key in o.own_property_keys(context(rt)).map_err(err)? {
        let PropertyKey::String(key) = key else {
            continue;
        };
        let name = key.to_std_string_escaped();
        if rt.host().scripts.builtins.contains(&name) || rt.has_object_member(h, &name) {
            continue;
        }
        let get = name.clone();
        let set = name.clone();
        rt.register_object_native_property(
            h,
            name,
            move |rt, _| {
                let cx = context(rt);
                let v = cx
                    .global_object()
                    .get(JsString::from(get.as_str()), cx)
                    .map_err(err)?;
                js_value(rt, v, 0, &mut 0)
            },
            move |rt, _, value| {
                let v = args(rt, &[value])?;
                let cx = context(rt);
                let v = JsValue::from_json(&v[0], cx).map_err(err)?;
                cx.global_object()
                    .set(JsString::from(set.as_str()), v, true, cx)
                    .map_err(err)?;
                Ok(())
            },
        );
    }
    Ok(())
}
pub(crate) fn javascript(rt: &mut Rt) -> Result<()> {
    if rt.host().scripts.js.is_some() {
        return Ok(());
    }
    let scripts = rt
        .global_member("Scripts")
        .object_handle()
        .ok_or_else(|| err("Scripts missing"))?;
    let mut cx = Context::default();
    cx.runtime_limits_mut().set_loop_iteration_limit(1_000_000);
    cx.runtime_limits_mut().set_recursion_limit(128);
    cx.runtime_limits_mut().set_stack_size_limit(8192);
    rt.host_mut().scripts.builtins = cx
        .global_object()
        .own_property_keys(&mut cx)
        .map_err(err)?
        .into_iter()
        .map(|k| k.to_string())
        .collect();
    rt.host_mut().scripts.js = Some(cx);
    let global = rt.alloc_ordinary_object();
    rt.set_global_member("jsglobal", V::Object(global));
    for name in ["execJS", "execStorageJS"] {
        rt.register_object_native(scripts, name, move |rt: &mut Rt, _, a: Vec<V>| {
            let text = input(rt, &a, name == "execStorageJS")?;
            if text.len() > 1 << 20 {
                return Err(err("JavaScript source limit"));
            }
            let v = context(rt).eval(Source::from_bytes(&text)).map_err(err)?;
            expose_globals(rt)?;
            js_value(rt, v, 0, &mut 0)
        });
    }
    Ok(())
}
