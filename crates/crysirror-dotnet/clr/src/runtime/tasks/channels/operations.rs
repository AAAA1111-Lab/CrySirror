//! Queue transitions and asynchronous operation ownership. Cancellation removes
//! only its own waiter; completion never discards already accepted items.
use super::*;

fn queue_keys(kind: i32) -> Result<(u32, u32)> {
    if !(READ..=WAIT_WRITE).contains(&kind) {
        return Err(invalid("invalid channel waiter kind"));
    }
    let head = CH_WAIT_BASE + kind as u32 * 2;
    Ok((head, head + 1))
}

fn append(vm: &mut Runtime, owner: ObjectRef, node: ObjectRef, head: u32, tail: u32) -> Result<()> {
    let previous = get(vm, owner, tail)?;
    put(vm, node, CH_PREV, previous.clone())?;
    put(vm, node, CH_NEXT, Value::Null)?;
    if let Value::Object(previous) = previous {
        put(vm, previous, CH_NEXT, Value::Object(node))?;
    } else {
        put(vm, owner, head, Value::Object(node))?;
    }
    put(vm, owner, tail, Value::Object(node))
}

fn remove(vm: &mut Runtime, owner: ObjectRef, node: ObjectRef, head: u32, tail: u32) -> Result<()> {
    let previous = get(vm, node, CH_PREV)?;
    let next = get(vm, node, CH_NEXT)?;
    if let Value::Object(previous) = previous {
        put(vm, previous, CH_NEXT, next.clone())?;
    } else {
        put(vm, owner, head, next.clone())?;
    }
    if let Value::Object(next) = next {
        put(vm, next, CH_PREV, previous.clone())?;
    } else {
        put(vm, owner, tail, previous.clone())?;
    }
    put(vm, node, CH_PREV, Value::Null)?;
    put(vm, node, CH_NEXT, Value::Null)
}

fn unlink_waiter(vm: &mut Runtime, waiter: ObjectRef) -> Result<()> {
    if number(vm, waiter, CH_PHASE)? == 1 {
        let channel = get(vm, waiter, CH_OWNER)?.as_object()?;
        let (head, tail) = queue_keys(number(vm, waiter, CH_KIND)?)?;
        remove(vm, channel, waiter, head, tail)?;
    }
    put(vm, waiter, CH_PHASE, Value::I32(2))
}

fn snapshot(vm: &mut Runtime, channel: ObjectRef, kind: i32) -> Result<Vec<RootedObject>> {
    let mut result = Vec::new();
    let (head, _) = queue_keys(kind)?;
    let mut node = link(vm, channel, head)?;
    while let Some(current) = node {
        charge(vm, 1)?;
        result
            .try_reserve(1)
            .map_err(|e| Error::ResourceLimit(e.to_string()))?;
        result.push(vm.heap.root(current)?);
        node = link(vm, current, CH_NEXT)?;
    }
    Ok(result)
}

/// Reject exhausted dispatch capacity before consuming an item or publishing a
/// terminal state. All queue changes between this check and dispatch hold the
/// same domain gate. Custom scheduler callbacks remain arbitrary managed code.
pub(super) fn preflight(vm: &mut Runtime, tasks: &[ObjectRef]) -> Result<()> {
    let mut pool = 0usize;
    let mut local = 0usize;
    for &task in tasks {
        if vm.async_status(task)? >= SUCCEEDED {
            continue;
        }
        let forced = number(vm, task, ASYNC_CONTINUATIONS)? != 0;
        for work in vm.async_list(&Value::Object(task), WAITERS)? {
            charge(vm, 1)?;
            if forced {
                if vm.async_i32(&work, POOL_DISPATCH, 0)? != 0 {
                    pool = pool.checked_add(1).ok_or_else(|| {
                        Error::ResourceLimit("channel continuation count overflow".into())
                    })?;
                } else {
                    local = local.checked_add(1).ok_or_else(|| {
                        Error::ResourceLimit("channel continuation count overflow".into())
                    })?;
                }
            }
        }
    }
    let queued = vm
        .queued_pool_resource_count()
        .checked_add(pool)
        .ok_or_else(|| Error::ResourceLimit("channel continuation queue overflow".into()))?;
    if vm
        .resource_limits()
        .max_queued_pool_work
        .is_some_and(|limit| queued > limit)
    {
        return Err(Error::ResourceLimit(
            "channel continuation exceeds queued pool work limit".into(),
        ));
    }
    vm.task_scheduler
        .ready
        .try_reserve(local)
        .map_err(|e| Error::ResourceLimit(e.to_string()))?;
    if pool != 0 {
        vm.thread_pool_ensure_capacity(pool)?;
    }
    Ok(())
}

