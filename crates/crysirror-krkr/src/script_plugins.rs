// SPDX-License-Identifier: MPL-2.0
//! krkr2_extra_plugin a2b1f666, javascript and squirrel Main.cpp.
//! Contexts live on their TJS owner, never in global/static VM slots.
mod bindings;
pub(crate) use bindings::tick;
mod exports;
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
    exports: exports::Exports,
    callbacks: BTreeMap<usize, (JsObject, Option<JsObject>)>,
    objects: BTreeMap<usize, JsObject>,
    instances: BTreeMap<usize, JsObject>,
    sq: Option<Interpreter>,
    sq_busy: bool,
    // Only locally compiled, byte-for-byte identical exports can be reloaded.
    // The C++ bytecode loader assumes trusted object layouts and instructions.
    compiled: BTreeMap<String, (Vec<u8>, String)>,
    sq_exports: BTreeMap<u32, V>,
    sq_functions: BTreeMap<usize, u32>,
    next_export: u32,
    next_hook: u64,
    continuous: Vec<(H, u32, u64)>,
    retired: Vec<u32>,
    jobs: Vec<threads::Job>,
    next_thread: i64,
    next_wait: u64,
    notifications: Option<u32>,
    driving: bool,
}
impl State {
    pub(crate) fn roots(&self, out: &mut Vec<H>) {
        self.exports.roots(out);
        for v in self.sq_exports.values() {
            out.extend(v.object_handle());
            if let V::Closure(c) = v {
                out.extend(c.this_obj);
            }
        }
        out.extend(self.jobs.iter().map(|j| H(j.owner)));
    }
    pub(crate) fn invalidate(&mut self, id: usize) {
        self.exports.invalidate(id);
        self.sq_functions.remove(&id);
        self.continuous.retain(|(owner, _, _)| owner.0 != id);
        self.sq_exports.retain(|_, v| {
            v.object_handle() != Some(H(id))
                && !matches!(v,V::Closure(c) if c.this_obj==Some(H(id)))
        });
        self.callbacks.remove(&id);
        self.objects.remove(&id);
        self.instances.remove(&id);
        if let Some(i) = self.jobs.iter().position(|job| job.owner == id) {
            let slot = self.finish_job(i);
            if let Some(vm) = self.sq.as_mut() {
                let _ = vm.cancel(slot);
            } else if self.sq_busy {
                self.retired.push(slot);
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
    let (params, _) = bindings::arguments(rt, a, false)?;
    let value = bindings::enter(rt, |vm| vm.invoke_bound(target, &params, 1_000_000));
    rt.host_mut().scripts.drain_notifications(None)?;
    sq_value(rt, value.map_err(err)?)
}
fn sq_function(rt: &mut Rt, id: u32) -> V {
    let h = rt.alloc_native_function(move |rt: &mut Rt, _, a: Vec<V>| {
        sq_invoke(rt, Callable::Closure(id), &a)
    });
    rt.host_mut().scripts.sq_functions.insert(h.0, id);
    V::Object(h)
}
fn input(rt: &mut Rt, a: &[V], storage: bool) -> Result<String> {
    let text = a
        .first()
        .ok_or_else(TjsError::bad_param_count)?
        .to_tjs_string()?;
    if storage {
        if rt.host().scripts.compiled.contains_key(&text) {
            let bytes = rt.read_storage_binary(&text, "b")?;
            if let Some((owned, src)) = rt.host().scripts.compiled.get(&text)
                && *owned == bytes
            {
                return Ok(src.clone());
            }
            if bytes.starts_with(&[0xfa, 0xfa]) {
                return Err(err(
                    "Squirrel bytecode does not match this session's export",
                ));
            }
            rt.host_mut().scripts.compiled.remove(&text);
        }
        rt.read_storage_text(&text, "")
    } else {
        Ok(text)
    }
}
pub(crate) fn squirrel(rt: &mut Rt) -> Result<()> {
    if rt.host().scripts.sq.is_some() || rt.host().scripts.sq_busy {
        return Ok(());
    }
    let scripts = rt
        .global_member("Scripts")
        .object_handle()
        .ok_or_else(|| err("Scripts missing"))?;
    rt.host_mut().scripts.sq = Some(Interpreter::with_bindings(bindings::dispatch).map_err(err)?);
    if let Err(error) = threads::install(rt, scripts) {
        rt.host_mut().scripts.sq = None;
        return Err(error);
    }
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
                    .ok_or_else(|| err("recursive loadSQ"))?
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
    bindings::install(rt, scripts);
    Ok(())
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
    install_missing(rt, h);
    Ok(V::Object(h))
}

fn install_missing(rt: &mut Rt, h: H) {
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
            .or_else(|| rt.host().scripts.instances.get(&h.0))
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
            exports::enter(rt, |cx| o.set(key, value, true, cx))?;
        } else {
            let value = exports::enter(rt, |cx| o.get(key, cx))?;
            let value = js_value(rt, value, Some(o))?;
            rt.put_object_member(temp, "result", value)?;
        }
        Ok(V::Integer(1))
    });
    rt.set_object_call_missing(h, "__js_missing");
}
fn js_arg(rt: &mut Rt, v: &V) -> Result<JsValue> {
    if matches!(v, V::Void) {
        return Ok(JsValue::undefined());
    }
    if let Some(h) = v.object_handle() {
        let state = &rt.host().scripts;
        if let Some(obj) = state
            .objects
            .get(&h.0)
            .or_else(|| state.instances.get(&h.0))
        {
            return Ok(obj.clone().into());
        }
        if let Some((f, _)) = state.callbacks.get(&h.0) {
            return Ok(f.clone().into());
        }
        return exports::export(rt, v);
    }
    let value = args(rt, std::slice::from_ref(v))?;
    exports::enter(rt, |cx| JsValue::from_json(&value[0], cx))
}
fn js_value(rt: &mut Rt, v: JsValue, receiver: Option<JsObject>) -> Result<V> {
    if let Some(o) = v.as_object()
        && let Some(value) = rt.host().scripts.exports.original(&o)
    {
        return Ok(value);
    }
    if let Some(o) = v.as_object()
        && let Some((&id, _)) = rt
            .host()
            .scripts
            .instances
            .iter()
            .find(|(_, obj)| JsObject::equals(obj, &o))
    {
        return Ok(V::Object(H(id)));
    }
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
            let v = exports::enter(rt, |cx| f.call(&this, &args, cx))?;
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
    if rt.host().scripts.exports.ready() {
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
    if let Err(e) = exports::install(rt) {
        rt.host_mut().scripts.exports = Default::default();
        rt.host_mut().scripts.js = None;
        return Err(e);
    }
    let global = proxy(rt, obj)?;
    rt.set_global_member("jsglobal", global);
    // krkr2_extra_plugin a2b1f666 javascript/Main.cpp:97-114,263-264.
    // Boa has no V8 agent. Never listen on the supplied port or block on wait.
    for name in ["enableDebugJS", "processDebugJS"] {
        rt.register_object_native(scripts, name, |_: &mut Rt, _, _| Ok(V::Void));
    }
    for name in ["execJS", "execStorageJS"] {
        rt.register_object_native(scripts, name, move |rt: &mut Rt, _, a: Vec<V>| {
            let text = input(rt, &a, name == "execStorageJS")?;
            if text.len() > 1 << 20 {
                return Err(err("JavaScript source limit"));
            }
            let v = exports::enter(rt, |cx| cx.eval(Source::from_bytes(&text)))?;
            js_value(rt, v, None)
        });
    }
    Ok(())
}

pub(crate) fn delete_js(rt: &mut Rt, h: H, key: &str) -> Result<Option<bool>> {
    let state = &rt.host().scripts;
    let Some(o) = state.objects.get(&h.0).cloned() else {
        return Ok(None);
    };
    let remove = state
        .exports
        .remove
        .clone()
        .ok_or_else(|| err("JS delete unavailable"))?;
    let key = JsString::from(key);
    let deleted = exports::enter(rt, |cx| {
        remove.call(&JsValue::undefined(), &[o.into(), key.into()], cx)
    })?;
    Ok(deleted.as_boolean())
}

pub(crate) fn js_entries(rt: &mut Rt, h: H) -> Result<Option<Vec<(String, V)>>> {
    use boa_engine::object::builtins::JsArray;
    let state = &rt.host().scripts;
    let Some(o) = state.objects.get(&h.0).cloned() else {
        return Ok(None);
    };
    let keys = state
        .exports
        .keys
        .clone()
        .ok_or_else(|| err("JS enumeration unavailable"))?;
    let list = exports::enter(rt, |cx| {
        keys.call(&JsValue::undefined(), &[o.clone().into()], cx)
    })?
    .as_object()
    .ok_or_else(|| err("JS key list"))?;
    let list = JsArray::from_object(list).map_err(err)?;
    let n = exports::enter(rt, |cx| list.length(cx))?;
    if n > 16384 {
        return Err(err("JS enumeration size"));
    }
    let mut entries = Vec::with_capacity(n as usize);
    for i in 0..n {
        let key = exports::enter(rt, |cx| list.get(i as u32, cx))?
            .as_string()
            .ok_or_else(|| err("JS property key"))?;
        let value = exports::enter(rt, |cx| o.get(key.clone(), cx))?;
        entries.push((
            key.to_std_string_escaped(),
            js_value(rt, value, Some(o.clone()))?,
        ));
    }
    Ok(Some(entries))
}
