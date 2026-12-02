use super::*;
const PROFILE: u32 = 0xfbc0_0020;
const CACHE: u32 = 0xfbc0_0021;
const ASSEMBLY: &str = "System.Reflection.Assembly";
const RUNTIME_ASSEMBLY: &str = "System.Reflection.RuntimeAssembly";

pub(crate) fn profile_only(vm: &Runtime, value: &Value) -> bool {
    actual(vm, value).as_deref() == Some(RUNTIME_ASSEMBLY)
        && get(vm, value, PROFILE).is_ok_and(|v| !matches!(v, Value::Null))
}

fn from_image(vm: &mut Runtime, image: &Assembly, from_file: bool) -> VmResult<Value> {
    if !image.has_assembly_manifest {
        return Err(managed(
            "System.BadImageFormatException",
            "The file has no assembly manifest.",
        )
        .into());
    }
    let name = text(vm, &image.name)?;
    let ver = version::make(vm, image.version.map(i32::from))?;
    let culture = vm.globalization_named_culture(&image.culture)?;
    vm.transient_roots.push(culture.clone());
    let key = if image.public_key.is_empty() {
        Value::Null
    } else {
        byte_array(vm, &image.public_key)?
    };
    let token = if image.public_key.is_empty() {
        byte_array(vm, &[])?
    } else {
        byte_array(vm, &crate::metadata::public_key_token(&image.public_key))?
    };
    let architecture = if from_file {
        0
    } else {
        match image.pe_machine {
            0x14c => {
                if image.cli_flags & 1 != 0 && image.cli_flags & 2 == 0 {
                    1
                } else {
                    2
                }
            }
            0x200 => 3,
            0x8664 => 4,
            0x1c4 => 5,
            _ => 0,
        }
    };
    new(
        vm,
        ASSEMBLY_NAME,
        &[
            (NAME, name),
            (VER, ver),
            (CULT, culture),
            (KEY, key),
            (TOKEN, token),
            (
                FLAGS,
                Value::I32((image.flags as i32 & !0x70) | (architecture << 4)),
            ),
            (HASH, Value::I32(image.hash_algorithm as i32)),
            (COMPAT, Value::I32(1)),
        ],
    )
    .map_err(Into::into)
}
pub(super) fn from_file(vm: &mut Runtime, path: &Value) -> VmResult<Value> {
    if matches!(path, Value::Null) {
        return Err(argument(
            vm,
            "System.ArgumentNullException",
            Some("assemblyFile"),
        ));
    }
    let units = vm.string_value(path)?;
    if units.is_empty() || units.contains(&0) {
        return Err(argument(vm, "System.ArgumentException", Some("path")));
    }
    crate::platform::require_filesystem()?;
    let path = vm.io_path(path)?;
    let bytes = vm.io_read_file(&path)?;
    work(vm, bytes.len())?;
    let image = Assembly::parse(&bytes).map_err(|_| {
        managed(
            "System.BadImageFormatException",
            "The file is not a valid managed assembly.",
        )
    })?;
    from_image(vm, &image, true)
}
fn profile_identity(vm: &Runtime, ty: &TypeHandle) -> Result<Option<String>> {
    let mut element = ty;
    for _ in 0..128 {
        if let Some((ty, _)) = vm.compound_elements.get(element) {
            element = ty;
            continue;
        }
        if !element.is_builtin() {
            return Ok(None);
        }
        let name = vm.base_type_name(element)?;
        return vm
            .intrinsic_type_assembly_name(&name)
            .map(|v| Some(v.to_owned()))
            .ok_or_else(|| Error::Unsupported(format!("intrinsic assembly identity for {name}")));
    }
    Err(invalid("assembly type nesting exceeds limit"))
}
pub(super) fn profile_object(vm: &mut Runtime, identity: &str) -> Result<Value> {
    // Only the cache key uses an internal synthetic type. The public object
    // has RuntimeAssembly identity and cannot be mistaken for a loaded image.
    let key_type = vm.builtin_type(&format!("UnityClr.ProfileAssemblyCache:{identity}"));
    let cache = field(&key_type, CACHE);
    if let Some(value) = vm.statics.get(&cache) {
        return Ok(value.clone());
    }
    let full = text(vm, identity)?;
    let value = new(vm, RUNTIME_ASSEMBLY, &[(PROFILE, full)])?;
    vm.statics.insert(cache, value.clone());
    Ok(value)
}
fn assembly_name(vm: &mut Runtime, receiver: &Value) -> VmResult<Value> {
    if actual(vm, receiver).as_deref() != Some(RUNTIME_ASSEMBLY) {
        return Err(Error::Unsupported("custom Assembly.GetName implementation".into()).into());
    }
    let profile = get(vm, receiver, PROFILE)?;
    if !matches!(profile, Value::Null) {
        let name = new(vm, ASSEMBLY_NAME, &[])?;
        initialize(vm, &name, &profile)?;
        return Ok(name);
    }
    let id = vm.reflected_resource_assembly(receiver)?;
    let image = vm.assembly(id)?.clone();
    from_image(vm, &image, false)
}
pub(crate) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
) -> Option<VmResult<Option<Value>>> {
    if !e.owner.is_builtin() {
        return None;
    }
    let owner = vm.base_type_name(&e.owner).ok()?;
    let type_assembly = matches!(
        owner.as_str(),
        "System.Type" | "System.RuntimeType" | "System.Reflection.TypeInfo"
    ) && e.name == "get_Assembly";
    let assembly = matches!(owner.as_str(), ASSEMBLY | RUNTIME_ASSEMBLY)
        && matches!(
            e.name.as_str(),
            "GetName" | "get_FullName" | "get_IsDynamic" | "ToString" | "GetAssembly"
        );
    if !type_assembly && !assembly {
        return None;
    }
    let mark = vm.transient_roots.len();
    vm.transient_roots.extend_from_slice(args);
    let result = (|| {
        if !e.owner.generic_args.is_empty() {
            return Err(unsupported(e));
        }
        let (p, r) = shape(vm, e, args)?;
        let p = p.iter().map(String::as_str).collect::<Vec<_>>();
        if type_assembly {
            if !e.signature.has_this || !p.is_empty() || r != ASSEMBLY {
                return Err(unsupported(e));
            }
            let ty = vm.reflected_type(&args[0])?;
            if let Some(identity) = profile_identity(vm, &ty)? {
                return Ok(Some(profile_object(vm, &identity)?));
            }
            let id = vm.assembly_for_reflected_type(&ty)?;
            return Ok(Some(vm.resource_assembly_object(id)?));
        }
        if !e.signature.has_this {
            if e.name != "GetAssembly" || p != ["System.Type"] || r != ASSEMBLY {
                return Err(unsupported(e));
            }
            if matches!(args[0], Value::Null) {
                return Err(argument(vm, "System.ArgumentNullException", Some("type")));
            }
            let ty = vm.reflected_type(&args[0])?;
            if let Some(identity) = profile_identity(vm, &ty)? {
                return Ok(Some(profile_object(vm, &identity)?));
            }
            let id = vm.assembly_for_reflected_type(&ty)?;
            return Ok(Some(vm.resource_assembly_object(id)?));
        }
        if e.name == "GetName" && (p.is_empty() || p == [BOOL]) && r == ASSEMBLY_NAME {
            return assembly_name(vm, &args[0]).map(Some);
        }
        if matches!(e.name.as_str(), "get_FullName" | "ToString") && p.is_empty() && r == STRING {
            let name = assembly_name(vm, &args[0])?;
            vm.transient_roots.push(name.clone());
            return full_name(vm, &name).map(Some);
        }
        if e.name == "get_IsDynamic" && p.is_empty() && r == BOOL {
            if actual(vm, &args[0]).as_deref() != Some(RUNTIME_ASSEMBLY) {
                return Err(unsupported(e));
            }
            return Ok(Some(Value::I32(0)));
        }
        Err(unsupported(e))
    })();
    vm.transient_roots.truncate(mark);
    Some(result)
}
