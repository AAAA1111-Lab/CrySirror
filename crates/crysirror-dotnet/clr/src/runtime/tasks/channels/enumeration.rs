//! Real suspension for base Reader/Writer loops and ReadAllAsync. Each iterator
//! keeps its reader, linked token, pending await and current item in traced fields.
use super::*;

const ENUM_STATE: u32 = 0xfe10_0040;
const ENUM_INITIAL_TOKEN: u32 = 0xfe10_0041;
const ENUM_THREAD: u32 = 0xfe10_0042;
const ENUM_CURRENT: u32 = 0xfe10_0043;
const ENUM_LINKED: u32 = 0xfe10_0044;
const LOOP_CELL: u32 = 0xfe10_0045;
const LOOP_AWAIT: u32 = 0xfe10_0046;
const LOOP_AWAIT_TASK: u32 = 0xfe10_0047;
const LOOP_WORK: u32 = 0xfe10_0048;
const ENUMERATE: i32 = 2;

fn new_state(
    vm: &mut Runtime,
    reader: Value,
    element: TypeHandle,
    item: Value,
    token: Value,
    iterator: bool,
    kind: i32,
) -> Result<ObjectRef> {
    let value = vm.default_value(&element)?;
    let cell = vm.async_array(element.clone(), vec![value.clone()])?;
    let _cell = vm.heap.root(cell)?;
    let ty = generic(vm, if iterator { ITERATOR } else { LOOP }, &[element]);
    object(
        vm,
        ty,
        &[
            (CH_OWNER, reader),
            (CH_VALUE, item),
            (CH_TOKEN, token.clone()),
            (CH_KIND, Value::I32(kind)),
            (CH_PHASE, Value::I32(i32::from(!iterator))),
            (ENUM_STATE, Value::I32(if iterator { -2 } else { 0 })),
            (ENUM_INITIAL_TOKEN, token),
            (ENUM_THREAD, Value::I64(vm.thread_id as i64)),
            (ENUM_CURRENT, value),
            (ENUM_LINKED, Value::Null),
            (LOOP_CELL, Value::Object(cell)),
            (LOOP_AWAIT, Value::Null),
            (LOOP_AWAIT_TASK, Value::Null),
            (LOOP_WORK, Value::Null),
            (TASK, Value::Null),
            (EXECUTION_CONTEXT, Value::Null),
        ],
    )
}

pub(super) fn create(
    vm: &mut Runtime,
    reader: Value,
    element: TypeHandle,
    token: Value,
) -> Result<ObjectRef> {
    new_state(vm, reader, element, Value::Null, token, true, ENUMERATE)
}

fn invoke(
    vm: &mut Runtime,
    state: ObjectRef,
    name: &str,
    parameters: &[TypeHandle],
    returned: TypeHandle,
    arguments: &[Value],
) -> VmResult<Option<Value>> {
    let ty = vm.value_type(&Value::Object(state))?;
    let writer = number(vm, state, CH_KIND)? == WRITE;
    let contract = generic(vm, if writer { WRITER } else { READER }, &ty.generic_args);
    vm.async_interface_call(
        get(vm, state, CH_OWNER)?,
        contract,
        name,
        parameters,
        returned,
        arguments,
    )
}

fn dispose_links(vm: &mut Runtime, state: ObjectRef) -> Result<()> {
    if let Some(linked) = link(vm, state, ENUM_LINKED)? {
        let source = Value::Object(linked);
        for work in vm.async_list(&source, LINKS)? {
            let parent = vm.async_get(&work, SOURCE)?;
            if vm.async_i32(&work, REGISTRATION_STATE, 0)? == 1 {
                vm.async_set(&work, REGISTRATION_STATE, Value::I32(0))?;
                vm.async_set(&work, DISPOSED, Value::I32(1))?;
                scheduler::remove_registered_work(vm, &parent, CALLBACKS, work.as_object()?)?;
                vm.async_set(&work, PAYLOAD, Value::Null)?;
            }
        }
        vm.async_set(&source, LINKS, Value::Null)?;
        vm.async_set(&source, DISPOSED, Value::I32(1))?;
        put(vm, state, ENUM_LINKED, Value::Null)?;
    }
    Ok(())
}