fn waiter_tasks(vm: &Runtime, nodes: &[RootedObject]) -> Result<Vec<ObjectRef>> {
    nodes
        .iter()
        .map(|node| get(vm, node.object(), TASK)?.as_object())
        .collect()
}

pub(super) fn disarm(vm: &mut Runtime, waiter: ObjectRef) -> Result<()> {
    let source = get(vm, waiter, SOURCE)?;
    if let Some(work) = link(vm, waiter, CANCELLATION_WORK)? {
        if number(vm, work, REGISTRATION_STATE)? == 1 {
            put(vm, work, REGISTRATION_STATE, Value::I32(0))?;
            put(vm, work, DISPOSED, Value::I32(1))?;
            scheduler::remove_registered_work(vm, &source, CALLBACKS, work)?;
            for key in [
                PAYLOAD,
                OTHER,
                TASK,
                EXECUTION_CONTEXT,
                SYNCHRONIZATION_CONTEXT,
            ] {
                put(vm, work, key, Value::Null)?;
            }
        }
    }
    put(vm, waiter, SOURCE, Value::Null)?;
    put(vm, waiter, CANCELLATION_WORK, Value::Null)
}

/// Roll back an unpublished internal await. Only a waiter owned by this module
/// can be withdrawn; a caller's unrelated Task is never canceled or completed.
pub(super) fn abandon(vm: &mut Runtime, task: ObjectRef) -> Result<()> {
    let Some(waiter) = link(vm, task, CH_KEEPALIVE)? else {
        return Ok(());
    };
    let ty = vm.value_type(&Value::Object(waiter))?;
    if vm.base_type_name(&ty)? != "UnityClr.ChannelWaiter" {
        return Ok(());
    }
    if number(vm, waiter, CH_PHASE)? < 2 {
        unlink_waiter(vm, waiter)?;
        disarm(vm, waiter)?;
        for key in [CH_OWNER, CH_VALUE, CH_TOKEN, TASK] {
            put(vm, waiter, key, Value::Null)?;
        }
        put(vm, task, CH_KEEPALIVE, Value::Null)?;
    }
    Ok(())
}

fn settle(vm: &mut Runtime, waiter: ObjectRef, value: Value, error: Value) -> VmResult<()> {
    let _root = vm.heap.root(waiter)?;
    let _value = roots(vm, &value)?;
    let _error = roots(vm, &error)?;
    let task = get(vm, waiter, TASK)?.as_object()?;
    let canceled = cancellation(vm, &error)?;
    let token = if canceled {
        vm.async_exception_token(error.as_object()?)?
    } else {
        Value::Null
    };
    disarm(vm, waiter)?;
    put(vm, waiter, CH_PHASE, Value::I32(3))?;
    put(vm, waiter, CH_OWNER, Value::Null)?;
    put(vm, waiter, CH_VALUE, Value::Null)?;
    put(vm, waiter, CH_TOKEN, Value::Null)?;
    put(vm, task, CH_KEEPALIVE, Value::Null)?;
    if canceled {
        put(vm, task, CANCELLATION_TOKEN, token)?;
    }
    vm.async_complete(
        task,
        if canceled {
            CANCELLED
        } else if matches!(error, Value::Null) {
            SUCCEEDED
        } else {
            FAULTED
        },
        value,
        error,
    )?;
    Ok(())
}

