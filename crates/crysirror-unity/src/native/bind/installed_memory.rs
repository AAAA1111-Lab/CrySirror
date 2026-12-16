// SPDX-License-Identifier: MPL-2.0
use super::*;

#[test]
#[ignore = "requires installed Unity assemblies and isolated QA state"]
fn installed_collection_memory_checks_guest_bytes_and_overlap() -> Result<()> {
    let (live, _) = boot("collection-memory")?;
    let e = &live.session.as_ref().context("session")?.engine;
    let mut vm = live.domain.lock()?;
    let modern = "Unity.Collections.LowLevel.Unsafe.UnsafeUtility";
    let ty = if e.managed_type(&vm, modern).is_ok() {
        modern
    } else {
        "UnityEngine.UnsafeUtility"
    };
    let asm = e.managed_type(&vm, ty)?.assembly;
    let size = |n: i32| {
        if ty == modern {
            Value::I64(n as i64)
        } else {
            Value::I32(n)
        }
    };
    let i = Value::I32;
    let buffer = vm
        .invoke_static(asm, ty, "Malloc", &[size(70020), i(16), i(4)])?
        .context("buffer")?
        .as_native_int()? as usize;
    let ptr = |at: usize| Value::NativeInt((buffer + at) as isize);
    let original: Vec<u8> = (0..70020).map(|n| (n % 251) as u8).collect();
    vm.write_native(buffer, &original)?;
    let call = |vm: &mut Runtime, name: &str, a: &[Value]| vm.invoke_static(asm, ty, name, a);
    for (src, dest) in [(3, 11), (11, 3)] {
        vm.write_native(buffer, &original)?;
        let mut expected = original.clone();
        expected.copy_within(src..src + 70000, dest);
        call(&mut vm, "MemMove", &[ptr(dest), ptr(src), size(70000)])?;
        ensure!(
            vm.read_native(buffer, 70020)? == expected,
            "overlap {src}->{dest}"
        );
    }
    call(&mut vm, "MemClear", &[ptr(0), size(12)])?;
    let source = vm.read_native(buffer + 30, 8)?;
    call(&mut vm, "MemCpy", &[ptr(2), ptr(30), size(8)])?;
    let result = vm.read_native(buffer, 12)?;
    ensure!(result[..2] == [0; 2] && result[2..10] == source && result[10..] == [0; 2]);
    if ty == modern {
        if vm.find_method(asm, ty, "MemSet", 3).is_ok() {
            call(&mut vm, "MemSet", &[ptr(0), i(125), size(48)])?;
        } else {
            vm.write_native(buffer, &[125; 48])?;
        }
        vm.write_native(buffer + 64, &[6, 7, 0, 8, 9, 0, 10, 11, 0])?;
        call(
            &mut vm,
            "MemCpyStride",
            &[ptr(0), i(4), ptr(70), i(-3), i(2), i(3)],
        )?;
        ensure!(vm.read_native(buffer, 12)? == [10, 11, 125, 125, 8, 9, 125, 125, 6, 7, 125, 125]);
        call(&mut vm, "MemCpyReplicate", &[ptr(17), ptr(64), i(3), i(7)])?;
        ensure!(
            vm.read_native(buffer + 16, 23)?
                == [vec![125], [6, 7, 0].repeat(7), vec![125]].concat()
        );
        for (a, b, ordering) in [(17, 20, 0), (17, 70, -1), (70, 17, 1)] {
            ensure!(
                call(&mut vm, "MemCmp", &[ptr(a), ptr(b), size(3)])?
                    .context("comparison")?
                    .as_i32()?
                    .signum()
                    == ordering
            );
        }
        let previous = vm.read_native(buffer + 70010, 10)?;
        ensure!(
            call(
                &mut vm,
                "MemCpyStride",
                &[ptr(70010), i(8), ptr(0), i(2), i(3), i(2)]
            )
            .is_err()
        );
        ensure!(vm.read_native(buffer + 70010, 10)? == previous);
    }
    call(
        &mut vm,
        "MemMove",
        &[Value::NativeInt(0), Value::NativeInt(0), size(0)],
    )?;
    call(&mut vm, "Free", &[ptr(0), i(4)])?;
    ensure!(call(&mut vm, "MemCpy", &[ptr(0), ptr(1), size(1)]).is_err());
    Ok(())
}

