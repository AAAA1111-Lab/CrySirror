//! Traced resumable loops shared by adapters and base PipeReader/PipeWriter methods.
//! Awaited work is never synchronously waited by the loop driver.
use super::*;

pub(super) const WORK_KIND: i32 = 44;
pub(super) const OP: u32 = 0xfe13_0101;
pub(super) const STAGE: u32 = 0xfe13_0102;
pub(super) const RECEIVER: u32 = 0xfe13_0103;
pub(super) const OTHER_VALUE: u32 = 0xfe13_0104;
pub(super) const TOKEN: u32 = 0xfe13_0105;
pub(super) const INPUT: u32 = 0xfe13_0106;
pub(super) const BUFFER: u32 = 0xfe13_0107;
pub(super) const POSITION: u32 = 0xfe13_0108;
pub(super) const CONSUMED: u32 = 0xfe13_0109;
pub(super) const VALUE: u32 = 0xfe13_010a;
pub(super) const MINIMUM: u32 = 0xfe13_010b;
pub(super) const ACTIVE: u32 = 0xfe13_010c;
const AWAIT: u32 = 0xfe13_010d;
const AWAIT_TASK: u32 = 0xfe13_010e;
const WORK: u32 = 0xfe13_010f;
const KEEPALIVE: u32 = 0xfe13_0110;
const DONE: u32 = 0xfe13_0111;
pub(super) const FLAGS: u32 = 0xfe13_0112;
pub(super) const READ_AT_LEAST: i32 = 0;
pub(super) const COPY_READER: i32 = 1;
pub(super) const COPY_STREAM: i32 = 2;

