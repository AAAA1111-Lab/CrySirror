//! The finite sequence reader retains the original segment and position identities.
use super::*;

const SEQUENCE: u32 = 0xfe13_0001;
const COMPLETE: u32 = 0xfe13_0002;
const CANCEL: u32 = 0xfe13_0003;

fn empty(vm: &mut Runtime) -> Result<Value> {
    let ty = sequence_type(vm);
    let key = vm
        .buffer_intrinsic_field(&ty, "Empty")?
        .ok_or_else(|| invalid("sequence Empty is missing"))?;
    Ok(vm.statics[&key].clone())
}
pub(super) fn create(vm: &mut Runtime, sequence: Value) -> Result<Value> {
    let ty = vm.builtin_type(SEQUENCE_READER);
    object(
        vm,
        ty,
        &[
            (SEQUENCE, sequence),
            (COMPLETE, Value::I32(0)),
            (CANCEL, Value::I32(0)),
        ],
    )
}
pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    params: &[TypeHandle],
    returned: &TypeHandle,
) -> VmResult<Option<Value>> {
    if !matches!(
        e.name.as_str(),
        "TryRead" | "ReadAsync" | "AdvanceTo" | "CancelPendingRead" | "Complete"
    ) {
        return base::call(vm, e, args, true, params, returned);
    }
    base::validate(vm, e, args, true, params, returned)?;
    let receiver = &args[0];
    if e.name == "CancelPendingRead" {
        put(vm, receiver, CANCEL, Value::I32(1))?;
        return Ok(None);
    }
    if e.name == "Complete" {
        if number(vm, receiver, COMPLETE)? == 0 {
            let empty = empty(vm)?;
            put(vm, receiver, COMPLETE, Value::I32(1))?;
            put(vm, receiver, SEQUENCE, empty)?;
        }
        return Ok(None);
    }
    if number(vm, receiver, COMPLETE)? != 0 {
        return Err(invalid_operation(
            "Reading is not allowed after reader was completed.",
        ));
    }
    let sequence = get(vm, receiver, SEQUENCE)?;
    if e.name == "AdvanceTo" {
        let (_, end, _) = vm.sequence_bounds(&sequence)?;
        let consumed = vm.deref(&args[1])?;
        let remainder = if consumed == end {
            empty(vm)?
        } else {
            vm.sequence_slice_positions(&sequence, consumed, end, &TypeHandle::builtin(5))?
        };
        put(vm, receiver, SEQUENCE, remainder)?;
        return Ok(None);
    }
    let canceled = number(vm, receiver, CANCEL)? != 0;
    let available = canceled || vm.sequence_length(&sequence)? > 0;
    put(vm, receiver, CANCEL, Value::I32(0))?;
    let ty = vm.builtin_type(READ_RESULT);
    if e.name == "TryRead" {
        let result = if available {
            read_result(vm, sequence, canceled, true)
        } else {
            vm.default_value(&ty)?
        };
        write_value(vm, &args[1], result)?;
        return Ok(Some(Value::I32(i32::from(available))));
    }
    let sequence = if available { sequence } else { empty(vm)? };
    let result = read_result(vm, sequence, canceled, true);
    Ok(Some(value_task(vm, ty, result)))
}
