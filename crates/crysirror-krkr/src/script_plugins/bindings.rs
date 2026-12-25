// SPDX-License-Identifier: MPL-2.0
//! krkr2_extra_plugin a2b1f666 squirrel/Main.cpp. Only the executing
//! interpreter may borrow this TJS owner, and only for synchronous calls.
use super::*;
use crysirror_squirrel::Argument;
use scoped_tls_hkt::scoped_thread_local;

scoped_thread_local!(static mut OWNER: Rt);

pub(super) fn dispatch(ticket: u32, args_in: Vec<Value>) -> anyhow::Result<Value> {
    anyhow::ensure!(OWNER.is_set(), "Squirrel callback outside a TJS call");
    OWNER.with(|rt| {
        let old = std::mem::replace(&mut rt.host_mut().can_suspend, false);
        let result = (|| -> Result<Value> {
            let f = rt
                .host()
                .scripts
                .sq_exports
                .get(&ticket)
                .cloned()
                .ok_or_else(|| err("expired TJS callback"))?;
            let params = args_in
                .into_iter()
                .map(|x| sq_value(rt, x))
                .collect::<Result<Vec<_>>>()?;
            let v = rt.call_function(f, params)?;
            Ok(args(rt, &[v])?.remove(0))
        })();
        rt.host_mut().can_suspend = old;
        result.map_err(|e| anyhow::anyhow!("{e}"))
    })
}

pub(super) fn enter<T>(
    rt: &mut Rt,
    f: impl FnOnce(&mut Interpreter) -> anyhow::Result<T>,
) -> anyhow::Result<T> {
    let state = &mut rt.host_mut().scripts;
    let mut vm = state
        .sq
        .take()
        .ok_or_else(|| anyhow::anyhow!("recursive Squirrel call"))?;
    state.sq_busy = true;
    let result = OWNER.set(rt, || f(&mut vm));
    let state = &mut rt.host_mut().scripts;
    state.sq_busy = false;
    for id in state.retired.drain(..) {
        let _ = vm.cancel(id);
    }
    state.sq = Some(vm);
    result
}

pub(super) enum Slot {
    Guest(u32),
    Host(u32),
}
pub(super) fn split(rt: &mut Rt, a: &[V]) -> Result<(Vec<V>, BTreeMap<usize, Slot>)> {
    if rt.host().scripts.sq_busy {
        return Err(err("recursive Squirrel call"));
    }
    if a.len() > 64 {
        return Err(err("Squirrel argument limit"));
    }
    let mut data = a.to_vec();
    let mut slots = BTreeMap::new();
    for (i, v) in data.iter_mut().enumerate() {
        let Some(h) = v.object_handle().filter(|h| rt.object_is_callable(*h)) else {
            continue;
        };
        let state = &mut rt.host_mut().scripts;
        let slot = if let Some(id) = state.sq_functions.get(&h.0) {
            Slot::Guest(*id)
        } else if let Some((&id, _)) = state.sq_exports.iter().find(|(_, f)| f.discern_eq(v)) {
            Slot::Host(id)
        } else {
            if state.sq_exports.len() >= 4096 {
                return Err(err("Squirrel host callback limit"));
            }
            state.next_export = state
                .next_export
                .checked_add(1)
                .filter(|n| *n <= i32::MAX as u32)
                .ok_or_else(|| err("Squirrel callback serial exhausted"))?;
            state.sq_exports.insert(state.next_export, v.clone());
            Slot::Host(state.next_export)
        };
        slots.insert(i, slot);
        *v = V::Null;
    }
    Ok((data, slots))
}

pub(super) fn arguments<'a>(data: &'a [Value], slots: &BTreeMap<usize, Slot>) -> Vec<Argument<'a>> {
    data.iter()
        .enumerate()
        .map(|(i, v)| match slots.get(&i) {
            Some(Slot::Guest(id)) => Argument::Closure(*id),
            Some(Slot::Host(id)) => Argument::Host(*id),
            None => Argument::Data(v),
        })
        .collect()
}

pub(super) fn install(rt: &mut Rt, scripts: H) {
    for name in ["compileSQ", "compileStorageSQ"] {
        rt.register_object_native(scripts, name, move |rt: &mut Rt, _, a: Vec<V>| {
            let src = input(rt, &a, name == "compileStorageSQ")?;
            let dest = a
                .get(1)
                .ok_or_else(TjsError::bad_param_count)?
                .to_tjs_string()?;
            let endian = a.get(2).map(V::to_integer).transpose()?.unwrap_or_default();
            let big_endian = match endian {
                0 => cfg!(target_endian = "big"),
                1 => false,
                2 => true,
                _ => return Err(err("invalid Squirrel byte order")),
            };
            let bytes = rt
                .host_mut()
                .scripts
                .sq
                .as_mut()
                .ok_or_else(|| err("recursive compileSQ"))?
                .bytecode(&src, big_endian)
                .map_err(err)?;
            let cache = &rt.host().scripts.compiled;
            let used: usize = cache
                .iter()
                .filter(|(key, _)| **key != dest)
                .map(|(key, (code, source))| key.len() + code.len() + source.len())
                .sum();
            if (!cache.contains_key(&dest) && cache.len() >= 1024)
                || used + dest.len() + src.len() + bytes.len() > 16 * 1024 * 1024
            {
                return Err(err("Squirrel compiled storage budget"));
            }
            crate::binary_stream::commit(rt, &dest, &bytes)?;
            rt.host_mut().scripts.compiled.insert(dest, (bytes, src));
            Ok(V::Void)
        });
    }
    for class_name in ["SQFunction", "SQContinuous"] {
        let class = rt.alloc_native_constructor(move |rt: &mut Rt, _, a: Vec<V>| {
            let name = input(rt, &a, false)?;
            let id = rt
                .host_mut()
                .scripts
                .sq
                .as_mut()
                .ok_or_else(|| err("recursive Squirrel constructor"))?
                .resolve(&name)
                .map_err(err)?;
            let h = rt.alloc_ordinary_object();
            rt.add_object_class_info(h, class_name);
            if class_name == "SQFunction" {
                rt.register_object_native(h, "call", move |rt: &mut Rt, _, a: Vec<V>| {
                    sq_invoke(rt, Callable::Closure(id), &a)
                });
            } else {
                for op in ["start", "stop"] {
                    rt.register_object_native(h, op, move |rt: &mut Rt, _, _| {
                        let state = &mut rt.host_mut().scripts;
                        state.continuous.retain(|(owner, _, _)| *owner != h);
                        if op == "start" {
                            state.next_hook = state
                                .next_hook
                                .checked_add(1)
                                .ok_or_else(|| err("SQContinuous serial exhausted"))?;
                            state.continuous.push((h, id, state.next_hook));
                        }
                        Ok(V::Void)
                    });
                }
            }
            Ok(V::Object(h))
        });
        rt.add_object_class_info(class, class_name);
        rt.set_global_member(class_name, V::Object(class));
    }
}

pub(crate) fn tick(rt: &mut Rt, now: i64) -> Result<()> {
    let hooks = rt.host().scripts.continuous.clone();
    for hook @ (_, id, _) in hooks {
        if !rt.host().scripts.continuous.contains(&hook) {
            continue;
        }
        if let Err(e) = sq_invoke(rt, Callable::Closure(id), &[V::Integer(now)]) {
            rt.host_mut().scripts.continuous.retain(|h| h != &hook);
            return Err(e);
        }
    }
    Ok(())
}