pub(super) enum Step {
    Continue,
    Await(Value, i32),
    Return(Value),
}
pub(super) fn tick(vm: &mut Runtime) -> Result<()> {
    vm.steps = vm
        .steps
        .checked_add(1)
        .ok_or_else(|| Error::ResourceLimit("pipe loop execution budget overflow".into()))?;
    if vm.config.max_steps.is_some_and(|limit| vm.steps > limit) {
        return Err(Error::ResourceLimit(
            "pipe loop exhausted execution budget".into(),
        ));
    }
    Ok(())
}
pub(super) fn task_value(vm: &mut Runtime, task: ObjectRef, result: Option<TypeHandle>) -> Value {
    let args = result.into_iter().collect::<Vec<_>>();
    let ty = vm.async_named_type(
        if args.is_empty() {
            "System.Threading.Tasks.ValueTask"
        } else {
            "System.Threading.Tasks.ValueTask`1"
        },
        &args,
    );
    vm.async_struct(ty, &[(TASK, Value::Object(task))])
}
pub(super) fn start(
    vm: &mut Runtime,
    operation: i32,
    receiver: Value,
    other: Value,
    input: Value,
    token: Value,
    minimum: i32,
    flags: i32,
    result: Option<TypeHandle>,
) -> VmResult<ObjectRef> {
    let ty = vm.builtin_type("UnityClr.PipeAsyncLoop");
    let state = object(
        vm,
        ty,
        &[
            (OP, Value::I32(operation)),
            (STAGE, Value::I32(0)),
            (RECEIVER, receiver),
            (OTHER_VALUE, other),
            (INPUT, input),
            (TOKEN, token),
            (MINIMUM, Value::I32(minimum)),
            (FLAGS, Value::I32(flags)),
            (ACTIVE, Value::I32(0)),
            (DONE, Value::I32(0)),
            (BUFFER, Value::Null),
            (POSITION, Value::Null),
            (CONSUMED, Value::Null),
            (VALUE, Value::Null),
            (AWAIT, Value::Null),
            (AWAIT_TASK, Value::Null),
            (WORK, Value::Null),
            (TASK, Value::Null),
            (adapters::LOCAL_SOURCE, Value::Null),
            (adapters::LOCAL_TOKEN, Value::Null),
            (adapters::REGISTRATION, Value::Null),
            (adapters::SAVED_ERROR, Value::Null),
        ],
    )?;
    let _state = roots(vm, &state)?;
    let task = vm.async_new_task(result)?;
    let _task = vm.heap.root(task)?;
    let context = vm.capture_execution_context()?;
    let _context = roots(vm, &context)?;
    let work = vm.async_work(WORK_KIND, state.clone(), Value::Null, Value::Object(task))?;
    let _work = vm.heap.root(work)?;
    put(vm, &Value::Object(work), EXECUTION_CONTEXT, context)?;
    put(vm, &state, TASK, Value::Object(task))?;
    put(vm, &state, WORK, Value::Object(work))?;
    put(vm, &Value::Object(task), KEEPALIVE, state.clone())?;
    if let Err(error) = resume(vm, state.clone()) {
        if let Value::Object(awaited) = get(vm, &state, AWAIT_TASK)? {
            scheduler::remove_registered_work(vm, &Value::Object(awaited), WAITERS, work)?;
        }
        put(vm, &Value::Object(task), KEEPALIVE, Value::Null)?;
        put(vm, &Value::Object(work), PAYLOAD, Value::Null)?;
        return Err(error);
    }
    Ok(task)
}
fn awaited(vm: &mut Runtime, state: &Value, value: Value) -> VmResult<bool> {
    let _value = roots(vm, &value)?;
    put(vm, state, AWAIT, value.clone())?;
    let ty = vm.value_type(&value)?;
    let name = vm.base_type_name(&ty)?;
    let task = if name == "System.Threading.Tasks.ValueTask"
        || name == "System.Threading.Tasks.ValueTask`1"
    {
        if !matches!(get(vm, &value, SOURCE)?, Value::Null) {
            Some(vm.value_source_as_task(&value, &ty)?.as_object()?)
        } else if let Value::Object(task) = get(vm, &value, TASK)? {
            Some(task)
        } else {
            let result = get(vm, &value, RESULT)?;
            let result = if matches!(result, Value::Null) {
                ty.generic_args
                    .first()
                    .map(|ty| vm.default_value(ty))
                    .transpose()?
                    .unwrap_or(Value::Null)
            } else {
                result
            };
            put(vm, state, VALUE, result)?;
            None
        }
    } else {
        let task_type = vm.builtin_type("System.Threading.Tasks.Task");
        if !vm.type_assignable(&ty, &task_type)? {
            return Err(invalid("Pipe await requires a Task or ValueTask").into());
        }
        Some(value.as_object()?)
    };
    if let Some(task) = task {
        if vm.async_status(task)? < SUCCEEDED {
            put(vm, state, AWAIT_TASK, Value::Object(task))?;
            let work = get(vm, state, WORK)?.as_object()?;
            vm.async_add_waiter(task, work)?;
            return Ok(false);
        }
        let result = vm.async_result(task, false)?.unwrap_or(Value::Null);
        put(vm, state, VALUE, result)?;
    }
    put(vm, state, AWAIT, Value::Null)?;
    Ok(true)
}
fn finish(vm: &mut Runtime, state: &Value, result: Value, error: Value) -> VmResult<()> {
    let _result = roots(vm, &result)?;
    let _error = roots(vm, &error)?;
    let task = get(vm, state, TASK)?.as_object()?;
    let canceled = if matches!(error, Value::Object(_)) {
        let actual = vm.value_type(&error)?;
        let oce = vm.builtin_type("System.OperationCanceledException");
        vm.type_assignable(&actual, &oce)?
    } else {
        false
    };
    if canceled {
        let token = vm.async_exception_token(error.as_object()?)?;
        put(vm, &Value::Object(task), CANCELLATION_TOKEN, token)?;
    }
    let work = get(vm, state, WORK)?;
    put(vm, state, DONE, Value::I32(1))?;
    put(vm, &Value::Object(task), KEEPALIVE, Value::Null)?;
    for key in [
        RECEIVER,
        OTHER_VALUE,
        INPUT,
        TOKEN,
        BUFFER,
        POSITION,
        CONSUMED,
        VALUE,
        AWAIT,
        AWAIT_TASK,
        WORK,
        TASK,
        adapters::LOCAL_SOURCE,
        adapters::LOCAL_TOKEN,
        adapters::REGISTRATION,
        adapters::SAVED_ERROR,
    ] {
        put(vm, state, key, Value::Null)?;
    }
    put(vm, &work, PAYLOAD, Value::Null)?;
    vm.async_complete(
        task,
        if canceled {
            CANCELLED
        } else if matches!(error, Value::Null) {
            SUCCEEDED
        } else {
            FAULTED
        },
        result,
        error,
    )
    .map(|_| ())
}
fn run(vm: &mut Runtime, state: &Value) -> VmResult<Option<Value>> {
    if let Value::Object(task) = get(vm, state, AWAIT_TASK)? {
        if vm.async_status(task)? < SUCCEEDED {
            return Ok(None);
        }
        let _task = vm.heap.root(task)?;
        put(vm, state, AWAIT_TASK, Value::Null)?;
        let value = vm.async_result(task, false)?.unwrap_or(Value::Null);
        put(vm, state, VALUE, value)?;
        put(vm, state, AWAIT_TASK, Value::Null)?;
        put(vm, state, AWAIT, Value::Null)?;
    }
    loop {
        tick(vm)?;
        let step = match number(vm, state, OP)? {
            as_stream::READ_VIEW | as_stream::FLUSH_VIEW => as_stream::step(vm, state)?,
            adapters::READ_IO | adapters::FLUSH_IO | adapters::COMPLETE_IO | adapters::COPY_IO => {
                adapters::step(vm, state)?
            }
            stream_copy::STREAM_COPY => stream_copy::step(vm, state)?,
            stream_bridge::MEMORY_ARRAY_BRIDGE => stream_bridge::step(vm, state)?,
            crypto_stream::READ..=crypto_stream::COPY => crypto_stream::step(vm, state)?,
            _ => base::step(vm, state)?,
        };
        match step {
            Step::Continue => {}
            Step::Return(value) => return Ok(Some(value)),
            Step::Await(value, stage) => {
                put(vm, state, STAGE, Value::I32(stage))?;
                if !awaited(vm, state, value)? {
                    return Ok(None);
                }
            }
        }
    }
}
pub(super) fn resume(vm: &mut Runtime, state: Value) -> VmResult<()> {
    if matches!(state, Value::Null) || number(vm, &state, DONE)? != 0 {
        return Ok(());
    }
    let _state = roots(vm, &state)?;
    loop {
        let outcome = vm
            .with_exception_boundary(|vm| {
                let result = run(vm, &state)?;
                if result.is_some() {
                    cleanup(vm, &state)?;
                }
                Ok(result)
            })
            .map_err(|trap| vm.normalize_trap(trap));
        match outcome {
            Ok(None) => return Ok(()),
            Ok(Some(value)) => return finish(vm, &state, value, Value::Null),
            Err(error) => {
                // Finally blocks invoke arbitrary managed AdvanceTo/Dispose bodies.
                // Keep the thrown object alive until the original or replacement
                // exception has been committed to the output Task.
                let _error_root = match &error {
                    Trap::Exception(error) => Some(vm.heap.root(*error)?),
                    _ => None,
                };
                let error = if let Trap::Exception(exception) = error {
                    let _exception = vm.heap.root(exception)?;
                    match vm
                        .with_exception_boundary(|vm| {
                            adapters::recover(vm, &state, &Value::Object(exception))
                        })
                        .map_err(|trap| vm.normalize_trap(trap))
                    {
                        Ok(true) => continue,
                        Ok(false) => Trap::Exception(exception),
                        Err(error) => error,
                    }
                } else {
                    error
                };
                let error = match cleanup(vm, &state).map_err(|trap| vm.normalize_trap(trap)) {
                    Ok(()) => error,
                    Err(replacement) => replacement,
                };
                return match error {
                    Trap::Exception(error) => finish(vm, &state, Value::Null, Value::Object(error)),
                    other => Err(other),
                };
            }
        }
    }
}

fn cleanup(vm: &mut Runtime, state: &Value) -> VmResult<()> {
    crypto_stream::cleanup(vm, state)?;
    adapters::cleanup(vm, state)?;
    as_stream::cleanup(vm, state)?;
    base::cleanup(vm, state)
}