pub(super) fn cancel(vm: &mut Runtime, waiter: ObjectRef) -> VmResult<()> {
    if number(vm, waiter, CH_PHASE)? >= 2 {
        return Ok(());
    }
    let _waiter = vm.heap.root(waiter)?;
    let token = get(vm, waiter, CH_TOKEN)?;
    let error =
        vm.async_cancellation_exception("System.OperationCanceledException", token, None)?;
    let _error = vm.heap.root(error)?;
    let task = get(vm, waiter, TASK)?.as_object()?;
    preflight(vm, &[task])?;
    unlink_waiter(vm, waiter)?;
    settle(vm, waiter, Value::Null, Value::Object(error))
}

fn active_head(vm: &mut Runtime, channel: ObjectRef, kind: i32) -> VmResult<Option<ObjectRef>> {
    let (head, _) = queue_keys(kind)?;
    loop {
        let Some(waiter) = link(vm, channel, head)? else {
            return Ok(None);
        };
        charge(vm, 1)?;
        if vm.async_token_cancelled(&get(vm, waiter, CH_TOKEN)?)? {
            cancel(vm, waiter)?;
        } else {
            return Ok(Some(waiter));
        }
    }
}

fn pending(
    vm: &mut Runtime,
    channel: ObjectRef,
    element: TypeHandle,
    kind: i32,
    item: Value,
    token: Value,
) -> VmResult<Value> {
    let result = match kind {
        READ => Some(element),
        WRITE => None,
        _ => Some(TypeHandle::builtin(2)),
    };
    let task = promise(vm, result.clone(), number(vm, channel, CH_ALLOW_SYNC)? != 0)?;
    let _task = vm.heap.root(task)?;
    let ty = vm.builtin_type("UnityClr.ChannelWaiter");
    let waiter = object(
        vm,
        ty,
        &[
            (CH_OWNER, Value::Object(channel)),
            (CH_KIND, Value::I32(kind)),
            (CH_PHASE, Value::I32(0)),
            (CH_VALUE, item),
            (CH_TOKEN, token.clone()),
            (TASK, Value::Object(task)),
            (CH_PREV, Value::Null),
            (CH_NEXT, Value::Null),
            (SOURCE, Value::Null),
            (CANCELLATION_WORK, Value::Null),
        ],
    )?;
    let _waiter = vm.heap.root(waiter)?;
    put(vm, task, CH_KEEPALIVE, Value::Object(waiter))?;
    let admission = (|| -> VmResult<()> {
        let source = vm.async_get(&token, SOURCE)?;
        if !matches!(source, Value::Null) {
            let work = vm.async_work(
                CANCEL_OPERATION,
                Value::Object(waiter),
                Value::Null,
                Value::Null,
            )?;
            let _work = vm.heap.root(work)?;
            put(vm, waiter, SOURCE, source.clone())?;
            put(vm, waiter, CANCELLATION_WORK, Value::Object(work))?;
            vm.async_register_work(&token, work)?;
            if crate::platform::supports_native_threads() {
                vm.semaphore_promote_cancellation(&source)?;
            }
        }
        if number(vm, waiter, CH_PHASE)? < 2 {
            let (head, tail) = queue_keys(kind)?;
            append(vm, channel, waiter, head, tail)?;
            put(vm, waiter, CH_PHASE, Value::I32(1))?;
        }
        Ok(())
    })();
    if let Err(error) = admission {
        unlink_waiter(vm, waiter)?;
        disarm(vm, waiter)?;
        put(vm, task, CH_KEEPALIVE, Value::Null)?;
        put(vm, waiter, CH_OWNER, Value::Null)?;
        return Err(error);
    }
    Ok(value_task(vm, result, Some(task), Value::Null))
}