fn combine(vm: &mut Runtime, first: Value, second: Value) -> VmResult<(Value, Option<ObjectRef>)> {
    if !scheduler::can_cancel(vm, Some(&first))? {
        return Ok((second, None));
    }
    if !scheduler::can_cancel(vm, Some(&second))?
        || (vm.async_get(&first, SOURCE)? == vm.async_get(&second, SOURCE)?
            && vm.async_i32(&first, CANCELED, 0)? == vm.async_i32(&second, CANCELED, 0)?)
    {
        return Ok((first, None));
    }
    let ty = vm.builtin_type("System.Threading.CancellationTokenSource");
    let linked = vm.new_object(&ty)?;
    let _linked = vm.heap.root(linked)?;
    let mut registrations = Vec::new();
    let mut registered = Vec::new();
    let admission = (|| -> VmResult<()> {
        for token in [first, second] {
            let work = vm.async_work(
                CANCEL_SOURCE,
                Value::Object(linked),
                Value::Null,
                Value::Null,
            )?;
            registrations.push(vm.heap.root(work)?);
            let source = vm.async_get(&token, SOURCE)?;
            put(vm, work, SOURCE, source)?;
            registered.push(work);
            vm.async_register_work(&token, work)?;
        }
        vm.async_set_list(
            &Value::Object(linked),
            LINKS,
            registered.iter().copied().map(Value::Object).collect(),
        )?;
        Ok(())
    })();
    if let Err(error) = admission {
        for work in registered {
            let parent = get(vm, work, SOURCE)?;
            if number(vm, work, REGISTRATION_STATE)? == 1 {
                put(vm, work, REGISTRATION_STATE, Value::I32(0))?;
                scheduler::remove_registered_work(vm, &parent, CALLBACKS, work)?;
                put(vm, work, PAYLOAD, Value::Null)?;
            }
        }
        return Err(error);
    }
    let token_type = vm.builtin_type("System.Threading.CancellationToken");
    Ok((
        vm.async_struct(token_type, &[(SOURCE, Value::Object(linked))]),
        Some(linked),
    ))
}

pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    owner: &str,
    actual: &TypeHandle,
) -> VmResult<Option<Value>> {
    if actual.generic_args.len() != 1 || !e.owner.is_builtin() {
        return Err(unsupported(e));
    }
    let element = actual.generic_args[0].clone();
    let token_type = vm.builtin_type("System.Threading.CancellationToken");
    let boolean_task = generic(
        vm,
        "System.Threading.Tasks.ValueTask`1",
        &[TypeHandle::builtin(2)],
    );
    let void_task = vm.builtin_type("System.Threading.Tasks.ValueTask");
    let iterator = generic(
        vm,
        "System.Collections.Generic.IAsyncEnumerator`1",
        &[element.clone()],
    );
    let (parameters, returned) = match (owner, e.name.as_str()) {
        ("System.Collections.Generic.IAsyncEnumerable`1", "GetAsyncEnumerator")
            if e.owner.generic_args == [element.clone()] =>
        {
            (vec![token_type], iterator)
        }
        ("System.Collections.Generic.IAsyncEnumerator`1", "MoveNextAsync")
            if e.owner.generic_args == [element.clone()] =>
        {
            (vec![], boolean_task)
        }
        ("System.Collections.Generic.IAsyncEnumerator`1", "get_Current")
            if e.owner.generic_args == [element.clone()] =>
        {
            (vec![], element.clone())
        }
        ("System.IAsyncDisposable", "DisposeAsync") if e.owner.generic_args.is_empty() => {
            (vec![], void_task)
        }
        _ => return Err(unsupported(e)),
    };
    if !shape(vm, e, args, true, 0, &parameters, &returned) {
        return Err(unsupported(e));
    }
    let state = receiver(vm, e, args)?;
    let _state = vm.heap.root(state)?;
    match e.name.as_str() {
        "GetAsyncEnumerator" => {
            let reuse = number(vm, state, ENUM_STATE)? == -2
                && get(vm, state, ENUM_THREAD)?.as_i64()? == vm.thread_id as i64;
            let target = if reuse {
                state
            } else {
                create(
                    vm,
                    get(vm, state, CH_OWNER)?,
                    element,
                    get(vm, state, ENUM_INITIAL_TOKEN)?,
                )?
            };
            let _target = vm.heap.root(target)?;
            let initial = get(vm, state, ENUM_INITIAL_TOKEN)?;
            let (token, linked) = combine(vm, initial, args[1].clone())?;
            put(vm, target, CH_TOKEN, token)?;
            put(
                vm,
                target,
                ENUM_LINKED,
                linked.map(Value::Object).unwrap_or(Value::Null),
            )?;
            put(vm, target, ENUM_STATE, Value::I32(0))?;
            Ok(Some(Value::Object(target)))
        }
        "get_Current" => Ok(Some(get(vm, state, ENUM_CURRENT)?)),
        "MoveNextAsync" => {
            let status = number(vm, state, ENUM_STATE)?;
            if status == 2 {
                return Err(managed(
                    "System.NotSupportedException",
                    "a channel MoveNextAsync is already pending",
                )
                .into());
            }
            if status < 0 {
                return Ok(Some(value_task(
                    vm,
                    Some(TypeHandle::builtin(2)),
                    None,
                    Value::I32(0),
                )));
            }
            start(vm, state, Some(TypeHandle::builtin(2))).map(Some)
        }
        "DisposeAsync" => {
            if number(vm, state, ENUM_STATE)? == 2 {
                return Err(managed(
                    "System.NotSupportedException",
                    "cannot dispose a pending channel enumeration",
                )
                .into());
            }
            dispose_links(vm, state)?;
            put(vm, state, ENUM_STATE, Value::I32(-1))?;
            let current = vm.default_value(&element)?;
            put(vm, state, ENUM_CURRENT, current)?;
            Ok(Some(value_task(vm, None, None, Value::Null)))
        }
        _ => Err(unsupported(e)),
    }
}

