//! Blocking adapters preserve lazy enumeration and await each MoveNext/Dispose
//! once. A private completion signal waits without consuming an IValueTaskSource
//! result on its producer thread or changing the source callback flags.
use super::*;
const ENUMERABLE: &str = "UnityClr.BlockingAsyncEnumerable`1";
const ENUMERATOR: &str = "UnityClr.BlockingAsyncEnumerator`1";
const ITERATOR: u32 = 0xfe07_0001;
const CURRENT: u32 = 0xfe07_0002;
const PHASE: u32 = 0xfe07_0003;

impl Runtime {
    fn blocking_wait_task(&mut self, task: ObjectRef) -> VmResult<()> {
        let _task = self.heap.root(task)?;
        while self.async_status(task)? < SUCCEEDED {
            if self.async_poll_inner(1)? != 0 {
                continue;
            }
            let until = self
                .task_scheduler
                .timers
                .iter()
                .map(|(deadline, _)| *deadline)
                .min()
                .map(crate::platform::remaining)
                .transpose()?;
            self.thread_wait_park(until)?;
        }
        Ok(())
    }
    fn blocking_value_task_result(
        &mut self,
        value: &Value,
        ty: &TypeHandle,
    ) -> VmResult<Option<Value>> {
        let mark = self.transient_roots.len();
        self.transient_roots.push(value.clone());
        let outcome = (|| {
            if !matches!(self.async_get(value, SOURCE)?, Value::Null) {
                if self.value_source_status(value, ty)? == 0 {
                    let signal = self.async_new_task(None)?;
                    let _signal = self.heap.root(signal)?;
                    let work = self.async_work(
                        BLOCKING_SIGNAL,
                        Value::Null,
                        Value::Null,
                        Value::Object(signal),
                    )?;
                    let continuation = self.async_work_delegate(work, false)?;
                    let _continuation = self.heap.root(continuation.as_object()?)?;
                    let configured = self.async_struct(
                        ty.clone(),
                        &[
                            (SOURCE, self.async_get(value, SOURCE)?),
                            (
                                VALUE_TASK_TOKEN,
                                Value::I32(self.async_i32(value, VALUE_TASK_TOKEN, 0)?),
                            ),
                            (CONTINUE_ON_CONTEXT, Value::I32(0)),
                        ],
                    );
                    self.value_source_awaiter_register(&configured, ty, continuation, false)?;
                    self.blocking_wait_task(signal)?;
                }
                return self.value_source_result(value, ty);
            }
            if let Value::Object(task) = self.async_get(value, TASK)? {
                self.blocking_wait_task(task)?;
                return self.async_result(task, false);
            }
            self.async_value_task_result(value, ty)
        })();
        self.transient_roots.truncate(mark);
        outcome
    }
    fn blocking_dispose(&mut self, iterator: &Value) -> VmResult<()> {
        let phase = self.async_i32(iterator, PHASE, 0)?;
        if phase <= 0 {
            return Ok(());
        }
        self.async_set(iterator, PHASE, Value::I32(-1))?;
        let child = self.async_get(iterator, ITERATOR)?;
        self.async_set(iterator, ITERATOR, Value::Null)?;
        if !matches!(child, Value::Null) {
            let child_root = self.heap.root(child.as_object()?)?;
            let owner = self.builtin_type("System.IAsyncDisposable");
            let value_task = self.builtin_type("System.Threading.Tasks.ValueTask");
            let value = self
                .async_interface_call(child, owner, "DisposeAsync", &[], value_task.clone(), &[])?
                .ok_or_else(|| invalid("DisposeAsync returned void"))?;
            self.blocking_value_task_result(&value, &value_task)?;
            drop(child_root);
        }
        Ok(())
    }
    fn blocking_move_next(&mut self, iterator: &Value, ty: &TypeHandle) -> VmResult<Option<Value>> {
        let phase = self.async_i32(iterator, PHASE, 0)?;
        if phase < 0 {
            return Ok(Some(Value::I32(0)));
        }
        let element = ty.generic_args[0].clone();
        let child_type = self.async_named_type(
            "System.Collections.Generic.IAsyncEnumerator`1",
            std::slice::from_ref(&element),
        );
        if phase == 0 {
            // GetAsyncEnumerator lies outside the generated iterator's finally.
            // If it fails there is no acquired enumerator to dispose.
            self.async_set(iterator, PHASE, Value::I32(-1))?;
            let source = self.async_get(iterator, SOURCE)?;
            let token = self.async_get(iterator, CANCELLATION_TOKEN)?;
            let source_type = self.async_named_type(
                "System.Collections.Generic.IAsyncEnumerable`1",
                std::slice::from_ref(&element),
            );
            let token_type = self.builtin_type("System.Threading.CancellationToken");
            let child = self
                .async_interface_call(
                    source,
                    source_type,
                    "GetAsyncEnumerator",
                    &[token_type],
                    child_type.clone(),
                    &[token],
                )?
                .ok_or_else(|| invalid("GetAsyncEnumerator returned void"))?;
            self.async_set(iterator, ITERATOR, child)?;
            self.async_set(iterator, PHASE, Value::I32(1))?;
        }
        let outcome = self.with_exception_boundary(|runtime| {
            let child = runtime.async_get(iterator, ITERATOR)?;
            let value_type = runtime.async_named_type(
                "System.Threading.Tasks.ValueTask`1",
                &[TypeHandle::builtin(2)],
            );
            let value = runtime
                .async_interface_call(
                    child.clone(),
                    child_type.clone(),
                    "MoveNextAsync",
                    &[],
                    value_type.clone(),
                    &[],
                )?
                .ok_or_else(|| invalid("MoveNextAsync returned void"))?;
            let moved = runtime
                .blocking_value_task_result(&value, &value_type)?
                .ok_or_else(|| invalid("MoveNextAsync result is void"))?
                .as_i32()?
                != 0;
            if moved {
                let current = runtime
                    .async_interface_call(child, child_type, "get_Current", &[], element, &[])?
                    .ok_or_else(|| invalid("async Current returned void"))?;
                runtime.async_set(iterator, CURRENT, current)?;
            }
            Ok(Some(Value::I32(i32::from(moved))))
        });
        if matches!(outcome, Ok(Some(Value::I32(1)))) {
            return outcome;
        }
        self.complete_with_cleanup(outcome, std::slice::from_ref(iterator), |runtime| {
            runtime.blocking_dispose(iterator)
        })
    }
    pub(crate) fn blocking_enumeration_call(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
    ) -> Option<VmResult<Option<Value>>> {
        if !e.owner.is_builtin() {
            return None;
        }
        let owner = self.base_type_name(&e.owner).ok()?;
        if owner == "System.Threading.Tasks.TaskAsyncEnumerableExtensions"
            && e.name == "ToBlockingEnumerable"
        {
            return Some((|| {
                if e.method_args.len() != 1 {
                    return Err(unsupported(e));
                }
                let element = e.method_args[0].clone();
                let source = self.async_named_type(
                    "System.Collections.Generic.IAsyncEnumerable`1",
                    std::slice::from_ref(&element),
                );
                let result = self.async_named_type(
                    "System.Collections.Generic.IEnumerable`1",
                    std::slice::from_ref(&element),
                );
                let token = self.builtin_type("System.Threading.CancellationToken");
                if !self.async_signature(e, args, false, 1, &[source, token], &result) {
                    return Err(unsupported(e));
                }
                let ty = self.async_named_type(ENUMERABLE, &[element]);
                let object = self.new_object(&ty)?;
                self.async_set(&Value::Object(object), SOURCE, args[0].clone())?;
                let token = self.async_token_value(&args[1])?;
                self.async_set(&Value::Object(object), CANCELLATION_TOKEN, token)?;
                Ok(Some(Value::Object(object)))
            })());
        }
        let direct = matches!(owner.as_str(), ENUMERABLE | ENUMERATOR);
        let interface = e.signature.has_this
            && matches!(
                owner.as_str(),
                "System.Collections.Generic.IEnumerable`1"
                    | "System.Collections.Generic.IEnumerator`1"
                    | "System.Collections.IEnumerable"
                    | "System.Collections.IEnumerator"
                    | "System.IDisposable"
            );
        if !direct && !interface {
            return None;
        }
        let actual = args.first().and_then(|v| self.value_type(v).ok())?;
        let name = self.base_type_name(&actual).ok()?;
        if !matches!(name.as_str(), ENUMERABLE | ENUMERATOR) || actual.generic_args.len() != 1 {
            return None;
        }
        Some((|| {
            let element = actual.generic_args[0].clone();
            let result = match (e.name.as_str(), name.as_str()) {
                ("GetEnumerator", ENUMERABLE) => {
                    if owner == "System.Collections.IEnumerable" {
                        self.builtin_type("System.Collections.IEnumerator")
                    } else {
                        self.async_named_type(
                            "System.Collections.Generic.IEnumerator`1",
                            std::slice::from_ref(&element),
                        )
                    }
                }
                ("MoveNext", ENUMERATOR) => TypeHandle::builtin(2),
                ("get_Current", ENUMERATOR) => {
                    if owner == "System.Collections.IEnumerator" {
                        TypeHandle::builtin(28)
                    } else {
                        element.clone()
                    }
                }
                ("Dispose" | "Reset", ENUMERATOR) => TypeHandle::builtin(1),
                _ => return Err(unsupported(e)),
            };
            if !e.signature.has_this || !self.completion_contract(e, args, &[], &result) {
                return Err(unsupported(e));
            }
            match e.name.as_str() {
                "GetEnumerator" => {
                    let ty = self.async_named_type(ENUMERATOR, std::slice::from_ref(&element));
                    let object = self.new_object(&ty)?;
                    let value = Value::Object(object);
                    self.async_set(&value, SOURCE, self.async_get(&args[0], SOURCE)?)?;
                    self.async_set(
                        &value,
                        CANCELLATION_TOKEN,
                        self.async_get(&args[0], CANCELLATION_TOKEN)?,
                    )?;
                    let current = self.default_value(&element)?;
                    self.async_set(&value, CURRENT, current)?;
                    Ok(Some(value))
                }
                "MoveNext" => self.blocking_move_next(&args[0], &actual),
                "get_Current" => {
                    let value = self.async_get(&args[0], CURRENT)?;
                    Ok(Some(if owner == "System.Collections.IEnumerator" {
                        self.box_for_type(value, &element)?
                    } else {
                        value
                    }))
                }
                "Dispose" => {
                    self.blocking_dispose(&args[0])?;
                    Ok(None)
                }
                "Reset" => {
                    Err(managed("System.NotSupportedException", "Reset is not supported").into())
                }
                _ => unreachable!(),
            }
        })())
    }
}