fn finish_completion(vm: &mut Runtime, channel: ObjectRef) -> VmResult<()> {
    if number(vm, channel, CH_CLOSED)? == 0 || number(vm, channel, CH_COUNT)? != 0 {
        return Ok(());
    }
    let task = get(vm, channel, CH_COMPLETION)?.as_object()?;
    let error = get(vm, channel, CH_ERROR)?;
    let canceled = cancellation(vm, &error)?;
    if canceled {
        let token = vm.async_exception_token(error.as_object()?)?;
        put(vm, task, CANCELLATION_TOKEN, token)?;
    }
    vm.async_complete(
        task,
        if canceled {
            CANCELLED
        } else if matches!(error, Value::Null) {
            SUCCEEDED
        } else {
            FAULTED
        },
        Value::Null,
        if canceled { Value::Null } else { error },
    )?;
    Ok(())
}

pub(super) fn read(vm: &mut Runtime, channel: ObjectRef, peek: bool) -> VmResult<Option<Value>> {
    let _channel = vm.heap.root(channel)?;
    // Cancellation can run managed continuations; finish that work before
    // observing the buffer head or its payload, including a recycled head node.
    let writer = if peek {
        None
    } else {
        active_head(vm, channel, WRITE)?
    };
    let Some(node) = link(vm, channel, CH_HEAD)? else {
        return Ok(None);
    };
    let _node = vm.heap.root(node)?;
    let value = get(vm, node, CH_VALUE)?;
    let _value = roots(vm, &value)?;
    if peek {
        return Ok(Some(value));
    }
    let writer_root = writer.map(|w| vm.heap.root(w)).transpose()?;
    let waiting_writers = if writer.is_none() && number(vm, channel, CH_CLOSED)? == 0 {
        snapshot(vm, channel, WAIT_WRITE)?
    } else {
        vec![]
    };
    let mut tasks = waiter_tasks(vm, &waiting_writers)?;
    if let Some(writer) = writer {
        tasks.push(get(vm, writer, TASK)?.as_object()?);
    }
    if number(vm, channel, CH_CLOSED)? != 0 && number(vm, channel, CH_COUNT)? == 1 {
        tasks.push(get(vm, channel, CH_COMPLETION)?.as_object()?);
    }
    preflight(vm, &tasks)?;
    let item = writer.map(|w| get(vm, w, CH_VALUE)).transpose()?;
    remove(vm, channel, node, CH_HEAD, CH_TAIL)?;
    let count = number(vm, channel, CH_COUNT)?;
    put(vm, channel, CH_COUNT, Value::I32(count - 1))?;
    if let Some(writer) = writer {
        unlink_waiter(vm, writer)?;
        put(vm, node, CH_VALUE, item.unwrap())?;
        append(vm, channel, node, CH_HEAD, CH_TAIL)?;
        put(vm, channel, CH_COUNT, Value::I32(count))?;
    } else {
        put(vm, node, CH_VALUE, Value::Null)?;
    }
    for waiter in &waiting_writers {
        unlink_waiter(vm, waiter.object())?;
    }
    if let Some(writer) = writer {
        settle(vm, writer, Value::Null, Value::Null)?;
    }
    for waiter in waiting_writers {
        settle(vm, waiter.object(), Value::I32(1), Value::Null)?;
    }
    finish_completion(vm, channel)?;
    drop(writer_root);
    Ok(Some(value))
}