fn finish(vm: &mut Runtime, state: ObjectRef, result: Value, error: Value) -> VmResult<()> {
    let _result = roots(vm, &result)?;
    let _error = roots(vm, &error)?;
    let task = get(vm, state, TASK)?.as_object()?;
    let canceled = cancellation(vm, &error)?;
    let token = if canceled {
        vm.async_exception_token(error.as_object()?)?
    } else {
        Value::Null
    };
    operations::preflight(vm, &[task])?;
    let enumerate = number(vm, state, CH_KIND)? == ENUMERATE;
    let done = !enumerate || !matches!(error, Value::Null) || result.as_i32()? == 0;
    if done {
        dispose_links(vm, state)?;
        if enumerate {
            let ty = vm.value_type(&Value::Object(state))?;
            let current = vm.default_value(&ty.generic_args[0])?;
            put(vm, state, ENUM_CURRENT, current)?;
        }
    }
    put(vm, state, ENUM_STATE, Value::I32(if done { -1 } else { 1 }))?;
    put(vm, state, TASK, Value::Null)?;
    put(vm, state, LOOP_AWAIT, Value::Null)?;
    put(vm, state, LOOP_AWAIT_TASK, Value::Null)?;
    put(vm, state, LOOP_WORK, Value::Null)?;
    put(vm, state, EXECUTION_CONTEXT, Value::Null)?;
    put(vm, task, CH_KEEPALIVE, Value::Null)?;
    if !enumerate {
        put(vm, state, CH_OWNER, Value::Null)?;
        put(vm, state, CH_VALUE, Value::Null)?;
    }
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
        result,
        error,
    )?;
    Ok(())
}

fn no_more(vm: &mut Runtime, state: ObjectRef) -> VmResult<()> {
    if number(vm, state, CH_KIND)? == ENUMERATE {
        finish(vm, state, Value::I32(0), Value::Null)
    } else {
        let error = closed_error(vm, Value::Null)?;
        finish(vm, state, Value::Null, Value::Object(error))
    }
}

