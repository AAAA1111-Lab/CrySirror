// SPDX-License-Identifier: MPL-2.0
//! krkr2_extra_plugin a2b1f666, javascript and squirrel Main.cpp.
//! Contexts live on their TJS owner, never in global/static VM slots.
mod sq_data;
mod threads;
use crate::natives::Rt;
use boa_engine::{Context, JsString, JsValue, Source, object::JsObject};
use crysirror_squirrel::{Callable, Interpreter};
use crysirror_tjs2::{
    Result, TjsError,
    runtime::{ObjectHandle as H, Variant as V},
};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct State {
    js: Option<Context>,
    callbacks: BTreeMap<usize, (JsObject, Option<JsObject>)>,
    objects: BTreeMap<usize, JsObject>,
    sq: Option<Interpreter>,
    jobs: Vec<threads::Job>,
    next_thread: i64,
    driving: bool,
}
impl State {
    pub(crate) fn roots(&self, out: &mut Vec<H>) {
        out.extend(self.jobs.iter().map(|j| H(j.owner)));
    }
    pub(crate) fn invalidate(&mut self, id: usize) {
        self.callbacks.remove(&id);
        self.objects.remove(&id);
        if let Some(i) = self.jobs.iter().position(|job| job.owner == id) {
            let slot = self.finish_job(i);
            if let Some(vm) = self.sq.as_mut() {
                let _ = vm.cancel(slot);
            }
        }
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
    threads::install(rt, scripts)?;
    sq_data::install(rt, scripts);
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
// TJS missing-member dispatch supplies a value property as the out/in
// parameter. Keep Boa handles on the owner, never in Send native callbacks.
fn proxy(rt: &mut Rt, object: JsObject) -> Result<V> {
    if let Some((&id, _)) = rt
        .host()
        .scripts
        .objects
        .iter()
        .find(|(_, o)| JsObject::equals(o, &object))
    {
        return Ok(V::Object(H(id)));
    }
    if rt.host().scripts.objects.len() >= 4096 {
        return Err(err("live JavaScript object budget"));
    }
    let h = rt.alloc_ordinary_object();
    rt.host_mut().scripts.objects.insert(h.0, object);
    rt.register_object_native(h, "__js_missing", |rt: &mut Rt, t, a: Vec<V>| {
        let h = crate::natives::this_of(rt, t, "JavaScript object")?;
        let [write, key, slot] = a.as_slice() else {
            return Err(TjsError::bad_param_count());
        };
        let o = rt
            .host()
            .scripts
            .objects
            .get(&h.0)
            .cloned()
            .ok_or_else(|| err("expired JavaScript object"))?;
        let mut name = key.to_tjs_string()?;
        if o.is_array() && name == "count" {
            name = "length".into()
        }
        let key = JsString::from(name.as_str());
        let temp = rt.alloc_ordinary_object();
        rt.set_object_member(temp, "result", slot.clone());
        if write.is_truthy() {
            let value = rt.resolve_object_member(temp, "result")?;
            let value = js_arg(rt, &value)?;
            o.set(key, value, true, context(rt)).map_err(err)?;
        } else {
            let value = o.get(key, context(rt)).map_err(err)?;
            let value = js_value(rt, value, Some(o))?;
            rt.put_object_member(temp, "result", value)?;
        }
        Ok(V::Integer(1))
    });
    rt.set_object_call_missing(h, "__js_missing");
    Ok(V::Object(h))
}
fn js_arg(rt: &mut Rt, v: &V) -> Result<JsValue> {
    if matches!(v, V::Void) {
        return Ok(JsValue::undefined());
    }
    if let Some(h) = v.object_handle() {
        let state = &rt.host().scripts;
        if let Some(obj) = state.objects.get(&h.0) {
            return Ok(obj.clone().into());
        }
        if let Some((f, _)) = state.callbacks.get(&h.0) {
            return Ok(f.clone().into());
        }
    }
    let value = args(rt, std::slice::from_ref(v))?;
    JsValue::from_json(&value[0], context(rt)).map_err(err)
}
fn js_value(rt: &mut Rt, v: JsValue, receiver: Option<JsObject>) -> Result<V> {
    if let Some(f) = v.as_callable() {
        let state = &rt.host().scripts;
        if let Some((&id, _)) = state.callbacks.iter().find(|(_, (fun, owner))| {
            JsObject::equals(fun, &f)
                && match (owner.as_ref(), receiver.as_ref()) {
                    (Some(a), Some(b)) => JsObject::equals(a, b),
                    (None, None) => true,
                    _ => false,
                }
        }) {
            return Ok(V::Object(H(id)));
        }
        if state.callbacks.len() >= 4096 {
            return Err(err("JavaScript callback budget"));
        }
        let id = std::sync::Arc::new(std::sync::OnceLock::new());
        let key = id.clone();
        let h = rt.alloc_native_function(move |rt: &mut Rt, _, a: Vec<V>| {
            if a.len() > 64 {
                return Err(err("script argument limit"));
            }
            let (f, receiver) = rt
                .host()
                .scripts
                .callbacks
                .get(key.get().unwrap())
                .cloned()
                .ok_or_else(|| err("expired JS callback"))?;
            let this = receiver
                .map(JsValue::from)
                .unwrap_or_else(JsValue::undefined);
            let args = a
                .iter()
                .map(|v| js_arg(rt, v))
                .collect::<Result<Vec<_>>>()?;
            let v = f.call(&this, &args, context(rt)).map_err(err)?;
            js_value(rt, v, None)
        });
        id.set(h.0).unwrap();
        rt.host_mut().scripts.callbacks.insert(h.0, (f, receiver));
        return Ok(V::Object(h));
    }
    if let Some(o) = v.as_object() {
        return proxy(rt, o);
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
    let obj = cx.global_object();
    rt.host_mut().scripts.js = Some(cx);
    let global = proxy(rt, obj)?;
    rt.set_global_member("jsglobal", global);
    for name in ["execJS", "execStorageJS"] {
        rt.register_object_native(scripts, name, move |rt: &mut Rt, _, a: Vec<V>| {
            let text = input(rt, &a, name == "execStorageJS")?;
            if text.len() > 1 << 20 {
                return Err(err("JavaScript source limit"));
            }
            let v = context(rt).eval(Source::from_bytes(&text)).map_err(err)?;
            js_value(rt, v, None)
        });
    }
    Ok(())
}
