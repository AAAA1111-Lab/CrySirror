//! User-derived SymmetricAlgorithm one-shot cores remain real protected virtual
//! calls. Span aliases and the caller's out reference cross the bridge intact.
use super::*;

pub(super) fn block_size(vm: &mut Runtime, receiver: &Value) -> VmResult<i32> {
    let ty = vm.value_type(receiver)?;
    if ty.is_builtin() {
        return number(vm, receiver, S_BLOCK_SIZE).map_err(Into::into);
    }
    virtual_call(vm, receiver, SYM, "get_BlockSize", vec![], TypeSig::I4, &[])?
        .ok_or_else(|| invalid("SymmetricAlgorithm.BlockSize returned void"))?
        .as_i32()
        .map_err(Into::into)
}
fn as_span(vm: &mut Runtime, value: &Value, array_input: bool, parameter: &str) -> VmResult<Value> {
    if !array_input {
        vm.span_validate(value)?;
        return Ok(value.clone());
    }
    if matches!(value, Value::Null) {
        return Err(argument(vm, "System.ArgumentNullException", parameter));
    }
    let mut ty = vm.builtin_type("System.ReadOnlySpan`1");
    ty.generic_args.push(TypeHandle::builtin(5));
    Ok(vm.span_from_array(&ty, value.clone(), 0, None)?)
}
fn writable(vm: &mut Runtime, array: Value, count: i32) -> Result<Value> {
    let mut ty = vm.builtin_type("System.Span`1");
    ty.generic_args.push(TypeHandle::builtin(5));
    vm.span_from_array(&ty, array, 0, Some(count))
}
fn core_name(encrypt: bool, mode: i32) -> &'static str {
    match (encrypt, mode) {
        (true, 2) => "TryEncryptEcbCore",
        (false, 2) => "TryDecryptEcbCore",
        (true, 1) => "TryEncryptCbcCore",
        (false, 1) => "TryDecryptCbcCore",
        (true, _) => "TryEncryptCfbCore",
        (false, _) => "TryDecryptCfbCore",
    }
}
pub(super) fn is_core(name: &str) -> bool {
    matches!(
        name,
        "TryEncryptEcbCore"
            | "TryDecryptEcbCore"
            | "TryEncryptCbcCore"
            | "TryDecryptCbcCore"
            | "TryEncryptCfbCore"
            | "TryDecryptCfbCore"
    )
}
pub(super) fn base_core(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    p: &[String],
    ret: &str,
    family: &str,
) -> VmResult<Option<Value>> {
    let ecb = e.name.ends_with("EcbCore");
    let cfb = e.name.ends_with("CfbCore");
    let mut expected = vec![READ_SPAN];
    if !ecb {
        expected.push(READ_SPAN);
    }
    expected.extend([SPAN, PAD_TYPE]);
    if cfb {
        expected.push(INT);
    }
    expected.push("System.Int32&");
    if ret != BOOL || p.iter().map(String::as_str).collect::<Vec<_>>() != expected {
        return Err(unsupported(e));
    }
    if family != IMPL {
        return Err(managed(
            "System.NotSupportedException",
            "Derived class must override the one-shot core.",
        )
        .into());
    }
    // The built-in AesImplementation supplies these cores too. Public Try
    // overloads differ only in the placement of bytesWritten for CBC/CFB.
    let mut bridge = e.clone();
    bridge.name = e.name.strip_suffix("Core").unwrap().into();
    let mut values = args.to_vec();
    let mut parameters = p.to_vec();
    if !ecb {
        let value = values.pop().unwrap();
        values.insert(4, value);
        let parameter = parameters.pop().unwrap();
        parameters.insert(3, parameter);
    }
    super::one_shot(vm, &bridge, &values, &parameters, ret)
}
#[allow(clippy::too_many_arguments)]
pub(super) fn one_shot(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    p: &[String],
    ret: &str,
    mode: i32,
    encrypt: bool,
    trying: bool,
    output_index: usize,
    pad_index: usize,
    outref: Option<usize>,
) -> VmResult<Option<Value>> {
    let array_result = ret == BYTE_ARRAY;
    let array_input = p[0] == BYTE_ARRAY;
    let source = as_span(
        vm,
        &args[1],
        array_input,
        if encrypt { "plaintext" } else { "ciphertext" },
    )?;
    let _source = vm.span_root(&source)?;
    let iv = if mode != 2 {
        as_span(vm, &args[2], array_input, "iv")?
    } else {
        Value::Null
    };
    let _iv = if mode != 2 { vm.span_root(&iv)? } else { None };
    let padding = args[pad_index + 1].as_i32()?;
    pad_check(vm, padding)?;
    if mode != 2 && vm.span_parts(&iv)?.3 != block_size(vm, &args[0])? >> 3 {
        return Err(argument(vm, "System.ArgumentException", "iv"));
    }
    let feedback = if mode == 4 {
        args[pad_index + 2].as_i32()?
    } else {
        8
    };
    if mode == 4 {
        let block = if feedback >= 8 && feedback % 8 == 0 {
            block_size(vm, &args[0])?
        } else {
            0
        };
        feedback_check(vm, feedback, block)?;
    }
    let source_len = vm.span_parts(&source)?.3;
    let mut backing = Value::Null;
    let output_len;
    let destination = if array_result {
        output_len = if encrypt {
            let size = if mode == 4 {
                feedback
            } else {
                block_size(vm, &args[0])?
            };
            lengths(vm, source_len, padding, size, mode == 4)?
        } else {
            source_len
        };
        let capacity = if mode == 1 && !encrypt && output_len > 0 && output_len <= 1 << 30 {
            (output_len as usize).max(16).next_power_of_two()
        } else {
            output_len as usize
        };
        backing = crypto_stream::zero(vm, capacity)?;
        writable(vm, backing.clone(), output_len)?
    } else {
        output_len = capacity(vm, &args[output_index + 1])?
            .try_into()
            .map_err(|_| Error::ResourceLimit("SymmetricAlgorithm destination size".into()))?;
        args[output_index + 1].clone()
    };
    let _destination = vm.span_root(&destination)?;
    let temporary;
    let out = if let Some(index) = outref {
        temporary = None;
        args[index + 1].clone()
    } else {
        let object = vm.heap.allocate(ObjectData::Boxed {
            ty: TypeHandle::builtin(8),
            value: Value::I32(0),
        })?;
        temporary = Some(vm.heap.root(object)?);
        Value::ByRef(ManagedByRef::Boxed(object))
    };
    let Value::ByRef(out_address) = &out else {
        return Err(invalid("SymmetricAlgorithm bytesWritten requires byref").into());
    };
    let mut parameters = vec![vm.value_type(&source)?];
    let mut values = vec![source];
    if mode != 2 {
        parameters.push(vm.value_type(&iv)?);
        values.push(iv);
    }
    parameters.push(vm.value_type(&destination)?);
    values.push(destination);
    parameters.push(vm.builtin_type(PAD_TYPE));
    values.push(Value::I32(padding));
    if mode == 4 {
        parameters.push(TypeHandle::builtin(8));
        values.push(Value::I32(feedback));
    }
    parameters.push(vm.compound_type(TypeHandle::builtin(8), CompoundTypeKind::ByRef)?);
    values.push(out.clone());
    let returned = virtual_typed_call(
        vm,
        &args[0],
        SYM,
        core_name(encrypt, mode),
        parameters,
        TypeHandle::builtin(2),
        &values,
    )?
    .ok_or_else(|| invalid("SymmetricAlgorithm one-shot core returned void"))?;
    let success = returned.as_i32()? != 0;
    let written = vm.read_byref(out_address)?.as_i32()?;
    drop(temporary);
    if trying {
        return Ok(Some(Value::I32(i32::from(success))));
    }
    if !array_result {
        if !success {
            return Err(argument(vm, "System.ArgumentException", "destination"));
        }
        return Ok(Some(Value::I32(written)));
    }
    if !success
        || if encrypt {
            written != output_len
        } else {
            written < 0 || written > output_len
        }
    {
        return Err(crypto_error(
            "The derived implementation returned an invalid output length.",
        ));
    }
    if encrypt || mode != 1 && written == output_len {
        return Ok(Some(backing));
    }
    let data = vm.io_bytes(&backing)?;
    let result = bytes(vm, &data[..written as usize])?;
    if mode == 1 && !encrypt {
        work(vm, written as usize)?;
        for offset in (0..written as usize).step_by(256) {
            vm.io_write_array(
                backing.as_object()?,
                offset,
                &[0; 256][..(written as usize - offset).min(256)],
            )?;
        }
    }
    let _ = e;
    Ok(Some(result))
}