fn run(vm: &mut Runtime, state: ObjectRef) -> VmResult<()> {
    let ty = vm.value_type(&Value::Object(state))?;
    let element = ty.generic_args[0].clone();
    let kind = number(vm, state, CH_KIND)?;
    if let Some(task) = link(vm, state, LOOP_AWAIT_TASK)? {
        if vm.async_status(task)? < SUCCEEDED {
            return Ok(());
        }
        let available = vm
            .async_result(task, false)?
            .ok_or_else(|| invalid("channel wait returned void"))?
            .as_i32()?
            != 0;
        put(vm, state, LOOP_AWAIT_TASK, Value::Null)?;
        put(vm, state, LOOP_AWAIT, Value::Null)?;
        if !available {
            return no_more(vm, state);
        }
        put(vm, state, CH_PHASE, Value::I32(1))?;
    }
    loop {
        charge(vm, 1)?;
        if number(vm, state, CH_PHASE)? == 1 {
            let item = get(vm, state, CH_VALUE)?;
            let cell = get(vm, state, LOOP_CELL)?.as_object()?;
            let byref = ManagedByRef::ArrayElement {
                array: cell,
                index: 0,
            };
            let success = if kind == WRITE {
                invoke(
                    vm,
                    state,
                    "TryWrite",
                    std::slice::from_ref(&element),
                    TypeHandle::builtin(2),
                    &[item],
                )?
            } else {
                let parameter = vm.compound_type(element.clone(), CompoundTypeKind::ByRef)?;
                invoke(
                    vm,
                    state,
                    "TryRead",
                    &[parameter],
                    TypeHandle::builtin(2),
                    &[Value::ByRef(byref.clone())],
                )?
            }
            .ok_or_else(|| invalid("channel Try operation returned void"))?
            .as_i32()?
                != 0;
            if success {
                let value = if kind == WRITE {
                    Value::Null
                } else {
                    vm.read_byref(&byref)?
                };
                if kind == ENUMERATE {
                    put(vm, state, ENUM_CURRENT, value)?;
                    return finish(vm, state, Value::I32(1), Value::Null);
                }
                return finish(vm, state, value, Value::Null);
            }
            put(vm, state, CH_PHASE, Value::I32(0))?;
        }
        let token_type = vm.builtin_type("System.Threading.CancellationToken");
        let returned = generic(
            vm,
            "System.Threading.Tasks.ValueTask`1",
            &[TypeHandle::builtin(2)],
        );
        let token = get(vm, state, CH_TOKEN)?;
        let wait = invoke(
            vm,
            state,
            if kind == WRITE {
                "WaitToWriteAsync"
            } else {
                "WaitToReadAsync"
            },
            &[token_type],
            returned.clone(),
            &[token],
        )?
        .ok_or_else(|| invalid("channel wait returned void"))?;
        put(vm, state, LOOP_AWAIT, wait.clone())?;
        let task = if !matches!(vm.async_get(&wait, SOURCE)?, Value::Null) {
            vm.value_source_as_task(&wait, &returned)?
                .as_object()
                .map(Some)?
        } else {
            match vm.async_get(&wait, TASK)? {
                Value::Null => None,
                task => Some(task.as_object()?),
            }
        };
        if let Some(task) = task {
            if vm.async_status(task)? < SUCCEEDED {
                put(vm, state, LOOP_AWAIT_TASK, Value::Object(task))?;
                let work = get(vm, state, LOOP_WORK)?.as_object()?;
                vm.async_add_waiter(task, work)?;
                return Ok(());
            }
            let available = vm
                .async_result(task, false)?
                .ok_or_else(|| invalid("channel wait returned void"))?
                .as_i32()?
                != 0;
            if !available {
                return no_more(vm, state);
            }
        } else if vm.async_i32(&wait, RESULT, 0)? == 0 {
            return no_more(vm, state);
        }
        put(vm, state, LOOP_AWAIT, Value::Null)?;
        put(vm, state, CH_PHASE, Value::I32(1))?;
    }
}

pub(super) fn resume(vm: &mut Runtime, state: ObjectRef) -> VmResult<()> {
    let _state = vm.heap.root(state)?;
    if number(vm, state, ENUM_STATE)? != 2 {
        return Ok(());
    }
    let outcome = run(vm, state).map_err(|error| vm.normalize_trap(error));
    match outcome {
        Ok(()) => Ok(()),
        Err(Trap::Exception(error)) => {
            let _error = vm.heap.root(error)?;
            finish(vm, state, Value::Null, Value::Object(error))
        }
        Err(error) => Err(error),
    }
}