#[test]
#[ignore = "requires installed Unity assemblies and isolated QA state"]
fn installed_vertex_array_keeps_color_overlay_in_native_stride() -> Result<()> {
    use crysirror_dotnet::clr::value::ObjectData;
    let (live, _) = boot("ui-vertex-layout")?;
    let e = &live.session.as_ref().context("session")?.engine;
    let mut vm = live.domain.lock()?;
    let layout = e.layouts.get(&mut vm, "UnityEngine.UIVertex")?;
    let color = layout.fields.iter().find(|field| {
        vm.assembly(field.assembly).and_then(|a| a.field(field.token))
            .is_ok_and(|f| f.name == "color")
    }).context("UIVertex.color")?;
    let Value::Struct(mut vertex) = vm.default_value(&layout.ty)? else {
        anyhow::bail!("UIVertex is not a struct");
    };
    let channels = [7., 254., 67., 33.];
    let rgba = e.layouts.make(&mut vm, "UnityEngine.Color32", &channels)?;
    vertex.fields.insert(color.clone(), rgba);
    let array = vm.new_array(layout.ty, vec![Value::Struct(vertex); 512])?;
    let _root = vm.root(array)?;
    vm.collect_garbage()?;
    let ObjectData::Array { elements, .. } = vm.heap.get(array)? else {
        anyhow::bail!("expected vertex array");
    };
    let packed = elements.packed().context("UIVertex should use packed storage")?;
    eprintln!("UIVertex count={} stride={} bytes={}", elements.len(), packed.stride(), packed.bytes().len());
    assert_eq!(packed.bytes().len(), packed.stride() * 512);
    let Value::Struct(last) = elements.get(511).context("last element")? else {
        anyhow::bail!("expected vertex");
    };
    let field = last.fields.get(color).context("round-trip color")?;
    assert_eq!(e.layouts.read(&mut vm, "UnityEngine.Color32", field)?, channels);
    Ok(())
}

#[test]
#[ignore = "requires installed 2018.2 Managed assemblies with EnviroLightSettings and isolated QA state"]
fn installed_json_preserves_light_curve_and_gradient_payloads() -> Result<()> {
    use crate::native::bind::values::NativeValue;
    let (live, _) = boot("json-light-settings")?;
    let e = &live.session.as_ref().context("session")?.engine;
    let mut vm = live.domain.lock()?;
    let settings = e.managed_type(&vm, "EnviroLightSettings")?;
    let json = e.managed_type(&vm, "UnityEngine.JsonUtility")?;
    let ty = vm.type_object(&settings)?;
    let _ty_root = vm.root(ty)?;
    let source = vm.string(r#"{
        "ambientIntensity":{"m_Curve":[{"time":0,"value":0.25,"outSlope":1},
            {"time":1,"value":1.25,"inSlope":1}],"m_PreInfinity":2,"m_PostInfinity":2},
        "ambientSkyColor":{"key0":{"b":0.75,"g":0.5,"a":1,"r":0.25},
            "key1":{"r":0.75,"g":0.5,"b":0.25,"a":0.5},
            "ctime0":0,"ctime1":65535,"atime0":0,"atime1":65535,
            "m_NumColorKeys":2,"m_NumAlphaKeys":2,"m_Mode":0}
    }"#)?;
    let first = vm.invoke_static(json.assembly, "UnityEngine.JsonUtility", "FromJson",
        &[Value::Object(source), Value::Object(ty)])?.context("original profile")?;
    let _root = vm.root(first.as_object()?)?;
    let encoded = vm.invoke_static(json.assembly, "UnityEngine.JsonUtility", "ToJson",
        std::slice::from_ref(&first))?.context("encoded profile")?;
    let raw = crate::native::text(&vm, &encoded)?;
    assert!(!raw.contains("m_Ptr"));
    let second = vm.invoke_static(json.assembly, "UnityEngine.JsonUtility", "FromJson",
        &[encoded, Value::Object(ty)])?.context("profile copy")?;
    let read = |vm: &mut crysirror_dotnet::clr::Runtime, profile: &Value, field: &str| -> Result<_> {
        let v = vm.get_field(profile.as_object()?, field)?;
        let Value::NativeInt(ptr) = vm.get_field(v.as_object()?, "m_Ptr")? else {
            anyhow::bail!("missing native pointer");
        };
        Ok((ptr, e.native_get(ptr)?))
    };
    let (before, _) = read(&mut vm, &first, "ambientIntensity")?;
    let (after, NativeValue::Curve(curve)) = read(&mut vm, &second, "ambientIntensity")? else {
        anyhow::bail!("expected curve");
    };
    assert_ne!(before, after);
    assert_eq!(curve.evaluate(0.5), 0.75);
    let (_, NativeValue::Gradient(sky)) = read(&mut vm, &second, "ambientSkyColor")? else {
        anyhow::bail!("expected gradient");
    };
    assert_eq!(sky.evaluate(0.), [0.25, 0.5, 0.75, 1.]);
    assert_eq!(sky.evaluate(1.), [0.75, 0.5, 0.25, 0.5]);
    Ok(())
}