pub(super) fn write(vm: &mut Runtime, channel: ObjectRef, item: Value) -> VmResult<bool> {
    let _channel = vm.heap.root(channel)?;
    if number(vm, channel, CH_CLOSED)? != 0 {
        return Ok(false);
    }
    if let Some(reader) = active_head(vm, channel, READ)? {
        if number(vm, channel, CH_CLOSED)? != 0 {
            return Ok(false);
        }
        let _reader = vm.heap.root(reader)?;
        let task = get(vm, reader, TASK)?.as_object()?;
        preflight(vm, &[task])?;
        unlink_waiter(vm, reader)?;
        settle(vm, reader, item, Value::Null)?;
        return Ok(true);
    }
    if number(vm, channel, CH_CLOSED)? != 0 {
        return Ok(false);
    }
    let count = number(vm, channel, CH_COUNT)?;
    let capacity = number(vm, channel, CH_CAPACITY)?;
    if capacity < 0 || count < capacity {
        let next_count = count
            .checked_add(1)
            .ok_or_else(|| Error::ResourceLimit("channel item count exceeds Int32".into()))?;
        let readers = snapshot(vm, channel, WAIT_READ)?;
        preflight(vm, &waiter_tasks(vm, &readers)?)?;
        let ty = vm.builtin_type("UnityClr.ChannelItem");
        let node = object(
            vm,
            ty,
            &[
                (CH_VALUE, item),
                (CH_NEXT, Value::Null),
                (CH_PREV, Value::Null),
            ],
        )?;
        let _node = vm.heap.root(node)?;
        append(vm, channel, node, CH_HEAD, CH_TAIL)?;
        put(vm, channel, CH_COUNT, Value::I32(next_count))?;
        for reader in &readers {
            unlink_waiter(vm, reader.object())?;
        }
        for reader in readers {
            settle(vm, reader.object(), Value::I32(1), Value::Null)?;
        }
        return Ok(true);
    }
    let mode = number(vm, channel, CH_MODE)?;
    if mode == 0 {
        return Ok(false);
    }
    let discarded = if mode == 3 {
        item
    } else {
        let node = get(vm, channel, if mode == 1 { CH_TAIL } else { CH_HEAD })?.as_object()?;
        let old = get(vm, node, CH_VALUE)?;
        put(vm, node, CH_VALUE, item)?;
        if mode == 2 {
            remove(vm, channel, node, CH_HEAD, CH_TAIL)?;
            append(vm, channel, node, CH_HEAD, CH_TAIL)?;
        }
        old
    };
    let callback = get(vm, channel, CH_DROPPED)?;
    let _discarded = roots(vm, &discarded)?;
    if !matches!(callback, Value::Null) {
        vm.async_invoke_delegate(callback, vec![discarded])?;
    }
    Ok(true)
}