fn start(vm: &mut Runtime, state: ObjectRef, result: Option<TypeHandle>) -> VmResult<Value> {
    let _state = vm.heap.root(state)?;
    let prior_state = get(vm, state, ENUM_STATE)?;
    let prior_phase = get(vm, state, CH_PHASE)?;
    let task = promise(vm, result.clone(), true)?;
    let _task = vm.heap.root(task)?;
    let context = vm.capture_execution_context()?;
    let work = vm.async_work(
        RESUME_LOOP,
        Value::Object(state),
        Value::Null,
        Value::Object(task),
    )?;
    let _work = vm.heap.root(work)?;
    put(vm, work, EXECUTION_CONTEXT, context.clone())?;
    put(vm, state, TASK, Value::Object(task))?;
    put(vm, task, CH_KEEPALIVE, Value::Object(state))?;
    put(vm, state, LOOP_WORK, Value::Object(work))?;
    put(vm, state, EXECUTION_CONTEXT, context)?;
    put(vm, state, ENUM_STATE, Value::I32(2))?;
    if let Err(error) = resume(vm, state) {
        if let Some(awaited) = link(vm, state, LOOP_AWAIT_TASK)? {
            scheduler::remove_registered_work(vm, &Value::Object(awaited), WAITERS, work)?;
            operations::abandon(vm, awaited)?;
        }
        for key in [
            TASK,
            LOOP_AWAIT,
            LOOP_AWAIT_TASK,
            LOOP_WORK,
            EXECUTION_CONTEXT,
        ] {
            put(vm, state, key, Value::Null)?;
        }
        put(vm, task, CH_KEEPALIVE, Value::Null)?;
        put(vm, state, ENUM_STATE, prior_state)?;
        put(vm, state, CH_PHASE, prior_phase)?;
        return Err(error);
    }
    Ok(value_task(vm, result, Some(task), Value::Null))
}

pub(super) fn base_call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    name: &str,
    element: TypeHandle,
) -> VmResult<Option<Value>> {
    match e.name.as_str() {
        "get_CanPeek" | "get_CanCount" | "TryComplete" => Ok(Some(Value::I32(0))),
        "get_Count" => Err(managed(
            "System.NotSupportedException",
            "Channel Count is not supported",
        )
        .into()),
        "TryPeek" => {
            let output = out_reference(vm, &args[1], &element)?;
            let value = vm.default_value(&element)?;
            vm.write_byref(&output, value)?;
            Ok(Some(Value::I32(0)))
        }
        "get_Completion" => {
            let owner = vm.builtin_type(CHANNEL);
            let key = field(&owner, CH_NEVER);
            let value = if let Some(value) = vm.statics.get(&key) {
                value.clone()
            } else {
                let task = vm.async_new_task(None)?;
                let value = Value::Object(task);
                vm.statics.insert(key, value.clone());
                value
            };
            Ok(Some(value))
        }
        "Complete" => {
            let writer = generic(vm, WRITER, &[element]);
            let exception = vm.builtin_type("System.Exception");
            let result = vm
                .async_interface_call(
                    args[0].clone(),
                    writer,
                    "TryComplete",
                    &[exception],
                    TypeHandle::builtin(2),
                    &[args[1].clone()],
                )?
                .ok_or_else(|| invalid("ChannelWriter.TryComplete returned void"))?;
            if result.as_i32()? == 0 {
                return Err(Trap::Exception(closed_error(vm, Value::Null)?));
            }
            Ok(None)
        }
        "ReadAsync" | "WriteAsync" => {
            let writer = name == WRITER;
            let token = vm.async_token_value(args.last().unwrap())?;
            let result = if writer { None } else { Some(element.clone()) };
            if vm.async_token_cancelled(&token)? {
                return canceled_value(vm, result, token).map(Some);
            }
            let state = new_state(
                vm,
                args[0].clone(),
                element,
                if writer { args[1].clone() } else { Value::Null },
                token,
                false,
                if writer { WRITE } else { READ },
            )?;
            start(vm, state, result).map(Some)
        }
        _ => Err(unsupported(e)),
    }
}
