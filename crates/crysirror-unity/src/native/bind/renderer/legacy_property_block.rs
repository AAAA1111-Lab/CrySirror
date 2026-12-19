// SPDX-License-Identifier: MPL-2.0
//! ABI selection for the original standalone 5.0–5.5 Win64 Mono blocks.
use super::*;

pub(super) fn verified(vm: &Runtime, e: &Engine) -> bool {
    if e.build_target != Some(19) {
        return false;
    }
    let mvid = match e.unity_version.as_str() {
        "5.0.4f1" => [
            0xd0, 0xfb, 0x40, 0xeb, 0xbd, 0xed, 0xfd, 0x43, 0xa4, 0x21, 0x84, 0xba, 0x1f, 0x98,
            0x87, 0xd2,
        ],
        "5.1.5f1" => [
            0x81, 0xd2, 0x27, 0x31, 0x91, 0xdb, 0xa8, 0x4f, 0xae, 0xe8, 0x6d, 0x63, 0xa9, 0x33,
            0x19, 0xee,
        ],
        "5.2.5f1" => [
            0xcc, 0xe1, 0x1e, 0x92, 0xeb, 0xec, 0x77, 0x44, 0x85, 0xd8, 0x69, 0xa3, 0xe0, 0xa5,
            0x9e, 0xc8,
        ],
        "5.3.8f2" => [
            0xc4, 0x35, 0xda, 0xfb, 0x53, 0xd0, 0x3b, 0x43, 0x9a, 0x4c, 0xd0, 0x54, 0xd5, 0xa8,
            0x1e, 0xeb,
        ],
        "5.4.6f3" => [
            0xcb, 0x1a, 0x9b, 0xa9, 0xa3, 0xce, 0xdd, 0x4c, 0x8f, 0xe1, 0x79, 0xfa, 0x5c, 0x18,
            0xc2, 0x41,
        ],
        "5.5.6f1" => [
            0xd2, 0xa1, 0x61, 0x50, 0xff, 0x0e, 0xa6, 0x40, 0xbe, 0x16, 0xa6, 0xc1, 0x75, 0x23,
            0xd8, 0x09,
        ],
        _ => return false,
    };
    vm.assemblies()
        .any(|(_, a)| a.name == "UnityEngine" && a.module_version_id == mvid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::{bind, session};
    use anyhow::Context;
    use crysirror_dotnet::clr::{MethodHandle, metadata::TypeSig};
    use std::{env, fs, path::PathBuf};

    #[test]
    #[ignore = "requires exact official Unity 5.0–5.5 Win64 Mono UnityEngine.dll"]
    fn original_legacy_material_block_preserves_live_renderer_snapshot() -> anyhow::Result<()> {
        let dir = PathBuf::from(env::var("UNITY_FRAMEWORK_DIR")?);
        let version = env::var("UNITY_FRAMEWORK_VERSION")?;
        let pb = "UnityEngine.MaterialPropertyBlock";
        let mut vm = Runtime::with_game_config(Default::default());
        let bcl = dir.join("mscorlib.dll");
        if bcl.is_file() {
            vm.load_assembly(&fs::read(bcl)?)?;
        }
        let asm = vm.load_assembly(&fs::read(dir.join("UnityEngine.dll"))?)?;
        let e = session::empty_engine_for_target(&version, [320, 180], Some(19));
        assert!(
            verified(&vm, &e),
            "test requires verified original Win64 profile"
        );
        assert!(!verified(
            &vm,
            &session::empty_engine_for_target(&version, [320, 180], Some(5))
        ));
        assert!(!verified(
            &vm,
            &session::empty_engine_for_target("5.6.2f1", [320, 180], Some(19))
        ));
        bind::install(&mut vm, &e);
        let block_ty = vm.find_type(asm, pb)?;
        let texture_ty = vm.find_type(asm, "UnityEngine.Texture")?;
        let texture2d_ty = vm.find_type(asm, "UnityEngine.Texture2D")?;
        let color_ty = vm.find_type(asm, "UnityEngine.Color")?;
        let vec4_ty = vm.find_type(asm, "UnityEngine.Vector4")?;
        let matrix_ty = vm.find_type(asm, "UnityEngine.Matrix4x4")?;
        let select = |vm: &Runtime,
                      name: &str,
                      parameters: &[TypeSig],
                      cil: bool|
         -> anyhow::Result<MethodHandle> {
            let m = vm
                .assembly(asm)?
                .methods
                .iter()
                .find(|m| {
                    m.owner == block_ty.token
                        && m.name == name
                        && m.signature.params == parameters
                        && (m.body.is_some() == cil)
                })
                .with_context(|| format!("original {pb}.{name} {parameters:?}"))?;
            Ok(MethodHandle::new(asm, m.token))
        };
        let fresh = |vm: &mut Runtime| -> anyhow::Result<Value> {
            let x = Value::Object(vm.new_object(&block_ty)?);
            vm.invoke(select(vm, ".ctor", &[], true)?, &[x.clone()])?;
            Ok(x)
        };
        let source = fresh(&mut vm)?;
        let target = fresh(&mut vm)?;
        let _source = vm.root(source.as_object()?)?;
        let _target = vm.root(target.as_object()?)?;
        let old_pointer = block_ptr(&mut vm, &source)?;
        assert_ne!(old_pointer, block_ptr(&mut vm, &target)?);
        if version != "5.0.4f1" {
            let is_empty = select(&vm, "get_isEmpty", &[], false)?;
            assert_eq!(
                vm.invoke(is_empty.clone(), &[source.clone()])?,
                Some(Value::I32(1))
            );
            assert_eq!(vm.invoke(is_empty, &[target.clone()])?, Some(Value::I32(1)));
        }

        let scene = e
            .world()?
            .new_scene("BlockFixture", "BlockFixture.unity", 0);
        e.world()?.active_scene = scene;
        let go =
            bind::core::create_game_object(&e, &mut vm, None, "Original Block Renderer", false)?;
        let renderer_ty = vm.find_type(asm, "UnityEngine.MeshRenderer")?;
        let renderer_id = bind::core::add_component(&e, &mut vm, go, &renderer_ty)?;
        let renderer = e.world()?.wrapper(renderer_id)?;
        let set_renderer = vm.find_method(asm, "UnityEngine.Renderer", "SetPropertyBlock", 1)?;
        let get_renderer = vm.find_method(asm, "UnityEngine.Renderer", "GetPropertyBlock", 1)?;
        let texture = Value::Object(vm.new_object(&texture2d_ty)?);
        let _texture = vm.root(texture.as_object()?)?;
        let texture_id = material::new_asset(
            &e,
            &mut vm,
            texture.as_object()?,
            material::CLASS_TEXTURE_2D,
            "Original Block Texture",
            Fields::default(),
        )?;

        let float = Value::Object(vm.string("_Scalar")?);
        let vec = Value::Object(vm.string("_Vector")?);
        let color = Value::Object(vm.string("_Color")?);
        let matrix = Value::Object(vm.string("_Matrix")?);
        let tex = Value::Object(vm.string("_Texture")?);
        let _names: Vec<_> = [&float, &vec, &color, &matrix, &tex]
            .into_iter()
            .map(|v| vm.root(v.as_object()?))
            .collect::<R<_>>()?;
        let set_float = select(&vm, "SetFloat", &[TypeSig::String, TypeSig::R4], true)?;
        let set_vec = select(
            &vm,
            "SetVector",
            &[TypeSig::String, TypeSig::ValueType(vec4_ty.token)],
            true,
        )?;
        let set_color = select(
            &vm,
            "SetColor",
            &[TypeSig::String, TypeSig::ValueType(color_ty.token)],
            true,
        )?;
        let set_matrix = select(
            &vm,
            "SetMatrix",
            &[TypeSig::String, TypeSig::ValueType(matrix_ty.token)],
            true,
        )?;
        let set_texture = select(
            &vm,
            "SetTexture",
            &[TypeSig::String, TypeSig::Class(texture_ty.token)],
            true,
        )?;
        let read_float = select(&vm, "GetFloat", &[TypeSig::String], true)?;
        let read_vec = select(&vm, "GetVector", &[TypeSig::String], true)?;
        let read_mat = select(&vm, "GetMatrix", &[TypeSig::String], true)?;
        let read_tex = select(&vm, "GetTexture", &[TypeSig::String], true)?;
        let vector = Vec4::new(-1.25, 0.25, 1.75, -3.0);
        let tint = [0.75, 0.625, 0.125, 0.875];
        let mut columns = Mat4::IDENTITY.to_cols_array();
        columns[1] = -0.75;
        columns[8] = 3.5;
        columns[7] = 0.125;
        let value_vec = e
            .layouts
            .make(&mut vm, "UnityEngine.Vector4", &vector.to_array())?;
        let value_color = e.layouts.make(&mut vm, "UnityEngine.Color", &tint)?;
        let value_mat = e.layouts.make(&mut vm, "UnityEngine.Matrix4x4", &columns)?;
        vm.invoke(
            set_float.clone(),
            &[source.clone(), float.clone(), Value::F32(2.5)],
        )?;
        vm.invoke(set_vec, &[source.clone(), vec.clone(), value_vec])?;
        vm.invoke(set_color, &[source.clone(), color.clone(), value_color])?;
        vm.invoke(set_matrix, &[source.clone(), matrix.clone(), value_mat])?;
        vm.invoke(set_texture, &[source.clone(), tex.clone(), texture.clone()])?;
        let verify_contents = |vm: &mut Runtime, this: &Value| -> anyhow::Result<()> {
            assert_eq!(
                vm.invoke(read_float.clone(), &[this.clone(), float.clone()])?,
                Some(Value::F32(2.5))
            );
            let data = vm
                .invoke(read_vec.clone(), &[this.clone(), vec.clone()])?
                .context("original Vector4")?;
            assert_eq!(e.layouts.vec4(vm, &data)?, vector);
            let data = vm
                .invoke(read_vec.clone(), &[this.clone(), color.clone()])?
                .context("original Color as Vector4")?;
            assert_eq!(e.layouts.vec4(vm, &data)?.to_array(), tint);
            let mat = vm
                .invoke(read_mat.clone(), &[this.clone(), matrix.clone()])?
                .context("original Matrix4x4")?;
            assert_eq!(e.layouts.mat4(vm, &mat)?.to_cols_array(), columns);
            assert_eq!(
                vm.invoke(read_tex.clone(), &[this.clone(), tex.clone()])?,
                Some(texture.clone())
            );
            Ok(())
        };
        verify_contents(&mut vm, &source)?;
        vm.invoke(set_renderer.clone(), &[renderer.clone(), source.clone()])?;
        vm.invoke(
            set_float,
            &[source.clone(), float.clone(), Value::F32(99.0)],
        )?;
        let clear = select(&vm, "Clear", &[], false)?;
        vm.invoke(clear, &[source.clone()])?;
        assert_eq!(
            vm.invoke(read_float.clone(), &[source.clone(), float.clone()])?,
            Some(Value::F32(0.0))
        );
        assert_eq!(
            vm.invoke(read_tex.clone(), &[source.clone(), tex.clone()])?,
            Some(Value::Null)
        );
        let destroy = select(&vm, "DestroyBlock", &[], false)?;
        vm.invoke(destroy, &[source.clone()])?;
        assert!(e.native_get(old_pointer).is_err());
        assert_eq!(block_ptr(&mut vm, &source)?, 0);
        let live = e.gfx()?.property_blocks[&(renderer_id, -1)].clone();
        assert_eq!(live.floats["_Scalar"], 2.5);
        assert_eq!(live.colors["_Vector"], vector);
        assert_eq!(live.colors["_Color"].to_array(), tint);
        assert_eq!(live.matrices["_Matrix"].to_cols_array(), columns);
        assert_eq!(live.textures["_Texture"].texture, Some(texture_id));
        vm.invoke(get_renderer.clone(), &[renderer.clone(), target.clone()])?;
        verify_contents(&mut vm, &target)?;
        vm.invoke(set_renderer, &[renderer.clone(), Value::Null])?;
        vm.invoke(get_renderer, &[renderer, target.clone()])?;
        assert_eq!(
            vm.invoke(read_float, &[target.clone(), float])?,
            Some(Value::F32(0.0))
        );
        assert_eq!(vm.invoke(read_tex, &[target, tex])?, Some(Value::Null));
        eprintln!(
            "{version}: original typed block calls and renderer snapshots survived source edit, clear, destroy; clear renderer removed values"
        );
        Ok(())
    }
}
