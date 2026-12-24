// SPDX-License-Identifier: MPL-2.0
//! krkr2_extra_plugin a2b1f666 squirrel/Main.cpp and sqobject/sqthread.cpp.
//! The owner drives one bounded VM slice per ready child in creation order.
use super::*;
use crate::natives::this_of;
#[derive(Default)]
pub(super) struct Job {
    pub owner: usize,
    id: u32,
    ticket: i64,
    dependencies: Vec<i64>,
    targets: Vec<i64>,
    tick: i64,
    stopped: bool,
    timeout: Option<(i64, Value)>,
    triggers: Vec<String>,
    wake: Value,
}
impl Job {
    fn waiting(&self) -> bool {
        self.timeout.is_some() || !self.triggers.is_empty() || !self.targets.is_empty()
    }
    fn release(&mut self, v: Value) {
        self.timeout = None;
        self.triggers.clear();
        self.targets.clear();
        self.wake = v;
    }
    fn wait(&mut self, args: &[Value], live: &[i64]) -> Result<()> {
        if args.len() > 64 {
            return Err(err("wait operand limit"));
        }
        self.release(Value::Null);
        for v in args {
            if let Some(n) = v.as_f64() {
                let ms = n as i64;
                if ms >= 0 && self.timeout.as_ref().is_none_or(|x| ms < x.0) {
                    self.timeout = Some((ms, v.clone()))
                }
            } else if let Some(trigger) = v.as_str() {
                self.triggers.push(trigger.into())
            } else if let Some(ticket) = v.get("__krkr_thread").and_then(Value::as_i64) {
                if !self.dependencies.contains(&ticket) {
                    return Err(err("unknown thread wait target"));
                }
                if !live.contains(&ticket) {
                    self.release(v.clone());
                    break;
                }
                self.targets.push(ticket);
            }
        }
        Ok(())
    }
    fn advance(&mut self, dt: i64) -> bool {
        self.tick = self.tick.saturating_add(dt);
        if let Some((left, value)) = &mut self.timeout {
            *left = left.saturating_sub(dt);
            if *left < 0 {
                let v = value.take();
                self.release(v)
            }
        }
        !self.stopped && !self.waiting()
    }
}
impl State {
    // VM slots and TJS object handles may be reused. Only logical, session-local
    // tickets cross the data bridge. Waiting does not retain the target VM.
    pub(super) fn finish_job(&mut self, index: usize) -> u32 {
        let job = self.jobs.remove(index);
        for other in &mut self.jobs {
            if other.targets.contains(&job.ticket) {
                other.release(serde_json::json!({"__krkr_thread":job.ticket}));
            }
        }
        job.id
    }
}
fn wait_args(rt: &Rt, a: &[V]) -> Result<(Vec<Value>, Vec<i64>)> {
    if a.len() > 64 {
        return Err(err("thread argument limit"));
    }
    let mut deps = vec![];
    let mut values = a.to_vec();
    let mut replace = vec![];
    for (index, v) in values.iter_mut().enumerate() {
        if let Some(h) = v.object_handle()
            && let Some(job) = rt.host().scripts.jobs.iter().find(|j| j.owner == h.0)
        {
            deps.push(job.ticket);
            replace.push((index, job.ticket));
            *v = V::Null;
        }
    }
    let mut args = args(rt, &values)?;
    for (index, ticket) in replace {
        args[index] = serde_json::json!({"__krkr_thread":ticket});
    }
    Ok((args, deps))
}
fn fork(rt: &mut Rt, source: &str, a: &[V]) -> Result<V> {
    let (values, dependencies) = wait_args(rt, a)?;
    let state = &mut rt.host_mut().scripts;
    let ticket = state
        .next_thread
        .checked_add(1)
        .ok_or_else(|| err("thread serial exhausted"))?;
    state.next_thread = ticket;
    let id = state
        .sq
        .as_mut()
        .unwrap()
        .fork(source, &values)
        .map_err(err)?;
    let h = rt.alloc_ordinary_object();
    rt.add_object_class_info(h, "Thread");
    rt.host_mut().scripts.jobs.push(Job {
        owner: h.0,
        ticket,
        dependencies,
        id,
        ..Default::default()
    });
    rt.set_object_member(h, "__sq_status", V::Integer(2));
    rt.set_object_member(h, "__sq_tick", V::Integer(0));
    rt.set_object_member(h, "__sq_result", V::Null);
    for name in [
        "getCurrentTick",
        "getStatus",
        "getExitCode",
        "stop",
        "run",
        "exit",
        "cancelWait",
        "wait",
    ] {
        rt.register_object_native(h, name, move |rt: &mut Rt, t, a: Vec<V>| {
            let h = this_of(rt, t, name)?;
            match name {
                "getCurrentTick" => return Ok(rt.object_member(h, "__sq_tick")),
                "getStatus" => {
                    if let Some(job) = rt.host().scripts.jobs.iter().find(|j| j.owner == h.0) {
                        if job.waiting() {
                            return Ok(V::Integer(5));
                        }
                        if job.stopped {
                            return Ok(V::Integer(3));
                        }
                        if matches!(rt.object_member(h, "__sq_status"), V::Integer(5)) {
                            return Ok(V::Integer(4));
                        }
                    }
                    return Ok(rt.object_member(h, "__sq_status"));
                }
                "getExitCode" => return Ok(rt.object_member(h, "__sq_result")),
                _ => (),
            }
            let (wait, deps) = if name == "wait" {
                wait_args(rt, &a)?
            } else {
                Default::default()
            };
            let state = &mut rt.host_mut().scripts;
            let Some(i) = state.jobs.iter().position(|j| j.owner == h.0) else {
                return Ok(V::Void);
            };
            if name == "exit" {
                let id = state.finish_job(i);
                state.sq.as_mut().unwrap().cancel(id).map_err(err)?;
                rt.set_object_member(h, "__sq_result", a.first().cloned().unwrap_or(V::Null));
                rt.set_object_member(h, "__sq_status", V::Integer(0));
                return Ok(V::Void);
            }
            let live: Vec<_> = state.jobs.iter().map(|j| j.ticket).collect();
            let job = &mut state.jobs[i];
            match name {
                "stop" => job.stopped = true,
                "run" => job.stopped = false,
                "cancelWait" => job.release(Value::Null),
                "wait" => {
                    let previous = job.dependencies.len();
                    job.dependencies.extend(deps);
                    let result = job.wait(&wait, &live);
                    job.dependencies.truncate(previous);
                    result?;
                }
                _ => unreachable!(),
            }
            let status = if job.waiting() {
                5
            } else if job.stopped {
                3
            } else {
                4
            };
            rt.set_object_member(h, "__sq_status", V::Integer(status));
            Ok(V::Void)
        });
    }
    Ok(V::Object(h))
}
fn drive(rt: &mut Rt, dt: i64, callback: Option<V>) -> Result<V> {
    let order: Vec<_> = rt.host().scripts.jobs.iter().map(|j| j.owner).collect();
    for key in order {
        let h = H(key);
        let state = &mut rt.host_mut().scripts;
        let Some(i) = state.jobs.iter().position(|j| j.owner == key) else {
            continue;
        };
        let live: Vec<_> = state.jobs.iter().map(|j| j.ticket).collect();
        let job = &mut state.jobs[i];
        let ready = job.advance(dt);
        let tick = job.tick;
        if !ready {
            rt.set_object_member(h, "__sq_tick", V::Integer(tick));
            continue;
        }
        let id = job.id;
        let wake = job.wake.take();
        let outcome = state.sq.as_mut().unwrap().step(id, &wake, 100_000);
        let (suspended, result) = match outcome {
            Ok(v) => v,
            Err(e) => {
                state.finish_job(i);
                rt.set_object_member(h, "__sq_status", V::Integer(0));
                return Err(err(e));
            }
        };
        let mut status = 4;
        let mut exit = result;
        if !suspended {
            status = 0;
            state.finish_job(i);
        } else if let Some(items) = exit.get("__krkr_wait").and_then(Value::as_array) {
            if let Err(e) = job.wait(items, &live) {
                state.finish_job(i);
                state.sq.as_mut().unwrap().cancel(id).map_err(err)?;
                rt.set_object_member(h, "__sq_status", V::Integer(0));
                return Err(e);
            }
            if job.waiting() {
                status = 5
            }
            exit = Value::Null;
        }
        rt.set_object_member(h, "__sq_tick", V::Integer(tick));
        rt.set_object_member(h, "__sq_status", V::Integer(status));
        let value = sq_value(rt, exit)?;
        rt.set_object_member(h, "__sq_result", value);
        if !suspended && let Some(cb) = &callback {
            rt.call_function(cb.clone(), vec![V::Object(h)])?;
        }
    }
    Ok(V::Integer(rt.host().scripts.jobs.len() as i64))
}
pub(super) fn install(rt: &mut Rt, scripts: H) -> Result<()> {
    rt.host_mut()
        .scripts
        .sq
        .as_mut()
        .unwrap()
        .eval(
            r#"function wait(...) {
                local wake = suspend({__krkr_wait=vargv});
                if (typeof wake=="table" && "__krkr_thread" in wake) {
                    foreach (v in vargv) {
                        if (typeof v=="table" && "__krkr_thread" in v && v.__krkr_thread==wake.__krkr_thread)
                            return v;
                    }
                }
                return wake;
            }"#,
            10000,
        )
        .map_err(err)?;
    for name in ["forkSQ", "forkStorageSQ"] {
        rt.register_object_native(scripts, name, move |rt: &mut Rt, _, a: Vec<V>| {
            let src = input(rt, &a, name == "forkStorageSQ")?;
            fork(rt, &src, &a[1..])
        });
    }
    rt.register_object_native(scripts, "getThreadCountSQ", |rt: &mut Rt, _, _| {
        Ok(V::Integer(rt.host().scripts.jobs.len() as i64))
    });
    rt.register_object_native_property(
        scripts,
        "threadCountSQ",
        |rt, _| Ok(V::Integer(rt.host().scripts.jobs.len() as i64)),
        crate::natives::read_only,
    );
    rt.register_object_native(scripts, "driveSQ", |rt: &mut Rt, _, a: Vec<V>| {
        let dt = a
            .first()
            .ok_or_else(TjsError::bad_param_count)?
            .to_integer()?
            .max(0);
        if rt.host().scripts.driving {
            return Err(err("recursive driveSQ"));
        }
        let cb = a
            .get(1)
            .filter(|v| !matches!(v, V::Void | V::Null))
            .cloned();
        rt.host_mut().scripts.driving = true;
        let result = drive(rt, dt, cb);
        rt.host_mut().scripts.driving = false;
        result
    });
    rt.register_object_native(scripts, "triggerSQ", |rt: &mut Rt, _, a: Vec<V>| {
        let trigger = input(rt, &a, false)?;
        let mut states = vec![];
        for job in &mut rt.host_mut().scripts.jobs {
            if job.triggers.contains(&trigger) {
                job.release(Value::String(trigger.clone()));
                states.push((H(job.owner), if job.stopped { 3 } else { 4 }));
            }
        }
        for (h, status) in states {
            rt.set_object_member(h, "__sq_status", V::Integer(status));
        }
        Ok(V::Void)
    });
    Ok(())
}
