//! A pending Pipe operation is an actual IValueTaskSource. Getting its result
//! observes the current committed buffer and consumes this operation once.
use super::*;
pub(super) const SOURCE_TYPE: &str = "UnityClr.PipeSource`1";
pub(super) const CANCEL_OPERATION: i32 = 42;
const OP_PIPE: u32 = 0xfe12_0301;
const OP_READ: u32 = 0xfe12_0302;
const OP_READY: u32 = 0xfe12_0303;
const OP_TOKEN: u32 = 0xfe12_0304;
const OP_TOKEN_CANCELED: u32 = 0xfe12_0305;
const OP_CANCELED: u32 = 0xfe12_0306;
const OP_CONSUMED: u32 = 0xfe12_0307;
const OP_MINIMUM: u32 = 0xfe12_0308;
const OP_WORK: u32 = 0xfe12_0309;
const OP_REGISTERED: u32 = 0xfe12_030a;
const OP_EPOCH: u32 = 0xfe12_030b;

pub(super) fn minimum(vm: &Runtime, operation: &Value) -> Result<i32> {
    number(vm, operation, OP_MINIMUM)
}
fn wrap(vm: &mut Runtime, operation: Value, read: bool) -> Value {
    let result = vm.builtin_type(if read { READ_RESULT } else { FLUSH_RESULT });
    let ty = vm.async_named_type("System.Threading.Tasks.ValueTask`1", &[result]);
    vm.async_struct(
        ty,
        &[(SOURCE, operation), (VALUE_TASK_TOKEN, Value::I32(0))],
    )
}
pub(super) fn precanceled(vm: &mut Runtime, result: &str, token: Value) -> VmResult<Value> {
    let ty = vm.builtin_type(result);
    let task = vm.async_new_task(Some(ty.clone()))?;
    let _task = vm.heap.root(task)?;
    put(vm, &Value::Object(task), CANCELLATION_TOKEN, token)?;
    vm.async_complete(task, CANCELLED, Value::Null, Value::Null)?;
    let vt = vm.async_named_type("System.Threading.Tasks.ValueTask`1", &[ty]);
    Ok(vm.async_struct(vt, &[(TASK, Value::Object(task))]))
}
fn disarm(vm: &mut Runtime, operation: &Value) -> Result<()> {
    let source = get(vm, operation, SOURCE)?;
    let work = get(vm, operation, CANCELLATION_WORK)?;
    if let Value::Object(work) = work {
        let receiver = Value::Object(work);
        if number(vm, &receiver, REGISTRATION_STATE)? == 1 {
            put(vm, &receiver, REGISTRATION_STATE, Value::I32(0))?;
            put(vm, &receiver, DISPOSED, Value::I32(1))?;
            scheduler::remove_registered_work(vm, &source, CALLBACKS, work)?;
            for key in [
                PAYLOAD,
                OTHER,
                TASK,
                EXECUTION_CONTEXT,
                SYNCHRONIZATION_CONTEXT,
            ] {
                put(vm, &receiver, key, Value::Null)?;
            }
        }
    }
    put(vm, operation, SOURCE, Value::Null)?;
    put(vm, operation, CANCELLATION_WORK, Value::Null)
}
pub(super) fn pending(
    vm: &mut Runtime,
    pipe: &Value,
    read: bool,
    minimum: i32,
    token: Value,
) -> VmResult<Value> {
    let key = if read {
        core::P_READ_OP
    } else {
        core::P_FLUSH_OP
    };
    let old = get(vm, pipe, key)?;
    if !matches!(old, Value::Null) {
        return Ok(wrap(vm, old, read));
    }
    let result = vm.builtin_type(if read { READ_RESULT } else { FLUSH_RESULT });
    let ty = vm.async_named_type(SOURCE_TYPE, &[result]);
    let operation = object(
        vm,
        ty,
        &[
            (OP_PIPE, pipe.clone()),
            (OP_READ, Value::I32(i32::from(read))),
            (OP_READY, Value::I32(0)),
            (OP_TOKEN, token.clone()),
            (OP_TOKEN_CANCELED, Value::I32(0)),
            (OP_CANCELED, Value::I32(0)),
            (OP_CONSUMED, Value::I32(0)),
            (OP_MINIMUM, Value::I32(minimum)),
            (OP_WORK, Value::Null),
            (OP_REGISTERED, Value::I32(0)),
            (OP_EPOCH, Value::I32(number(vm, pipe, core::P_EPOCH)?)),
            (SOURCE, Value::Null),
            (CANCELLATION_WORK, Value::Null),
        ],
    )?;
    let _operation = roots(vm, &operation)?;
    let admission = (|| -> VmResult<()> {
        let source = get(vm, &token, SOURCE)?;
        if !matches!(source, Value::Null) {
            let work = vm.async_work(
                CANCEL_OPERATION,
                operation.clone(),
                Value::Null,
                Value::Null,
            )?;
            let _work = vm.heap.root(work)?;
            let work_value = Value::Object(work);
            for (key, value) in [
                (REGISTRATION_STATE, Value::I32(0)),
                (DISPOSED, Value::I32(0)),
                (EXECUTION_CONTEXT, Value::Null),
                (SYNCHRONIZATION_CONTEXT, Value::Null),
            ] {
                put(vm, &work_value, key, value)?;
            }
            put(vm, &operation, SOURCE, source.clone())?;
            put(vm, &operation, CANCELLATION_WORK, Value::Object(work))?;
            vm.async_register_work(&token, work)?;
            if crate::platform::supports_native_threads() {
                vm.semaphore_promote_cancellation(&source)?;
            }
        }
        put(vm, pipe, key, operation.clone())?;
        Ok(())
    })();
    if let Err(error) = admission {
        disarm(vm, &operation)?;
        return Err(error);
    }
    Ok(wrap(vm, operation, read))
}
fn pipe_scheduler(vm: &Runtime, operation: &Value) -> Result<Value> {
    let pipe = get(vm, operation, OP_PIPE)?;
    let options = get(vm, &pipe, core::P_OPTIONS)?;
    get(
        vm,
        &options,
        if number(vm, operation, OP_READ)? != 0 {
            O_READER
        } else {
            O_WRITER
        },
    )
}
fn queued_requirement(vm: &mut Runtime, operation: &Value, work: &Value) -> Result<usize> {
    if matches!(work, Value::Null)
        || !matches!(get(vm, work, SYNCHRONIZATION_CONTEXT)?, Value::Null)
    {
        return Ok(0);
    }
    let schedule = pipe_scheduler(vm, operation)?;
    let ty = vm.value_type(&schedule)?;
    Ok(usize::from(vm.base_type_name(&ty)? == POOL_SCHEDULER))
}
fn reserve_dispatch(vm: &mut Runtime, count: usize) -> Result<()> {
    if count == 0 {
        return Ok(());
    }
    if crate::platform::supports_native_threads() {
        let queued = vm
            .queued_pool_resource_count()
            .checked_add(count)
            .ok_or_else(|| Error::ResourceLimit("Pipe continuation queue overflow".into()))?;
        if vm
            .resource_limits()
            .max_queued_pool_work
            .is_some_and(|limit| queued > limit)
        {
            return Err(Error::ResourceLimit(
                "Pipe continuation exceeds queued pool work limit".into(),
            ));
        }
        vm.thread_pool_ensure_capacity(count)?;
    } else {
        vm.task_scheduler
            .ready
            .try_reserve(count)
            .map_err(|error| Error::ResourceLimit(error.to_string()))?;
    }
    Ok(())
}
pub(super) fn preflight(vm: &mut Runtime, operation: &Value) -> Result<()> {
    preflight_many(vm, std::slice::from_ref(operation))
}
pub(super) fn preflight_many(vm: &mut Runtime, operations: &[Value]) -> Result<()> {
    let mut count = 0usize;
    for operation in operations {
        if matches!(operation, Value::Null) || number(vm, operation, OP_READY)? != 0 {
            continue;
        }
        let work = get(vm, operation, OP_WORK)?;
        count = count
            .checked_add(queued_requirement(vm, operation, &work)?)
            .ok_or_else(|| Error::ResourceLimit("Pipe dispatch count overflow".into()))?;
    }
    reserve_dispatch(vm, count)
}
pub(super) fn callback_operation(
    vm: &mut Runtime,
    pipe: &Value,
    read: bool,
    work: Value,
) -> Result<Value> {
    let ty = vm.builtin_type("UnityClr.PipeCompletionCallback");
    object(
        vm,
        ty,
        &[
            (OP_PIPE, pipe.clone()),
            (OP_READ, Value::I32(i32::from(read))),
            (OP_READY, Value::I32(0)),
            (OP_WORK, work),
        ],
    )
}

