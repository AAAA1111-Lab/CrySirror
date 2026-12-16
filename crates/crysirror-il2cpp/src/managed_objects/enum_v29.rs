// SPDX-License-Identifier: MPL-2.0
//! The verified v29 System.Enum separator initializer. A typed Char[] is a
//! real CLR array with 16-bit code units, not an Object[] or a managed string.
use super::*;
use crate::{RuntimeMetadata, burst_delegate::executable, code::Architecture};

const ENTRY: u32 = 0x26d5640;
const TOKEN: u32 = 0x06000e9d;
const ARRAY_SLOT: u32 = 0x418fff8;
const ENUM_SLOT: u32 = 0x41b0c80;

impl ManagedObjects {
    pub(crate) fn link_v29_enum_cctor(
        &mut self,
        vm: &mut ImageRuntime,
        types: &RegisteredTypes,
        metadata: &RuntimeMetadata,
        image: &str,
        token: u32,
        rva: u32,
    ) -> Result<Option<MethodHandle>> {
        if types.arch != Architecture::Amd64
            || types.metadata.version() != 29
            || image.trim_end_matches(".dll") != "mscorlib"
            || token != TOKEN
            || rva != ENTRY
        {
            return Ok(None);
        }
        let owner = types.metadata.named_type("mscorlib", "System", "Enum")?;
        let element = types
            .metadata
            .by_value_type_index("mscorlib", "System", "Char")?
            .1;
        let value = UsageIdentity::VectorClass { element };
        let layout = types.class_layout(owner)?;
        let field = layout.static_field_at(0)?;
        ensure!(
            field.name == "enumSeperatorCharArray"
                && field.token == 0x04000629
                && field.width == Some(8)
                && types.class_identity(field.type_index)? == value
                && layout.cctor.is_some_and(|c| c.token == token)
                && RuntimeMetadata::describe(types, ARRAY_SLOT)? == value
                && RuntimeMetadata::describe(types, ENUM_SLOT)?
                    == (UsageIdentity::Class { type_def: owner }),
            "unrecognized original System.Enum delimiter field"
        );
        let body = executable(&types.pe, rva, 0xc2)?;
        let hash = body.iter().fold(0xcbf29ce484222325u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
        ensure!(
            hash == 0xa71fa472b22ef27d && body[0x4f..0x51] == [0x2c, 0],
            "changed original System.Enum separator construction"
        );
        // The original has the usual object allocation and bounds checks.
        // Allocation errors propagate; a successful length-one CLR array has a
        // valid element zero, and publication follows, not precedes, the write.
        let publish = self.link_ref_field(vm, types, owner, 0, true, true)?;
        let bases = Arc::new(nominal_types(
            types,
            types
                .metadata
                .by_value_type_index("mscorlib", "System", "Array")?
                .1,
        )?);
        let known = metadata.clone();
        let identities = [
            (ARRAY_SLOT, value),
            (ENUM_SLOT, UsageIdentity::Class { type_def: owner }),
        ];
        let registration = types.registration_id.clone();
        let store = self.store.clone();
        let callback = vm.shared_runtime().lock()?.define_scalar_callback(
            0,
            false,
            Arc::new(move |rt, _| {
                for (slot, identity) in &identities {
                    known
                        .publish(&registration, *slot, identity)
                        .map_err(|e| clr::Error::Host(format!("{e:#}")))?;
                }
                let id = allocate_scalar_vector(
                    rt,
                    &store,
                    element,
                    TypeHandle::builtin(3),
                    &[u32::from(b',')],
                    &bases,
                )?;
                rt.invoke_preserving_exception(publish.clone(), &[Value::I32(id)])?;
                Ok(None)
            }),
        )?;
        Ok(Some(callback))
    }
}

fn allocate_scalar_vector(
    runtime: &mut Runtime,
    store: &Mutex<Store>,
    element: u32,
    element_type: TypeHandle,
    values: &[u32],
    bases: &Arc<HashSet<UsageIdentity>>,
) -> clr::Result<i32> {
    let mut state = lock(store)?;
    let length = values.len();
    let charge = length
        .checked_mul(std::mem::size_of::<Value>())
        .and_then(|size| size.checked_add(std::mem::size_of::<Vector>() + 64))
        .ok_or_else(|| limit("scalar vector size overflow"))?;
    if state.heap_id != Some(runtime.heap.id()) {
        return Err(clr::Error::Host(
            "foreign IL2CPP scalar vector domain".into(),
        ));
    }
    if state.tickets.len() + state.pending >= MAX_OBJECTS
        || charge > MAX_TOTAL.saturating_sub(state.bytes)
    {
        return Err(limit("IL2CPP scalar vector budget exhausted"));
    }
    state.vectors.try_reserve(1).map_err(limit)?;
    state.tickets.try_reserve(1).map_err(limit)?;
    runtime
        .heap
        .check_array_allocation_for_type(&element_type, length, 1, &Value::I32(0))?;
    let mut elements = Vec::new();
    elements.try_reserve_exact(length).map_err(limit)?;
    elements.extend(values.iter().map(|&word| Value::I32(word as i32)));
    let array = runtime.heap.allocate(ObjectData::Array {
        element_type,
        lengths: vec![length],
        lower_bounds: vec![0],
        elements: elements.into(),
    })?;
    let root = runtime.root(array)?;
    let ticket = Ticket::issue(array)?;
    let id = ticket.0;
    state.tickets.insert(array, id);
    state.vectors.insert(
        id,
        Vector {
            element: Some(element),
            root,
            _ticket: ticket,
            length,
            array_bases: bases.clone(),
            element_types: Arc::new(HashSet::new()),
            target: None,
        },
    );
    state.bytes += charge;
    Ok(id)
}

const DISPATCHER_GET_VALUES_SITE: u32 = 0x22eca56;

/// Win64 registered LitMotion call only. The real reflection wrapper checks
/// virtual IsEnum, then consumes cached UInt64 literals in sequence, creates a
/// fresh array of the subject type, and boxes then sets each array element.
/// Use the native nominal element identity in our vector overlay with a
/// private I32 backing, never a fabricated CLR enum or an Object[] value.
impl ManagedObjects {
    pub(crate) fn link_v29_dispatcher_enum_values(
        &mut self,
        vm: &mut ImageRuntime,
        types: &RegisteredTypes,
        site: u32,
        receiver: u32,
        slot: usize,
    ) -> Result<Option<(MethodHandle, u32)>> {
        use crate::burst_delegate::helper_target;
        let m = &types.metadata;
        if m.version() != 29
            || types.arch != Architecture::Amd64
            || site != DISPATCHER_GET_VALUES_SITE
            || slot != 119
        {
            return Ok(None);
        }
        if receiver != m.named_type("mscorlib", "System", "RuntimeType")? {
            return Ok(None);
        }
        let r = types.method_definition(m.virtual_method(receiver, slot)?)?;
        let array = m.by_value_type_index("mscorlib", "System", "Array")?.1;
        ensure!(
            r.owner == receiver
                && r.image == "mscorlib.dll"
                && r.name == "GetEnumValues"
                && r.token == 0x06000f0b
                && r.parameters.is_empty()
                && r.flags & 0x450 == 0x40
                && r.method_arity == 0
                && r.class_arity == 0
                && r.return_type == array,
            "unexpected original RuntimeType.GetEnumValues slot"
        );
        let pe = &types.pe;
        let module = crate::code::module_table(pe, types.arch, r.image)?;
        let (entry, _) = crate::code::method_body(pe, module, r.image, r.token)?;
        let hash = |rva, size| -> Result<u64> {
            Ok(executable(pe, rva, size)?
                .iter()
                .fold(0xcbf29ce484222325u64, |h, &b| {
                    (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
                }))
        };
        ensure!(
            entry == 0x26dd5b0
                && hash(entry, 0x1c3)? == 0xfbd9c89255beadeb
                && hash(site, 22)? == 0x03b7f64e811dc448
                && hash(0x26cef60, 0x2c3)? == 0xffd72a9677310a37,
            "changed original RuntimeType enum value construction"
        );
        let entry_owner = m.named_type("LitMotion", "LitMotion", "MotionDispatcher")?;
        let element =
            m.definition_byval(m.named_type("LitMotion", "LitMotion", "PlayerLoopTiming")?)?;
        let type_slot = helper_target(pe, 0x22ec9e0, &[0x48, 0x8b, 0x1d])?;
        let array_slot = helper_target(pe, 0x22eca6c, &[0x48, 0x8b, 0x3d])?;
        let vector = UsageIdentity::VectorClass { element };
        let publish = types
            .class_layout(entry_owner)?
            .static_field_at(0x98)?
            .clone();
        ensure!(
            m.definition_byval(entry_owner)? != element
                && publish.width == Some(8)
                && types.class_identity(publish.type_index)? == vector
                && RuntimeMetadata::describe(types, type_slot)?
                    == (UsageIdentity::Type {
                        type_index: element
                    })
                && RuntimeMetadata::describe(types, array_slot)? == vector,
            "RuntimeType enum vector is not the registered LitMotion timing type"
        );
        let rows = integer_enum_values(types, element)?;
        ensure!(
            !rows.is_empty() && rows.windows(2).all(|w| w[0].1 <= w[1].1),
            "unsupported v29 enum cached value order"
        );
        let values: Vec<_> = rows.into_iter().map(|(_, value)| value).collect();
        let bases = Arc::new(nominal_types(types, array)?);
        let store = self.store.clone();
        let runtime = vm.shared_runtime();
        let mut rt = runtime.lock()?;
        self.bind_domain(rt.heap.id(), types)?;
        let method = rt.define_scalar_callback(
            1,
            true,
            Arc::new(move |rt, args| {
                let object = args[0].as_i32()?;
                if object == 0 {
                    return Err(vector_error(
                        "NullReferenceException",
                        "null RuntimeType receiver",
                    ));
                }
                {
                    let state = lock(&store)?;
                    if state.heap_id != Some(rt.heap.id())
                        || state.reflection_types.get(&element) != Some(&object)
                        || !state
                            .instances
                            .get(&object)
                            .is_some_and(|obj| obj.shape.owner == receiver)
                    {
                        return Err(clr::Error::Unsupported(
                            "unverified v29 enum reflection receiver".into(),
                        ));
                    }
                }
                let id = allocate_scalar_vector(
                    rt,
                    &store,
                    element,
                    TypeHandle::builtin(8),
                    &values,
                    &bases,
                )?;
                Ok(Some(Value::I32(id)))
            }),
        )?;
        Ok(Some((method, element)))
    }
}

/// Native object-isinst hits the first same-Il2CppClass comparison for
/// exact typed vectors. It returns the input reference unchanged (null
/// also remains null), without class initialization or transitions.
pub(crate) fn v29_dispatcher_exact_enum_cast(
    types: &RegisteredTypes,
    site: u32,
    target: u64,
    class_slot: u32,
    element: u32,
) -> Result<bool> {
    use crate::burst_delegate::helper_target;
    let m = &types.metadata;
    if m.version() != 29
        || types.arch != Architecture::Amd64
        || !matches!(site, 0x22eca98 | 0x22ecac8)
    {
        return Ok(false);
    }
    let pe = &types.pe;
    let timing =
        m.definition_byval(m.named_type("LitMotion", "LitMotion", "PlayerLoopTiming")?)?;
    if element != timing || target.checked_sub(pe.image_base()) != Some(0x312100) {
        return Ok(false);
    }
    let load = if site == 0x22eca98 {
        0x22eca6c
    } else {
        0x22ecabe
    };
    ensure!(
        class_slot == helper_target(pe, load, &[0x48, 0x8b, 0x3d])?
            && RuntimeMetadata::describe(types, class_slot)?
                == (UsageIdentity::VectorClass { element })
            && helper_target(pe, site, &[0xe8])? == 0x312100,
        "v29 exact enum cast ABI no longer matches its registered operand"
    );
    let hash = |rva, size| -> Result<u64> {
        Ok(executable(pe, rva, size)?
            .iter()
            .fold(0xcbf29ce484222325u64, |h, &b| {
                (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
            }))
    };
    ensure!(
        hash(0x312100, 0xb1)? == 0xd07b2e71e6f44f8b && hash(0x3ac220, 0xca)? == 0x8237fcac606b159b,
        "v29 exact enum assignability method changed"
    );
    Ok(true)
}

#[cfg(test)]
#[test]
#[ignore = "requires original SAMABAKE_ROOT"]
fn installed_system_enum_publishes_original_utf16_separator_vector() -> Result<()> {
    let root =
        std::path::PathBuf::from(std::env::var_os("SAMABAKE_ROOT").context("SAMABAKE_ROOT")?);
    let image = std::fs::read(root.join("GameAssembly.dll"))?;
    let mut data =
        std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
    let directory =
        crate::metadata::player_directory::read(&mut data, &image)?.context("v29 metadata")?;
    let m = directory.metadata(&data)?;
    let types = RegisteredTypes::parse(&m, &image)?;
    let owner = m.named_type("mscorlib", "System", "Enum")?;
    let element = m.by_value_type_index("mscorlib", "System", "Char")?.1;
    let mut objects = ManagedObjects::default();
    let mut vm = ImageRuntime::new(Default::default());
    let state = RuntimeMetadata::default();
    assert!(objects.static_reference(owner, 0x04000629)?.is_none());
    let call = objects
        .link_v29_enum_cctor(&mut vm, &types, &state, "mscorlib.dll", TOKEN, ENTRY)?
        .context("original Enum initializer")?;
    assert!(
        objects
            .link_v29_enum_cctor(&mut vm, &types, &state, "mscorlib", TOKEN, ENTRY + 1)?
            .is_none()
    );
    vm.invoke(call, &[])?;
    let id = objects
        .static_reference(owner, 0x04000629)?
        .context("missing original separator")?;
    let shared = vm.shared_runtime();
    shared.lock()?.collect_garbage()?;
    let guard = lock(&objects.store)?;
    let array = guard.vectors.get(&id).context("missing typed array")?;
    assert_eq!((array.element, array.length), (Some(element), 1));
    assert!(array.target.is_none());
    let rt = shared.lock()?;
    let ObjectData::Array {
        element_type,
        elements,
        ..
    } = rt.heap.get(array.root.object())?
    else {
        bail!("original separator is not a CLR array");
    };
    assert_eq!(*element_type, TypeHandle::builtin(3));
    assert_eq!(elements.get(0), Some(Value::I32(44)));
    assert!(state.resolved_slot(ARRAY_SLOT).is_some() && state.resolved_slot(ENUM_SLOT).is_some());
    Ok(())
}

/// Exact signed default representation of the installed v29 enum reader. The
/// host rejects invalid markers and truncated values before reading past data.
fn compressed_enum_word(bytes: &[u8]) -> Result<u32> {
    let lead = *bytes.first().context("truncated enum constant")?;
    let read = |n: usize| {
        bytes
            .get(1..1 + n)
            .context("truncated enum constant payload")
    };
    Ok(match lead {
        0..=0x7f => u32::from(lead),
        0x80..=0xbf => u32::from(lead & 0x3f) << 8 | u32::from(read(1)?[0]),
        0xc0..=0xdf => {
            let tail = read(3)?;
            u32::from_be_bytes([lead & 0x1f, tail[0], tail[1], tail[2]])
        }
        0xf0 => u32::from_le_bytes(read(4)?.try_into()?),
        0xfe => u32::MAX - 1,
        0xff => u32::MAX,
        _ => bail!("invalid v29 enum constant marker {lead:#x}"),
    })
}

/// Retrieve declared integer enum values from original metadata, not from the
/// visible names or a known asset's list. Sorting/array boxing are callers'
/// responsibilities, and duplicate literals keep distinct identities.
fn integer_enum_values<'a>(
    types: &RegisteredTypes<'a, '_>,
    index: u32,
) -> Result<Vec<(&'a str, u32)>> {
    let primitive = types
        .win64_v29_scalar_enum_argument(index)?
        .context("expected supported v29 scalar enum")?;
    let owner = types.class_definition(index)?;
    let (_, _, _, rows) = types.metadata.layout_owner(owner)?;
    ensure!(rows.len() <= 32_768, "enum constant count limit");
    let mut values = Vec::new();
    values.try_reserve_exact(rows.len())?;
    for row in rows {
        let (name, entry, _) = types.metadata.layout_field(row)?;
        let (type_owner, flags) = crate::types::type_row(&types.pe, types.table, entry)?;
        if flags & 0x40 == 0 {
            continue;
        }
        ensure!(
            flags & 0x50 == 0x50 && type_owner == u64::from(owner) && flags >> 16 == 0x8011,
            "invalid v29 enum literal declaration"
        );
        let (stored, bytes) = types
            .metadata
            .field_default(row)?
            .context("missing enum literal default")?;
        ensure!(
            types.primitive(stored)? == primitive,
            "v29 enum default type does not match underlying type"
        );
        let raw = compressed_enum_word(bytes)?;
        let value = if primitive == crate::types::Primitive::I32 {
            (raw >> 1) ^ 0u32.wrapping_sub(raw & 1)
        } else {
            raw
        };
        values.push((name, value));
    }
    Ok(values)
}

#[cfg(test)]
#[test]
fn v29_enum_compressed_constants_are_bounded_and_preserve_full_bits() -> Result<()> {
    for (bytes, expected) in [
        (&[0x00][..], 0),
        (&[0x7f], 0x7f),
        (&[0x80, 0x80], 0x80),
        (&[0xbf, 0xff], 0x3fff),
        (&[0xc0, 0x00, 0x40, 0x00], 0x4000),
        (&[0xdf, 0xff, 0xff, 0xff], 0x1fff_ffff),
        (&[0xf0, 0x00, 0x00, 0x00, 0x20], 0x2000_0000),
        (&[0xfe], u32::MAX - 1),
        (&[0xff], u32::MAX),
        (&[0xf0, 0x90, 0xfe, 0xba, 0xdc], 0xdcba_fe90),
    ] {
        assert_eq!(compressed_enum_word(bytes)?, expected);
    }
    for bytes in [
        &[][..],
        &[0x80],
        &[0xc0, 0],
        &[0xf0, 0, 0, 0],
        &[0xe0],
        &[0xf1],
    ] {
        assert!(compressed_enum_word(bytes).is_err());
    }
    Ok(())
}

#[cfg(test)]
#[test]
#[ignore = "requires original SAMABAKE_ROOT"]
fn installed_enum_literals_are_decoded_from_original_metadata_values() -> Result<()> {
    let root =
        std::path::PathBuf::from(std::env::var_os("SAMABAKE_ROOT").context("SAMABAKE_ROOT")?);
    let image = std::fs::read(root.join("GameAssembly.dll"))?;
    let mut data =
        std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
    let directory =
        crate::metadata::player_directory::read(&mut data, &image)?.context("v29 metadata")?;
    let m = directory.metadata(&data)?;
    let types = RegisteredTypes::parse(&m, &image)?;
    let index =
        m.definition_byval(m.named_type("LitMotion", "LitMotion", "PlayerLoopTiming")?)?;
    assert_eq!(
        integer_enum_values(&types, index)?,
        [
            ("Initialization", 0),
            ("EarlyUpdate", 1),
            ("FixedUpdate", 2),
            ("PreUpdate", 3),
            ("Update", 4),
            ("PreLateUpdate", 5),
            ("PostLateUpdate", 6),
            ("TimeUpdate", 7),
        ]
    );
    let not_enum = m.definition_byval(m.named_type("LitMotion", "LitMotion", "MotionHandle")?)?;
    assert!(integer_enum_values(&types, not_enum).is_err());
    // Only an in-memory copy is changed. A changed original enum value must
    // actually come from the default blob, not an inferred ordinal or list.
    let mut modified = data.clone();
    let at = 0x6bc0b4 + 230315;
    assert_eq!(modified[at], 0);
    modified[at] = 0x24; // signed zig-zag 18
    let altered = directory.metadata(&modified)?;
    let altered = RegisteredTypes::parse(&altered, &image)?;
    assert_eq!(
        integer_enum_values(&altered, index)?[..2],
        [("Initialization", 18), ("EarlyUpdate", 1)]
    );
    Ok(())
}

#[cfg(test)]
#[test]
#[ignore = "requires original SAMABAKE_ROOT"]
fn installed_v29_reflection_creates_fresh_original_nominal_timing_vectors() -> Result<()> {
    let root =
        std::path::PathBuf::from(std::env::var_os("SAMABAKE_ROOT").context("SAMABAKE_ROOT")?);
    let image = std::fs::read(root.join("GameAssembly.dll"))?;
    let mut data =
        std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
    let directory =
        crate::metadata::player_directory::read(&mut data, &image)?.context("v29 metadata")?;
    let m = directory.metadata(&data)?;
    let types = RegisteredTypes::parse(&m, &image)?;
    let element =
        m.definition_byval(m.named_type("LitMotion", "LitMotion", "PlayerLoopTiming")?)?;
    let wrong = m.definition_byval(m.named_type("LitMotion", "LitMotion", "MotionHandle")?)?;
    let receiver = m.named_type("mscorlib", "System", "RuntimeType")?;
    let mut objects = ManagedObjects::default();
    let mut vm = ImageRuntime::new(Default::default());
    let guard = vm
        .shared_runtime()
        .lock()?
        .define_scalar_action(|| Ok(()))?;
    let good_type = objects.object_get_type(&mut vm, &types, guard.clone(), Some(element))?;
    let wrong_type = objects.object_get_type(&mut vm, &types, guard, Some(wrong))?;
    let good_type = vm
        .invoke(good_type, &[])?
        .context("missing timing RuntimeType")?;
    let wrong_type = vm
        .invoke(wrong_type, &[])?
        .context("missing other RuntimeType")?;
    assert!(
        objects
            .link_v29_dispatcher_enum_values(
                &mut vm,
                &types,
                DISPATCHER_GET_VALUES_SITE + 1,
                receiver,
                119
            )?
            .is_none()
    );
    assert!(
        objects
            .link_v29_dispatcher_enum_values(
                &mut vm,
                &types,
                DISPATCHER_GET_VALUES_SITE,
                receiver,
                118
            )?
            .is_none()
    );
    let (get, actual_element) = objects
        .link_v29_dispatcher_enum_values(
            &mut vm,
            &types,
            DISPATCHER_GET_VALUES_SITE,
            receiver,
            119,
        )?
        .context("original v29 enum reflection virtual call")?;
    assert_eq!(actual_element, element);
    let cast = types.pe.image_base() + 0x312100;
    for site in [0x22eca98, 0x22ecac8] {
        assert!(v29_dispatcher_exact_enum_cast(
            &types, site, cast, 0x413fcc0, element
        )?);
        assert!(!v29_dispatcher_exact_enum_cast(
            &types, site, cast, 0x413fcc0, wrong
        )?);
        assert!(v29_dispatcher_exact_enum_cast(&types, site, cast, 0x413fcc4, element).is_err());
    }
    assert!(!v29_dispatcher_exact_enum_cast(
        &types, 0x22eca99, cast, 0x413fcc0, element
    )?);

    assert!(vm.invoke(get.clone(), &[Value::I32(0)]).is_err());
    assert!(vm.invoke(get.clone(), &[wrong_type]).is_err());
    let first = vm
        .invoke(get.clone(), &[good_type.clone()])?
        .context("first vector")?
        .as_i32()?;
    let second = vm
        .invoke(get, &[good_type])?
        .context("second vector")?
        .as_i32()?;
    assert_ne!(first, second);
    let shared = vm.shared_runtime();
    shared.lock()?.collect_garbage()?;
    let store = lock(&objects.store)?;
    let runtime = shared.lock()?;
    for id in [first, second] {
        let v = &store.vectors[&id];
        assert_eq!((v.element, v.length), (Some(element), 8));
        assert!(v.target.is_none());
        let ObjectData::Array {
            element_type,
            elements,
            ..
        } = runtime.heap.get(v.root.object())?
        else {
            bail!("invalid enum vector")
        };
        assert_eq!(*element_type, TypeHandle::builtin(8));
        assert_eq!(
            elements.iter().collect::<Vec<_>>(),
            (0..8).map(Value::I32).collect::<Vec<_>>()
        );
    }
    Ok(())
}