pub(super) fn asynchronous(
    vm: &mut Runtime,
    channel: ObjectRef,
    element: TypeHandle,
    kind: i32,
    item: Value,
    token: Value,
) -> VmResult<Value> {
    let result = match kind {
        READ => Some(element.clone()),
        WRITE => None,
        _ => Some(TypeHandle::builtin(2)),
    };
    if vm.async_token_cancelled(&token)? {
        return canceled_value(vm, result, token);
    }
    let attempt = (|| -> VmResult<Option<Value>> {
        match kind {
            READ => {
                if let Some(value) = read(vm, channel, false)? {
                    return Ok(Some(value_task(vm, result.clone(), None, value)));
                }
            }
            WRITE => {
                if write(vm, channel, item.clone())? {
                    return Ok(Some(value_task(vm, None, None, Value::Null)));
                }
            }
            WAIT_READ if number(vm, channel, CH_COUNT)? != 0 => {
                return Ok(Some(value_task(vm, result.clone(), None, Value::I32(1))))
            }
            WAIT_WRITE
                if number(vm, channel, CH_CLOSED)? == 0
                    && (number(vm, channel, CH_CAPACITY)? < 0
                        || number(vm, channel, CH_MODE)? != 0
                        || number(vm, channel, CH_COUNT)? < number(vm, channel, CH_CAPACITY)?) =>
            {
                return Ok(Some(value_task(vm, result.clone(), None, Value::I32(1))))
            }
            _ => {}
        }
        Ok(None)
    })();
    match attempt {
        Ok(Some(value)) => return Ok(value),
        Err(error) if kind == WRITE => return Err(error),
        Err(error) => {
            return match vm.normalize_trap(error) {
                Trap::Exception(error) => {
                    let _root = vm.heap.root(error)?;
                    let canceled = cancellation(vm, &Value::Object(error))?;
                    let token = if canceled {
                        vm.async_exception_token(error)?
                    } else {
                        Value::Null
                    };
                    fault_value(vm, result, error, canceled, token, true)
                }
                error => Err(error),
            }
        }
        Ok(None) => {}
    }
    if number(vm, channel, CH_CLOSED)? != 0 {
        let terminal = get(vm, channel, CH_ERROR)?;
        if kind >= WAIT_READ && matches!(terminal, Value::Null) {
            return Ok(value_task(vm, result, None, Value::I32(0)));
        }
        if kind == READ && cancellation(vm, &terminal)? {
            let mut token = vm.async_exception_token(terminal.as_object()?)?;
            if !vm.async_token_cancelled(&token)? {
                let ty = vm.builtin_type("System.Threading.CancellationToken");
                token = vm.async_struct(ty, &[(CANCELED, Value::I32(1))]);
            }
            return canceled_value(vm, result, token);
        }
        let error = if kind < WAIT_READ {
            closed_error(vm, terminal)?
        } else {
            terminal.as_object()?
        };
        let _error = vm.heap.root(error)?;
        let canceled = cancellation(vm, &Value::Object(error))?;
        let token = if canceled {
            vm.async_exception_token(error)?
        } else {
            Value::Null
        };
        return fault_value(vm, result, error, canceled, token, true);
    }
    pending(vm, channel, element, kind, item, token)
}

pub(super) fn complete(vm: &mut Runtime, channel: ObjectRef, error: Value) -> VmResult<bool> {
    if number(vm, channel, CH_CLOSED)? != 0 {
        return Ok(false);
    }
    let _channel = vm.heap.root(channel)?;
    let exception = vm.builtin_type("System.Exception");
    if !vm.assignable(&error, &exception)? {
        return Err(invalid("channel completion requires an Exception").into());
    }
    let readers = snapshot(vm, channel, READ)?;
    let writers = snapshot(vm, channel, WRITE)?;
    let read_waits = snapshot(vm, channel, WAIT_READ)?;
    let write_waits = snapshot(vm, channel, WAIT_WRITE)?;
    let closed = if readers.is_empty() && writers.is_empty() {
        None
    } else {
        Some(closed_error(vm, error.clone())?)
    };
    let _closed = closed.map(|o| vm.heap.root(o)).transpose()?;
    let mut tasks = Vec::new();
    for nodes in [&readers, &writers, &read_waits, &write_waits] {
        tasks.extend(waiter_tasks(vm, nodes)?);
    }
    if number(vm, channel, CH_COUNT)? == 0 {
        tasks.push(get(vm, channel, CH_COMPLETION)?.as_object()?);
    }
    preflight(vm, &tasks)?;
    put(vm, channel, CH_CLOSED, Value::I32(1))?;
    put(vm, channel, CH_ERROR, error.clone())?;
    for nodes in [&readers, &writers, &read_waits, &write_waits] {
        for node in nodes {
            unlink_waiter(vm, node.object())?;
        }
    }
    // Completion is visible before reader/writer continuations, as in CoreCLR.
    finish_completion(vm, channel)?;
    for node in readers.into_iter().chain(writers) {
        settle(
            vm,
            node.object(),
            Value::Null,
            Value::Object(closed.unwrap()),
        )?;
    }
    for node in read_waits.into_iter().chain(write_waits) {
        settle(vm, node.object(), Value::I32(0), error.clone())?;
    }
    Ok(true)
}