fn dispatch(vm: &mut Runtime, operation: &Value) -> VmResult<()> {
    let work = get(vm, operation, OP_WORK)?;
    if matches!(work, Value::Null) {
        return Ok(());
    }
    let _work = roots(vm, &work)?;
    if !matches!(get(vm, &work, SYNCHRONIZATION_CONTEXT)?, Value::Null) {
        return vm.async_enqueue(work.as_object()?);
    }
    let schedule = pipe_scheduler(vm, operation)?;
    let actual = vm.value_type(&schedule)?;
    let actual = vm.base_type_name(&actual)?;
    if actual == INLINE {
        vm.async_execute_work(work.as_object()?)?;
    } else if actual == POOL_SCHEDULER {
        put(
            vm,
            &work,
            POOL_DISPATCH,
            Value::I32(i32::from(crate::platform::supports_native_threads())),
        )?;
        vm.async_enqueue(work.as_object()?)?;
    } else {
        let callback = vm.async_work_delegate(work.as_object()?, true)?;
        let _callback = roots(vm, &callback)?;
        let callback_type = vm.async_named_type("System.Action`1", &[TypeHandle::builtin(28)]);
        let scheduler_type = vm.builtin_type(SCHEDULER);
        vm.async_interface_call(
            schedule,
            scheduler_type,
            "Schedule",
            &[callback_type, TypeHandle::builtin(28)],
            TypeHandle::builtin(1),
            &[callback, Value::Null],
        )?;
    }
    Ok(())
}
pub(super) fn ready(vm: &mut Runtime, operation: &Value) -> VmResult<()> {
    if number(vm, operation, OP_READY)? != 0 {
        return Ok(());
    }
    preflight(vm, operation)?;
    put(vm, operation, OP_READY, Value::I32(1))?;
    vm.thread_notify();
    dispatch(vm, operation)
}
pub(super) fn cancel_pending(vm: &mut Runtime, operation: &Value) -> VmResult<()> {
    preflight(vm, operation)?;
    put(vm, operation, OP_CANCELED, Value::I32(1))?;
    ready(vm, operation)
}
pub(super) fn cancel(vm: &mut Runtime, operation: Value) -> VmResult<()> {
    if number(vm, &operation, OP_CONSUMED)? != 0 {
        return Ok(());
    }
    preflight(vm, &operation)?;
    put(vm, &operation, OP_TOKEN_CANCELED, Value::I32(1))?;
    ready(vm, &operation)
}

pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    params: &[TypeHandle],
    returned: &TypeHandle,
) -> VmResult<Option<Value>> {
    let actual = vm.value_type(&args[0])?;
    if vm.base_type_name(&actual)? != SOURCE_TYPE || actual.generic_args.len() != 1 {
        return Err(unsupported(e));
    }
    let result = actual.generic_args[0].clone();
    let short = TypeHandle::builtin(6);
    let void = TypeHandle::builtin(1);
    let status = vm.builtin_type("System.Threading.Tasks.Sources.ValueTaskSourceStatus");
    let flags = vm.builtin_type("System.Threading.Tasks.Sources.ValueTaskSourceOnCompletedFlags");
    let callback = vm.async_named_type("System.Action`1", &[TypeHandle::builtin(28)]);
    let (expected, ret) = match e.name.as_str() {
        "GetStatus" => (vec![short.clone()], status),
        "GetResult" => (vec![short.clone()], result),
        "OnCompleted" => (vec![callback, TypeHandle::builtin(28), short, flags], void),
        _ => return Err(unsupported(e)),
    };
    if params != expected || *returned != ret || !shape(vm, e, args, true, 0, params, returned) {
        return Err(unsupported(e));
    }
    let operation = &args[0];
    let _operation = roots(vm, operation)?;
    let token = args[if e.name == "OnCompleted" { 3 } else { 1 }].as_i32()?;
    let pipe = get(vm, operation, OP_PIPE)?;
    if token != 0
        || number(vm, operation, OP_CONSUMED)? != 0
        || number(vm, operation, OP_EPOCH)? != number(vm, &pipe, core::P_EPOCH)?
    {
        return Err(invalid_operation(
            "The Pipe operation has already been consumed.",
        ));
    }
    match e.name.as_str() {
        "GetStatus" => Ok(Some(Value::I32(number(vm, operation, OP_READY)?))),
        "GetResult" => {
            if number(vm, operation, OP_READY)? == 0 {
                return Err(invalid_operation("The Pipe operation has not completed."));
            }
            let pipe = get(vm, operation, OP_PIPE)?;
            let read = number(vm, operation, OP_READ)? != 0;
            disarm(vm, operation)?;
            put(vm, operation, OP_CONSUMED, Value::I32(1))?;
            put(
                vm,
                &pipe,
                if read {
                    core::P_READ_OP
                } else {
                    core::P_FLUSH_OP
                },
                Value::Null,
            )?;
            if number(vm, operation, OP_TOKEN_CANCELED)? != 0 {
                let token = get(vm, operation, OP_TOKEN)?;
                let error = vm.async_cancellation_exception(
                    "System.OperationCanceledException",
                    token,
                    None,
                )?;
                return Err(Trap::Exception(error));
            }
            let canceled = number(vm, operation, OP_CANCELED)? != 0;
            if read {
                core::take_read(vm, &pipe, canceled).map(Some)
            } else {
                core::current_flush(vm, &pipe, canceled).map(Some)
            }
        }
        "OnCompleted" => {
            if matches!(args[1], Value::Null) {
                return Err(
                    vm.completion_parameter_error("System.ArgumentNullException", "continuation")
                );
            }
            if number(vm, operation, OP_REGISTERED)? != 0 {
                return Err(invalid_operation(
                    "Concurrent operations are not supported.",
                ));
            }
            let flags = args[4].as_i32()?;
            let pipe = get(vm, operation, OP_PIPE)?;
            let options = get(vm, &pipe, core::P_OPTIONS)?;
            let execution = if flags & 2 != 0 {
                vm.capture_execution_context()?
            } else {
                Value::Null
            };
            let _execution = roots(vm, &execution)?;
            let mut sync = if flags & 1 != 0 && number(vm, &options, O_SYNC)? != 0 {
                vm.synchronization_context.clone()
            } else {
                Value::Null
            };
            if !matches!(sync, Value::Null) {
                let ty = vm.value_type(&sync)?;
                if ty.is_builtin()
                    && vm.base_type_name(&ty)? == "System.Threading.SynchronizationContext"
                {
                    sync = Value::Null;
                }
            }
            let work = vm.async_work(ACTION, args[1].clone(), args[2].clone(), Value::Null)?;
            let _work = vm.heap.root(work)?;
            let value = Value::Object(work);
            put(vm, &value, HAS_STATE, Value::I32(1))?;
            put(vm, &value, EXECUTION_CONTEXT, execution)?;
            put(vm, &value, SYNCHRONIZATION_CONTEXT, sync)?;
            put(vm, &value, POOL_DISPATCH, Value::I32(0))?;
            if number(vm, operation, OP_READY)? != 0 {
                let count = queued_requirement(vm, operation, &value)?;
                reserve_dispatch(vm, count)?;
            }
            put(vm, operation, OP_WORK, value)?;
            put(vm, operation, OP_REGISTERED, Value::I32(1))?;
            if number(vm, operation, OP_READY)? != 0 {
                dispatch(vm, operation)?;
            }
            Ok(None)
        }
        _ => Err(unsupported(e)),
    }
}
