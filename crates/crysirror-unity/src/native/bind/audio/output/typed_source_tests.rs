// SPDX-License-Identifier: MPL-2.0
use super::{Controls, Voice, props, spatial};
use crate::native::{
    bind::{self, audio},
    session, world,
};
use crysirror_dotnet::clr::{Runtime, Value};
use std::{fs, path::PathBuf};

#[test]
#[ignore = "Set UNITY_FRAMEWORK_DIR and UNITY_FRAMEWORK_VERSION to an original Linux 2023 or Unity 6 Mono player"]
fn unity6_audio_source_controls() -> anyhow::Result<()> {
    const SOURCE: &str = "UnityEngine.AudioSource";
    let dir = PathBuf::from(std::env::var("UNITY_FRAMEWORK_DIR")?);
    let version = std::env::var("UNITY_FRAMEWORK_VERSION")?;
    let mut vm = Runtime::with_game_config(Default::default());
    vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let asm = vm.load_assembly(&fs::read(dir.join("UnityEngine.AudioModule.dll"))?)?;
    let e = session::empty_engine(&version, [1920, 1080]);
    bind::install(&mut vm, &e);
    let scene = e.world()?.new_scene("Audio", "Audio.unity", 0);
    e.world()?.active_scene = scene;
    let go = bind::core::create_game_object(&e, &mut vm, None, "Source", false)?;
    let ty = vm.find_type(asm, SOURCE)?;
    let id = bind::core::add_component(&e, &mut vm, go, &ty)?;
    let source = e.world()?.wrapper(id)?;
    let listener_go = bind::core::create_game_object(&e, &mut vm, None, "Listener", false)?;
    let listener_ty = vm.find_type(asm, "UnityEngine.AudioListener")?;
    let listener = bind::core::add_component(&e, &mut vm, listener_go, &listener_ty)?;
    let pair = |vm: &mut Runtime, prop: &str, v: Value| -> anyhow::Result<()> {
        let set = vm.find_method(asm, SOURCE, &format!("set_{prop}"), 1)?;
        let get = vm.find_method(asm, SOURCE, &format!("get_{prop}"), 0)?;
        assert!(vm.assembly(asm)?.method(set.token)?.body.is_some());
        assert!(vm.assembly(asm)?.method(get.token)?.body.is_some());
        assert_eq!(vm.invoke(set, &[source.clone(), v.clone()])?, None);
        assert_eq!(
            vm.invoke(get, std::slice::from_ref(&source))?,
            Some(v),
            "{prop}"
        );
        Ok(())
    };
    pair(&mut vm, "volume", Value::F32(0.75))?;
    pair(&mut vm, "panStereo", Value::F32(-0.5))?;
    pair(&mut vm, "loop", Value::I32(1))?;
    pair(&mut vm, "minDistance", Value::F32(2.0))?;
    pair(&mut vm, "maxDistance", Value::F32(8.0))?;
    // Moving past maxDistance saturates the default logarithmic rolloff.
    let (fields, _) = props::component_fields(&e, id)?;
    let transform = e.world()?.transform_of(go)?;
    for (x, gain) in [(1., 1.), (4., 0.5), (12., 0.25)] {
        e.world()?
            .set_world_position(transform, glam::Vec3::X * x)?;
        assert_eq!(spatial(&e, id, &fields)?, Some((gain, 1.)));
    }

    // A real source activation must consume playOnAwake, not just round-trip it.
    let clip_ty = vm.find_type(asm, "UnityEngine.AudioClip")?;
    let clip = vm.new_object(&clip_ty)?;
    let clip_id = {
        let mut w = e.world()?;
        let id = w.allocate_id(false);
        w.insert(
            &mut vm,
            id,
            clip,
            audio::CLASS_AUDIO_CLIP,
            clip_ty,
            "Tone".to_owned(),
            world::Kind::Asset(world::Asset {
                source: None,
                fields: None,
            }),
        )?;
        id
    };
    audio::set_runtime_stereo(&e, clip_id, 48000, vec![[0.5, 0.25]; 96])?;
    let clip = e.world()?.wrapper(clip_id)?;
    props::set_object(&e, id, "m_audioClip", &clip)?;
    pair(&mut vm, "playOnAwake", Value::I32(0))?;
    audio::activate_sources(&e, &mut vm)?;
    assert!(!e.audio()?.voices.get(&id).is_some_and(|v| v.playing));
    e.world()?.go_mut(go)?.active_self = false;
    audio::activate_sources(&e, &mut vm)?;
    pair(&mut vm, "playOnAwake", Value::I32(1))?;
    e.world()?.go_mut(go)?.active_self = true;
    audio::activate_sources(&e, &mut vm)?;
    let voice = e.audio()?.voices[&id].clone();
    assert!(voice.playing && voice.clip == Some(clip_id));

    // The mixer, not only the getters, must observe both listener overrides.
    e.audio()?.listener_volume = 0.25;
    e.audio()?.listener_paused = true;
    let controls = |v: &Voice, shot| Controls::read(&e, id, 0.5, shot, v);
    let c = controls(&voice, false)?;
    assert_eq!(
        (c.gain, c.pan, c.looping, c.paused),
        (0.09375, 0.25, true, true)
    );
    assert!(!controls(&voice, true)?.looping);
    pair(&mut vm, "ignoreListenerVolume", Value::I32(1))?;
    let c = controls(&voice, false)?;
    assert_eq!((c.gain, c.paused), (0.375, true));
    pair(&mut vm, "ignoreListenerPause", Value::I32(1))?;
    assert!(!controls(&voice, false)?.paused);
    let mut paused = voice.clone();
    paused.paused_at = Some(0.);
    assert!(controls(&paused, false)?.paused);
    pair(&mut vm, "mute", Value::I32(1))?;
    assert_eq!(controls(&voice, false)?.gain, 0.);
    for prop in [
        "ignoreListenerPause",
        "ignoreListenerVolume",
        "mute",
        "loop",
    ] {
        pair(&mut vm, prop, Value::I32(0))?;
    }
    let c = controls(&voice, false)?;
    assert_eq!((c.gain, c.looping, c.paused), (0.09375, false, true));
    let get = vm.find_method(asm, SOURCE, "get_volume_Injected", 1)?;
    let set = vm.find_method(asm, SOURCE, "set_volume_Injected", 2)?;
    let handle = Value::NativeInt(id as isize);
    let invalid = |vm: &mut Runtime, bad: Value| {
        assert!(vm.invoke(get.clone(), std::slice::from_ref(&bad)).is_err());
        assert!(vm.invoke(set.clone(), &[bad, Value::F32(0.5)]).is_err());
    };
    invalid(&mut vm, Value::NativeInt(0));
    invalid(&mut vm, Value::NativeInt(listener as isize));
    invalid(&mut vm, Value::NativeInt(clip_id as isize));
    invalid(&mut vm, Value::NativeInt(go as isize));
    #[cfg(target_pointer_width = "64")]
    invalid(&mut vm, Value::NativeInt(id as u32 as isize));
    let object = source.as_object()?;
    vm.set_field(object, "m_CachedPtr", Value::NativeInt(listener as isize))?;
    invalid(&mut vm, handle.clone());
    vm.set_field(object, "m_CachedPtr", handle.clone())?;
    assert_eq!(
        vm.invoke(get.clone(), std::slice::from_ref(&handle))?,
        Some(Value::F32(0.75))
    );
    e.world()?.forget(&mut vm, id)?;
    invalid(&mut vm, handle);
    Ok(())
}

#[test]
fn nested_listener_flags_take_precedence_over_old_flat_keys() {
    use crate::managed::{Fields, Value};
    for path in [
        "crysirror.ignoreListenerVolume",
        "crysirror.ignoreListenerPause",
    ] {
        let mut fields = Fields::default();
        assert!(!super::listener_override(&fields, path));
        fields.0.push((path.to_owned(), Value::Int(1)));
        assert!(super::listener_override(&fields, path));
        props::set_field(&mut fields, path, Value::Bool(false));
        assert!(!super::listener_override(&fields, path));
        props::set_field(&mut fields, path, Value::Bool(true));
        assert!(super::listener_override(&fields, path));
        props::set_field(&mut fields, path, Value::String("true".to_owned()));
        assert!(!super::listener_override(&fields, path));
    }
}
