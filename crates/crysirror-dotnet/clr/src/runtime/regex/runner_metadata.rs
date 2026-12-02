//! Protected Regex metadata is stored under its declaring type, including on
//! guest subclasses. Field signatures are checked before singleton publication.
use super::*;

pub(super) const FACTORY_FIELD: u32 = 0xfbb0_0101;
pub(super) const CAPS: u32 = 0xfbb0_0102;
pub(super) const CAP_NAMES: u32 = 0xfbb0_0103;
pub(super) const CAP_LIST: u32 = 0xfbb0_0104;
pub(super) const CAP_SIZE: u32 = 0xfbb0_0105;
pub(super) const RUNNER_CACHE: u32 = 0xfbb0_0106;

fn declaration(owner: &str, name: &str) -> Option<(u32, &'static str)> {
    if owner == runner::RUNNER {
        return runner::field_declaration(name);
    }
    if owner != REGEX {
        return None;
    }
    Some(match name {
        "InfiniteMatchTimeout" => (INFINITE, "System.TimeSpan"),
        "pattern" => (PATTERN, "System.String"),
        "roptions" => (OPTIONS, OPTIONS_TYPE),
        "internalMatchTimeout" => (TIMEOUT, "System.TimeSpan"),
        "factory" => (FACTORY_FIELD, runner::FACTORY),
        "caps" => (CAPS, "System.Collections.Hashtable"),
        "capnames" => (CAP_NAMES, "System.Collections.Hashtable"),
        "capslist" => (CAP_LIST, "System.String[]"),
        "capsize" => (CAP_SIZE, "System.Int32"),
        _ => return None,
    })
}
pub(super) fn resolve_field(
    vm: &mut Runtime,
    owner: &TypeHandle,
    name: &str,
    assembly: usize,
    signature: &TypeSig,
    method_args: &[TypeHandle],
) -> Result<Option<FieldHandle>> {
    if !owner.is_builtin() || !owner.generic_args.is_empty() {
        return Ok(None);
    }
    let owner_name = vm.base_type_name(owner)?;
    let Some((token, expected)) = declaration(&owner_name, name) else {
        return Ok(None);
    };
    let expected_type = match expected {
        "System.String[]" => vm.compound_type(TypeHandle::builtin(14), CompoundTypeKind::Vector)?,
        "System.Int32[]" => vm.compound_type(TypeHandle::builtin(8), CompoundTypeKind::Vector)?,
        _ => vm.builtin_type(expected),
    };
    let marker = match expected {
        "System.Int32" => matches!(signature, TypeSig::I4),
        "System.String" => matches!(signature, TypeSig::String),
        "System.String[]" => matches!(signature, TypeSig::SzArray(t) if **t == TypeSig::String),
        "System.Int32[]" => matches!(signature, TypeSig::SzArray(t) if **t == TypeSig::I4),
        "System.TimeSpan" | OPTIONS_TYPE => matches!(signature, TypeSig::ValueType(_)),
        _ => matches!(signature, TypeSig::Class(_)),
    };
    if !marker || vm.resolve_sig(assembly, signature, &[], method_args)? != expected_type {
        return Err(Error::MissingField(format!(
            "{owner_name}::{name} has an incompatible signature"
        )));
    }
    let key = field(owner, token);
    if token == INFINITE && !vm.statics.contains_key(&key) {
        // Reserve the static field's zeroed storage for binding/classification.
        // Reading the field, rather than resolving its token, runs the cctor.
        let duration = vm.time_value("System.TimeSpan", 0, 0, 0);
        vm.statics.insert(key.clone(), duration);
    }
    Ok(Some(key))
}
pub(super) fn initialize_fields(
    vm: &mut Runtime,
    receiver: &Value,
    owner: &str,
    entries: &[(u32, Value)],
) -> Result<()> {
    let ty = vm.builtin_type(owner);
    let reference = receiver.as_object()?;
    let mut data = vm.heap.get(reference)?.clone();
    let ObjectData::Instance { fields, .. } = &mut data else {
        return Err(invalid("Regex base constructor receiver"));
    };
    for (key, value) in entries {
        fields.insert(field(&ty, *key), value.clone());
    }
    vm.heap.replace_data(reference, data)
}
pub(super) fn initialize_regex(vm: &mut Runtime, receiver: &Value, ticks: i64) -> Result<()> {
    let duration = vm.time_value("System.TimeSpan", ticks, 0, 0);
    initialize_fields(
        vm,
        receiver,
        REGEX,
        &[
            (PATTERN, Value::Null),
            (OPTIONS, Value::I32(0)),
            (TIMEOUT, duration),
            (FACTORY_FIELD, Value::Null),
            (CAPS, Value::Null),
            (CAP_NAMES, Value::Null),
            (CAP_LIST, Value::Null),
            (CAP_SIZE, Value::I32(0)),
            (RUNNER_CACHE, Value::Null),
        ],
    )
}
/// Constructor-created and guest-created Regex instances expose the same
/// mutable protected metadata. Do not recover this data from a parsed program:
/// mutation of one property must not silently replace the others.
pub(super) fn group_names(vm: &mut Runtime, regex: &Value) -> Result<Vec<Value>> {
    let list = get(vm, regex, CAP_LIST)?;
    if !matches!(list, Value::Null) {
        return vm.array_elements(&list);
    }
    let count = usize::try_from(number(vm, regex, CAP_SIZE)?)
        .map_err(|_| managed("System.OverflowException", "capture size"))?;
    vm.heap.check_array_allocation(count, 1, &Value::Null)?;
    let mut names = Vec::new();
    names
        .try_reserve_exact(count)
        .map_err(|_| managed("System.OutOfMemoryException", "capture names"))?;
    for n in 0..count {
        charge(vm, 1)?;
        names.push(text_str(vm, &n.to_string())?);
    }
    Ok(names)
}
pub(super) fn group_numbers(vm: &mut Runtime, regex: &Value) -> Result<Vec<i32>> {
    let caps = get(vm, regex, CAPS)?;
    if matches!(caps, Value::Null) {
        let count = usize::try_from(number(vm, regex, CAP_SIZE)?)
            .map_err(|_| managed("System.OverflowException", "capture size"))?;
        vm.heap.check_array_allocation(count, 1, &Value::I32(0))?;
        let mut numbers = Vec::new();
        numbers
            .try_reserve_exact(count)
            .map_err(|_| managed("System.OutOfMemoryException", "capture numbers"))?;
        numbers.extend((0..count).map(|n| n as i32));
        return Ok(numbers);
    }
    let entries = runner_tables::entries(vm, &caps)?;
    vm.heap
        .check_array_allocation(entries.len() / 2, 1, &Value::I32(0))?;
    let mut numbers = vec![0; entries.len() / 2];
    for pair in entries.chunks_exact(2) {
        charge(vm, 1)?;
        let index = runner_tables::integer(vm, &pair[1])? as usize;
        let target = numbers
            .get_mut(index)
            .ok_or_else(|| managed("System.IndexOutOfRangeException", "capture map"))?;
        *target = runner_tables::integer(vm, &pair[0])?;
    }
    numbers.sort_unstable();
    Ok(numbers)
}
pub(super) fn groups(vm: &mut Runtime, regex: &Value) -> Result<(Vec<String>, Vec<usize>)> {
    let names = group_names(vm, regex)?
        .iter()
        .map(|v| {
            if matches!(v, Value::Null) {
                Ok(String::new())
            } else {
                vm.string_value(v).map(|s| String::from_utf16_lossy(&s))
            }
        })
        .collect::<Result<Vec<_>>>()?;
    let numbers = group_numbers(vm, regex)?
        .into_iter()
        .map(|n| n as usize)
        .collect();
    Ok((names, numbers))
}
pub(super) fn group_name(vm: &mut Runtime, regex: &Value, mut index: i32) -> VmResult<Value> {
    let names = get(vm, regex, CAP_LIST)?;
    if matches!(names, Value::Null) {
        let name = if (index as u32) < number(vm, regex, CAP_SIZE)? as u32 {
            (index as u32).to_string()
        } else {
            String::new()
        };
        return Ok(text_str(vm, &name)?);
    }
    let caps = get(vm, regex, CAPS)?;
    if !matches!(caps, Value::Null) {
        let key = vm.box_for_type(Value::I32(index), &TypeHandle::builtin(8))?;
        vm.transient_roots.push(key.clone());
        let Some(dense) = runner_tables::lookup_present(vm, &caps, &key)? else {
            return Ok(text_str(vm, "")?);
        };
        index = runner_tables::integer(vm, &dense)?;
    }
    let values = vm.array_elements(&names)?;
    Ok(if (index as u32 as usize) < values.len() {
        values[index as usize].clone()
    } else {
        text_str(vm, "")?
    })
}
pub(super) fn group_number(vm: &mut Runtime, regex: &Value, name: &Value) -> VmResult<i32> {
    let units = string_arg(vm, name, "name")?;
    let names = get(vm, regex, CAP_NAMES)?;
    if !matches!(names, Value::Null) {
        return Ok(match runner_tables::lookup_present(vm, &names, name)? {
            None => -1,
            Some(result) => runner_tables::integer(vm, &result)?,
        });
    }
    let count = number(vm, regex, CAP_SIZE)?;
    let mut number = 0u32;
    if units.is_empty() {
        return Ok(-1);
    }
    for c in units {
        if !(48..=57).contains(&c) {
            return Ok(-1);
        }
        let Some(next) = number
            .checked_mul(10)
            .and_then(|n| n.checked_add(u32::from(c - 48)))
        else {
            return Ok(-1);
        };
        number = next;
    }
    Ok(if count >= 0 && number < count as u32 {
        number as i32
    } else {
        -1
    })
}
/// Materialize the metadata that Regex.Init publishes. A dense, unnamed
/// expression keeps all three mapping objects null; named or sparse captures
/// get distinct mutable managed tables and a stable managed string array.
pub(super) fn initialize_captures(
    vm: &mut Runtime,
    regex: &Value,
    program: &engine::Program,
) -> VmResult<()> {
    let count = program.numbers.len();
    let sparse = program.numbers.iter().enumerate().any(|(i, n)| i != *n);
    let named = program
        .names
        .iter()
        .zip(&program.numbers)
        .any(|(name, n)| *name != n.to_string());
    set(
        vm,
        regex,
        CAP_SIZE,
        Value::I32(i32::try_from(count).map_err(|_| range("capture size"))?),
    )?;
    if sparse {
        let mut entries = Vec::new();
        for (index, n) in program.numbers.iter().enumerate() {
            let key = vm.box_for_type(Value::I32(*n as i32), &TypeHandle::builtin(8))?;
            vm.transient_roots.push(key.clone());
            let value = vm.box_for_type(Value::I32(index as i32), &TypeHandle::builtin(8))?;
            vm.transient_roots.push(value.clone());
            entries.extend([key, value]);
        }
        let table = runner_tables::from_entries(vm, entries)?;
        set(vm, regex, CAPS, table)?;
    }
    if sparse || named {
        let mut names = Vec::new();
        let mut entries = Vec::new();
        for (name, n) in program.names.iter().zip(&program.numbers) {
            let name = text_str(vm, name)?;
            names.push(name.clone());
            let number = vm.box_for_type(Value::I32(*n as i32), &TypeHandle::builtin(8))?;
            vm.transient_roots.push(number.clone());
            entries.extend([name, number]);
        }
        let table = runner_tables::from_entries(vm, entries)?;
        let list = array(vm, TypeHandle::builtin(14), names)?;
        set(vm, regex, CAP_NAMES, table)?;
        set(vm, regex, CAP_LIST, list)?;
    }
    Ok(())
}
pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    p: &[&str],
    r: &str,
) -> Option<VmResult<Option<Value>>> {
    let instance = e.signature.has_this;
    let method = e.name.as_str();
    if method == ".ctor" && instance && p.is_empty() && r == "System.Void" {
        return Some((|| {
            let ticks = defaults::get(vm)?;
            initialize_regex(vm, &args[0], ticks)?;
            Ok(None)
        })());
    }
    if method == ".ctor"
        && instance
        && p == [
            "System.Runtime.Serialization.SerializationInfo",
            "System.Runtime.Serialization.StreamingContext",
        ]
        && r == "System.Void"
    {
        return Some(Err(managed(
            "System.PlatformNotSupportedException",
            "Regex serialization is unavailable in the fixed .NET 8 profile.",
        )
        .into()));
    }
    if method == "ValidateMatchTimeout"
        && !instance
        && p == ["System.TimeSpan"]
        && r == "System.Void"
    {
        return Some(timeout(vm, args.first()).map(|_| None));
    }
    if !instance {
        return None;
    }
    if p.is_empty() {
        let result = match (method, r) {
            ("InitializeReferences", "System.Void") => Ok(None),
            ("UseOptionC", "System.Boolean") => {
                number(vm, &args[0], OPTIONS).map(|n| Some(Value::I32(i32::from(n & 8 != 0))))
            }
            ("UseOptionR", "System.Boolean") => number(vm, &args[0], OPTIONS)
                .map(|n| Some(Value::I32(i32::from(n & engine::RTL != 0)))),
            ("get_Caps", "System.Collections.IDictionary") => get(vm, &args[0], CAPS).map(Some),
            ("get_CapNames", "System.Collections.IDictionary") => {
                get(vm, &args[0], CAP_NAMES).map(Some)
            }
            _ => return None,
        };
        return Some(result.map_err(Into::into));
    }
    if matches!(method, "set_Caps" | "set_CapNames")
        && p == ["System.Collections.IDictionary"]
        && r == "System.Void"
    {
        return Some((|| {
            if matches!(args[1], Value::Null) {
                return Err(null("value").into());
            }
            let table_type = vm.builtin_type(runner_tables::TABLE);
            let table = if vm.assignable(&args[1], &table_type)? {
                args[1].clone()
            } else {
                runner_tables::copy(vm, &args[1])?
            };
            set(
                vm,
                &args[0],
                if method == "set_Caps" {
                    CAPS
                } else {
                    CAP_NAMES
                },
                table,
            )?;
            Ok(None)
        })());
    }
    None
}
