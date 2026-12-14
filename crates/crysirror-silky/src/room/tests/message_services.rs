use super::*;

fn integers(code: &mut Vec<u8>, values: &[i32]) {
    for v in values {
        code.push(0x32);
        code.extend(v.to_be_bytes());
    }
}

pub(in crate::room) fn call(code: &mut Vec<u8>, values: &[i32]) {
    integers(code, values);
    code.push(0x18);
}

fn banks(code: &mut Vec<u8>, first: &str, second: &str) {
    for name in [second, first] {
        code.push(0x33);
        code.extend(name.as_bytes());
        code.push(0);
    }
    call(code, &[6, 10, 29]);
}

pub(in crate::room) fn scenario(body: Vec<u8>) -> Result<Module> {
    named_scenario("SYNTHETIC.MES", body)
}

pub(in crate::room) fn named_scenario(name: &str, body: Vec<u8>) -> Result<Module> {
    let count = crate::story::MESSAGES as u32 + 1;
    let mut bytes = count.to_le_bytes().to_vec();
    bytes.extend([0; 4]);
    for i in 0..count {
        bytes.extend((5 * i).to_le_bytes());
    }
    for i in 0..count {
        bytes.push(0x19);
        bytes.extend(i.to_be_bytes());
    }
    bytes.extend(body);
    bytes.push(0);
    Module::parse(name, bytes)
}

#[test]
fn captured_screen_steps_use_signed_offsets_and_release_before_the_next_message() -> Result<()> {
    let lib = Library::load(Module::parse("TEST.LIB", vec![0; 9])?)?;
    let scene = Scene {
        background: "silky/layer/ROOM.AKB".into(),
        ..Default::default()
    };
    let mut body = Vec::new();
    call(&mut body, &[0, 3]);
    let offsets = [[0, -2], [0, 0], [0, 2], [0, 0], [-4, 8]];
    for [x, y] in offsets {
        call(&mut body, &[y, x, 1, 3]);
    }
    call(&mut body, &[2, 3]);
    body.extend(b"\x0bAfter\0");
    call(&mut body, &[3, 22]);
    let script = scenario(body)?;
    let mut room = Room::enter(&script, &lib, &scene)?;
    for [x, y] in offsets {
        assert_eq!(room.wait, Wait::ScreenShift { x, y });
        assert_eq!(room.shift_surface.as_ref(), Some(&scene.background));
        assert!(room.checkpoint().is_err());
        room.reply(&script, &lib, None)?;
    }
    assert_eq!(room.wait, Wait::Message);
    assert!(room.shift_surface.is_none());
    assert_eq!(room.scene.background, scene.background);
    assert_eq!(room.vm.context()["stack_depth"], 1);
    assert!(room.checkpoint().is_ok());
    let mut invalid = Vec::new();
    call(&mut invalid, &[0, 0, 1, 3]);
    assert!(Room::enter(&scenario(invalid)?, &lib, &scene).is_err());
    Ok(())
}

#[test]
fn repeated_load_keeps_the_player_and_a_changed_pair_retires_after_fade() -> Result<()> {
    let mut body = vec![];
    banks(&mut body, "a.psb", "b.psb");
    call(&mut body, &[9, 10, 29]);
    banks(&mut body, "a.psb", "b.psb");
    banks(&mut body, "c.psb", "d.psb");
    call(&mut body, &[9, 10, 29]);
    call(&mut body, &[11, 10, 29]);
    body.extend(b"\x0bHello\0");
    call(&mut body, &[3, 22]);
    let script = scenario(body)?;
    let lib = Library::load(Module::parse("SYNTHETIC.LIB", vec![0; 9])?)?;
    let mut r = Room::enter(
        &script,
        &lib,
        &Scene {
            background: "silky/layer/ROOM.AKB".into(),
            ..Default::default()
        },
    )?;
    assert_eq!(r.wait, Wait::MessageFaceLoad);
    assert_eq!(r.face_generation, 1);
    r.reply(&script, &lib, None)?;
    assert_eq!(
        r.wait,
        Wait::MessageFaceFade {
            show: true,
            step: 0,
            steps: 16
        }
    );
    assert!(r.reply(&script, &lib, None).is_err());
    r.wait = Wait::MessageFaceFade {
        show: true,
        step: 16,
        steps: 16,
    };
    r.reply(&script, &lib, None)?;
    assert_eq!(r.wait, Wait::MessageFaceLoad);
    assert_eq!(r.face_generation, 1);
    assert!(r.outgoing_face.is_none());
    r.reply(&script, &lib, None)?;
    assert_eq!(r.face_generation, 2);
    assert_eq!(r.outgoing_face.as_ref().unwrap().generation, 1);
    r.reply(&script, &lib, None)?;
    assert_eq!(
        r.wait,
        Wait::MessageFaceFade {
            show: true,
            step: 0,
            steps: 8
        }
    );
    r.wait = Wait::MessageFaceFade {
        show: true,
        step: 8,
        steps: 8,
    };
    r.reply(&script, &lib, None)?;
    assert!(r.outgoing_face.is_none());
    assert_eq!(
        r.wait,
        Wait::MessageFaceFade {
            show: false,
            step: 0,
            steps: 16
        }
    );
    r.wait = Wait::MessageFaceFade {
        show: false,
        step: 16,
        steps: 16,
    };
    r.reply(&script, &lib, None)?;
    assert!(r.message_face.is_none());
    assert_eq!(r.wait, Wait::Message);
    Room::decode_checkpoint(&r.checkpoint()?)?.validate(&script, &lib)?;
    Ok(())
}

#[test]
fn unsupported_service_preserves_the_module_operands_and_variable_context() -> Result<()> {
    let mut body = vec![];
    integers(&mut body, &[77, 3]);
    body.push(0x0c);
    call(&mut body, &[423, 9999, 29]);
    let script = scenario(body)?;
    let lib = Library::load(Module::parse("SYNTHETIC.LIB", vec![0; 9])?)?;
    let error = Room::enter(&script, &lib, &Scene::default())
        .err()
        .context("expected explicit failure")?
        .to_string();
    for marker in [
        "SYNTHETIC.MES:",
        "unsupported syscall 29",
        "423",
        "9999",
        "byte_variables",
        "[3,77]",
        "calls",
    ] {
        assert!(error.contains(marker), "{marker}: {error}");
    }
    Ok(())
}

#[test]
fn live_group_48_waits_on_load_and_present_and_preserves_both_players() -> Result<()> {
    let mut body = vec![];
    let load = |code: &mut Vec<u8>, stem: &str| {
        code.push(0x33);
        code.extend(stem.bytes());
        code.push(0);
        // Group is computed by MES, like an installed library expression.
        integers(code, &[0, 10, 38]);
        code.push(0x34);
        call(code, &[29]);
    };
    let message = |code: &mut Vec<u8>| {
        code.extend(b"\x0bHello\0");
        call(code, &[3, 22]);
    };
    load(&mut body, "first");
    call(&mut body, &[4, 1, 48, 29]);
    call(&mut body, &[2, 15, 48, 29]);
    call(&mut body, &[2, 48, 29]);
    message(&mut body);
    load(&mut body, "second");
    call(&mut body, &[2, 48, 29]);
    call(&mut body, &[5, 3, 48, 29]);
    message(&mut body);
    let script = scenario(body)?;
    let lib = Library::load(Module::parse("SYNTHETIC.LIB", vec![0; 9])?)?;
    let mut room = Room::enter(
        &script,
        &lib,
        &Scene {
            background: "silky/layer/ROOM.AKB".into(),
            ..Default::default()
        },
    )?;
    assert_eq!(room.wait, Wait::CgLoad);
    assert!(room.checkpoint().is_err());
    let load_pc = room.wait_pc();
    assert!(room.reply(&script, &lib, Some(0)).is_err());
    assert_eq!(room.wait_pc(), load_pc);
    room.reply(&script, &lib, None)?;
    assert_eq!(room.wait, Wait::CgTransition);
    assert!(room.reply(&script, &lib, None).is_err());
    for _ in 0..32 {
        room.cg.ramp.as_mut().unwrap().advance(false);
    }
    room.reply(&script, &lib, None)?;
    assert_eq!(room.wait, Wait::Message);
    let mut cold = Room::decode_checkpoint(&room.checkpoint()?)?;
    cold.validate(&script, &lib)?;
    let first = cold.cg.front;
    let p = cold.cg.planes[first].as_ref().unwrap();
    assert_eq!((p.pose, p.face), (Some(2), Some(4)));
    cold.alternate_cg_data = true;
    cold.reply(&script, &lib, None)?;
    assert_eq!(cold.wait, Wait::CgLoad);
    assert!(cold.cg.planes[first].is_some());
    assert_eq!(
        cold.cg.planes[1 - first]
            .as_ref()
            .unwrap()
            .portrait
            .as_deref(),
        Some("silky/data/SECOND_S.PSB")
    );
    cold.reply(&script, &lib, None)?;
    assert_ne!(cold.cg.front, first);
    assert_eq!(cold.cg.ramp.as_mut().unwrap().advance(true), 255);
    cold.reply(&script, &lib, None)?;
    assert!(cold.cg.planes[first].is_none());
    assert_eq!(cold.cg.ramp.as_mut().unwrap().advance(false), 204);
    assert_eq!(cold.cg.ramp.as_mut().unwrap().advance(true), 0);
    cold.reply(&script, &lib, None)?;
    assert_eq!(cold.wait, Wait::Message);
    assert!(cold.cg.planes.iter().all(Option::is_none));
    assert_eq!(cold.scene.background, "silky/layer/ROOM.AKB");
    Ok(())
}

#[test]
fn automatic_library_waits_use_live_voice_and_input_results() -> Result<()> {
    let mut body = Vec::new();
    for (key, service) in [(7, 18), (0x100, 26), (0x102, 26), (0x103, 26)] {
        if service == 18 {
            call(&mut body, &[0, key, service]);
        } else {
            call(&mut body, &[key, 1, service]);
        }
        integers(&mut body, &[key]);
        body.push(0x0c); // Preserve the host answer in the corresponding byte.
    }
    body.extend(b"\x0bReady\0");
    call(&mut body, &[3, 22]);
    let script = scenario(body)?;
    let lib = Library::load(Module::parse("SYNTHETIC.LIB", vec![0; 9])?)?;
    let mut room = Room::enter(&script, &lib, &Scene::default())?;
    for (wait, answer) in [(Wait::VoicePlaying, 1), (Wait::PollInput(0x100), 0),
                           (Wait::PollInput(0x102), 1), (Wait::PollInput(0x103), 0)] {
        assert_eq!(room.wait, wait);
        room.reply(&script, &lib, Some(answer))?;
    }
    assert_eq!(room.wait, Wait::Message);
    assert_eq!([7, 0x100, 0x102, 0x103].map(|i| room.vm.vars.byte(i)), [1, 0, 1, 0]);
    Ok(())
}

#[test]
fn library_wheel_counter_is_signed_persistent_between_polls_and_reset_by_script() -> Result<()> {
    let mut body = Vec::new();
    call(&mut body, &[0, 5, 12]);
    call(&mut body, &[0, 7, 18]);
    integers(&mut body, &[8]);
    body.push(0x0c);
    for index in [20, 21] {
        call(&mut body, &[4, 12]);
        integers(&mut body, &[index]);
        body.push(0x0e);
    }
    call(&mut body, &[0, 5, 12]);
    call(&mut body, &[4, 12]);
    integers(&mut body, &[22]);
    body.push(0x0e);
    body.extend(b"\x0bReady\0");
    call(&mut body, &[3, 22]);
    let script = scenario(body)?;
    let lib = Library::load(Module::parse("SYNTHETIC.LIB", vec![0; 9])?)?;
    let mut room = Room::enter(&script, &lib, &Scene::default())?;
    assert_eq!(room.wait, Wait::VoicePlaying);
    room.wheel_motion(false, true);
    room.wheel_motion(false, true);
    room.wheel_motion(true, false);
    room.reply(&script, &lib, Some(1))?;
    assert_eq!(room.wait, Wait::Message);
    assert_eq!(room.vm.vars.global_int(20)?, -1);
    assert_eq!(room.vm.vars.global_int(21)?, -1);
    assert_eq!(room.vm.vars.global_int(22)?, 0);
    let stable = room.checkpoint()?;
    room.wheel_motion(true, false);
    assert_eq!(room.checkpoint()?, stable);
    Ok(())
}

#[test]
fn script_skip_lock_masks_skip_modes_and_modifiers_but_preserves_confirmation() -> Result<()> {
    for (flags, allowed) in [(0, 1), (0x200, 1), (0x4000, 0), (0x4200, 0)] {
        let mut body = Vec::new();
        integers(&mut body, &[flags, 55]);
        body.push(0x0e);
        for key in [0x100, 0x101, 0x102, 0x103] {
            call(&mut body, &[key, 1, 26]);
            integers(&mut body, &[key]);
            body.push(0x0c);
        }
        call(&mut body, &[1009, 29]);
        integers(&mut body, &[1009]);
        body.push(0x0c);
        body.extend(b"\x0bReady\0");
        call(&mut body, &[3, 22]);
        let script = scenario(body)?;
        let lib = Library::load(Module::parse("SYNTHETIC.LIB", vec![0; 9])?)?;
        let mut room = Room::enter(&script, &lib, &Scene::default())?;
        for key in 0x100..=0x103 {
            assert_eq!(room.wait, Wait::PollInput(key));
            room.reply(&script, &lib, Some(1))?;
        }
        assert_eq!(room.wait, Wait::SkipActive);
        assert!(room.reply(&script, &lib, Some(2)).is_err());
        room.reply(&script, &lib, Some(1))?;
        assert_eq!(room.wait, Wait::Message);
        assert_eq!(
            [0x100, 0x101, 0x102, 0x103, 1009].map(|key| room.vm.vars.byte(key)),
            [1, 1, allowed, allowed, allowed]
        );
    }
    Ok(())
}

#[test]
fn selecting_a_music_member_preserves_the_playing_channel_until_activation() -> Result<()> {
    let mut body = Vec::new();
    for name in ["kima_06.wav", "KIMA_15.WAV"] {
        integers(&mut body, &[0]);
        body.push(0x33);
        body.extend(name.as_bytes());
        body.push(0);
        call(&mut body, &[5, 15]);
    }
    body.extend(b"\x0bReady\0");
    call(&mut body, &[3, 22]);
    call(&mut body, &[0, 64, 4, 15]);
    body.extend(b"\x0bPlaying\0");
    call(&mut body, &[3, 22]);
    let script = scenario(body)?;
    let lib = Library::load(Module::parse("SYNTHETIC.LIB", vec![0; 9])?)?;
    let room = Room::enter(&script, &lib, &Scene { music: Some(7), ..Scene::default() })?;
    assert_eq!(room.wait, Wait::Message);
    assert_eq!(room.scene.music, Some(7));
    assert_eq!(room.staged_music, Some(15));
    let mut saved = serde_json::to_value(&room)?;
    let mut restored: Room = serde_json::from_value(saved.clone())?;
    assert_eq!((restored.scene.music, restored.staged_music), (Some(7), Some(15)));
    saved.as_object_mut().unwrap().remove("staged_music");
    let legacy: Room = serde_json::from_value(saved)?;
    assert_eq!((legacy.scene.music, legacy.staged_music), (Some(7), None));
    restored.reply(&script, &lib, None)?;
    assert_eq!(restored.wait, Wait::Message);
    assert_eq!((restored.scene.music, restored.staged_music), (Some(15), None));
    assert_eq!(restored.music_commands, [MusicCommand::FadeIn { staged: Some(15), steps: 64 }]);
    Ok(())
}

#[test]
fn disabled_movie_title_card_waits_for_confirmation_before_music_fade() -> Result<()> {
    let mut body = Vec::new();
    call(&mut body, &[-1, 0, 26]);
    call(&mut body, &[0, 60, 3, 15]);
    body.extend(b"\x0bNext\0");
    call(&mut body, &[3, 22]);
    let script = scenario(body)?;
    let lib = Library::load(Module::parse("SYNTHETIC.LIB", vec![0; 9])?)?;
    let mut room = Room::enter(&script, &lib, &Scene { music: Some(23), ..Scene::default() })?;
    assert_eq!(room.wait, Wait::ConfirmDelay { held: false });
    assert_eq!(room.scene.music, Some(23));
    assert!(room.music_commands.is_empty());
    room.reply(&script, &lib, None)?;
    assert_eq!(room.wait, Wait::Message);
    assert_eq!(room.music_commands, [MusicCommand::FadeOut(60)]);
    assert_eq!(room.scene.music, None);
    Ok(())
}

#[test]
fn malformed_group_48_operands_fail_before_creating_a_player() {
    use crate::dynamic_cg::CgCommand;
    use Value::{Bytes, Int};
    for args in [
        vec![Int(2), Int(3), Int(2), Int(48)],
        vec![Int(-1), Int(1), Int(48)],
        vec![Bytes(b"../file".to_vec()), Int(0), Int(48)],
        vec![Int(-1), Int(3), Int(48)],
        vec![Int(17), Int(48)],
    ] {
        assert!(CgCommand::from_arguments(&args).is_err(), "{args:?}");
    }
    let mut controller = crate::dynamic_cg::CgController::default();
    assert!(controller.apply(&CgCommand::Main(1), 0, false).is_err());
    assert!(controller.apply(&CgCommand::Present, 0, false).is_err());
}

#[test]
fn evidence_selection_uses_logical_item_ids_and_validates_the_saved_inventory() -> Result<()> {
    let mut body = Vec::new();
    for index in [231, 816] {
        integers(&mut body, &[1, index]);
        body.push(0x0c);
    }
    call(&mut body, &[46, 29]);
    integers(&mut body, &[18]);
    body.push(0x0e);
    body.extend(b"\x0bAnswer\0");
    call(&mut body, &[3, 22]);
    let script = scenario(body)?;
    let lib = Library::load(Module::parse("SYNTHETIC.LIB", vec![0; 9])?)?;
    let scene = Scene {
        background: "silky/layer/ROOM.AKB".into(),
        ..Default::default()
    };
    let mut room = Room::enter(&script, &lib, &scene)?;
    assert_eq!(room.wait, Wait::Evidence([false, true, false, false, true]));
    assert_eq!(room.vm.arguments(), &[Value::Int(46)]);
    for invalid in [None, Some(0), Some(1), Some(4), Some(6), Some(100)] {
        assert!(room.reply(&script, &lib, invalid).is_err());
    }
    let saved = room.checkpoint()?;
    for answer in [2, 5] {
        let mut restored = Room::decode_checkpoint(&saved)?;
        restored.validate(&script, &lib)?;
        restored.reply(&script, &lib, Some(answer))?;
        assert_eq!(restored.vm.vars.global_int(18)?, answer);
        assert_eq!(restored.wait, Wait::Message);
        assert_eq!(restored.vm.arguments(), &[Value::Int(3)]);
    }
    let mut corrupt = Room::decode_checkpoint(&saved)?;
    corrupt.wait = Wait::Evidence([true; 5]);
    assert!(corrupt.validate(&script, &lib).is_err());
    let mut empty = Vec::new();
    call(&mut empty, &[46, 29]);
    assert!(Room::enter(&scenario(empty)?, &lib, &scene).is_err());
    Ok(())
}

#[test]
fn evidence_presentation_consumes_its_own_stack_and_keeps_save_locked() -> Result<()> {
    let mut body = Vec::new();
    call(&mut body, &[4, 0, 47, 29]);
    call(&mut body, &[5, 0, 1, 47, 29]); // right, left, paired
    call(&mut body, &[-1, 3, 1, 47, 29]); // paired call with one visible card
    body.extend(b"\x0bDone\0");
    call(&mut body, &[3, 22]);
    let script = scenario(body)?;
    let lib = Library::load(Module::parse("SYNTHETIC.LIB", vec![0; 9])?)?;
    let mut room = Room::enter(&script, &lib, &Scene::default())?;
    let positions = [
        vec![(435, [410, 1034])],
        vec![(210, [0, 624]), (640, [820, 1034])],
        vec![(435, [0, 1034])],
    ];
    for tiles in positions {
        assert!(room.checkpoint().is_err());
        assert!(room.reply(&script, &lib, None).is_err());
        let Wait::EvidenceCards(cards) = &mut room.wait else {
            bail!("missing evidence display")
        };
        assert_eq!(cards.tiles().collect::<Vec<_>>(), tiles);
        for tick in 0..=152 {
            if tick <= 12 || tick >= 140 {
                assert_eq!(cards.opacity(), (255 * tick.min(152 - tick) / 12) as u8);
            } else {
                assert_eq!(cards.opacity(), 255);
            }
            assert_eq!(cards.finished(), tick == 152);
            cards.advance(false);
        }
        room.reply(&script, &lib, None)?;
    }
    assert_eq!(room.wait, Wait::Message);
    Ok(())
}

#[test]
fn library_shutdown_stops_five_effects_and_three_voices_with_matching_stack_depths() -> Result<()> {
    let lib = Library::load(Module::parse("SYNTHETIC.LIB", vec![0; 9])?)?;
    for steps in [None, Some(32), Some(300)] {
        let mut body = Vec::new();
        let mut expected = Vec::new();
        for (service, count) in [(16, 5), (18, 3)] {
            for lane in 0..count {
                if let Some(value) = steps {
                    call(&mut body, &[lane, value, 3, service]);
                } else {
                    call(&mut body, &[lane, 2, service]);
                }
                let lane = lane as u8;
                let fade_steps = steps.map(|value| value as u32);
                expected.push(if service == 16 {
                    Wait::StopEffect {lane, fade_steps}
                } else {
                    Wait::StopVoice {lane, fade_steps}
                });
            }
        }
        body.extend(b"\x0bAfter shutdown\0");
        call(&mut body, &[3, 22]);
        let script = scenario(body)?;
        let mut room = Room::enter(&script, &lib, &Scene::default())?;
        for wait in expected {
            assert_eq!(room.wait, wait);
            room.reply(&script, &lib, None)?;
        }
        assert_eq!(room.wait, Wait::Message);
        assert_eq!(room.vm.arguments(), &[Value::Int(3)]);
    }
    for (service, invalid) in [(16, 5), (18, 3)] {
        for args in [vec![invalid, 2, service], vec![invalid, 32, 3, service], vec![1, -1, 3, service]] {
            let mut body = Vec::new();
            call(&mut body, &args);
            body.extend(b"\x0bRejected\0");
            call(&mut body, &[3, 22]);
            assert!(Room::enter(&scenario(body)?, &lib, &Scene::default()).is_err());
        }
    }
    Ok(())
}

#[test]
fn background_voice_runs_beside_the_message_and_stops_on_its_own_lane() -> Result<()> {
    let mut body = Vec::new();
    integers(&mut body, &[0]);
    body.extend(b"\x33kt_x0001_bc.ogg\0");
    call(&mut body, &[0, 961, 29]);
    integers(&mut body, &[0]);
    body.extend(b"\x33kt_b0002.ogg\0");
    call(&mut body, &[5, 18]);
    body.extend(b"\x0bMixed\0");
    call(&mut body, &[3, 22]);
    for lane in [0, 1] {
        call(&mut body, &[lane, 1, 961, 29]);
    }
    body.extend(b"\x0bStopped\0");
    call(&mut body, &[3, 22]);
    let script = scenario(body)?;
    let lib = Library::load(Module::parse("SYNTHETIC.LIB", vec![0; 9])?)?;
    let room = Room::enter(&script, &lib, &Scene::default())?;
    assert_eq!(room.wait, Wait::Message);
    assert_eq!(room.background_voices, [(0, Some("silky/voice/KT_X0001_BC.OGG".into()))]);
    assert_eq!(room.page.as_ref().unwrap().voice.as_deref(), Some("silky/voice/KT_B0002.OGG"));
    let mut restored = Room::decode_checkpoint(&room.checkpoint()?)?;
    // A command is an edge, not a loop that starts again on restore.
    assert!(restored.background_voices.is_empty());
    restored.reply(&script, &lib, None)?;
    assert_eq!(restored.background_voices, [(0, None), (1, None)]);
    assert_eq!(restored.wait, Wait::Message);
    assert!(restored.page.unwrap().voice.is_none());
    for args in [[2, 1, 961, 29], [0, 2, 961, 29]] {
        let mut invalid = Vec::new();
        call(&mut invalid, &args);
        assert!(Room::enter(&scenario(invalid)?, &lib, &Scene::default()).is_err());
    }
    Ok(())
}

#[test]
fn direct_voice_and_effect_status_do_not_replace_the_next_page_voice() -> Result<()> {
    let mut body = Vec::new();
    integers(&mut body, &[0]);
    body.extend(b"\x33direct.ogg\0");
    call(&mut body, &[1, 18]);
    for (lane, key) in [(0, 20), (4, 21)] {
        call(&mut body, &[lane, 7, 16]);
        integers(&mut body, &[key]);
        body.push(0x0c);
    }
    body.extend(b"\x0bNext\0");
    call(&mut body, &[3, 22]);
    let script = scenario(body)?;
    let lib = Library::load(Module::parse("SYNTHETIC.LIB", vec![0; 9])?)?;
    let mut room = Room::enter(&script, &lib, &Scene::default())?;
    assert_eq!(room.wait, Wait::PlayVoice("silky/voice/DIRECT.OGG".into()));
    room.reply(&script, &lib, None)?;
    for (lane, busy) in [(0, 0), (4, 1)] {
        assert_eq!(room.wait, Wait::EffectPlaying(lane));
        assert!(room.reply(&script, &lib, Some(2)).is_err());
        room.reply(&script, &lib, Some(busy))?;
    }
    assert_eq!([20, 21].map(|n| room.vm.vars.byte(n)), [0, 1]);
    assert_eq!(room.wait, Wait::Message);
    assert!(room.page.unwrap().voice.is_none());
    Ok(())
}

#[test]
fn canvas_effect_admits_both_starts_and_clears_on_release() -> Result<()> {
    let lib = Library::load(Module::parse("SYNTHETIC.LIB", vec![0; 9])?)?;
    for style in [2, 3] {
        let mut body = Vec::new();
        call(&mut body, &[style, 0, 1001, 29]);
        body.extend(b"\x0bFirst\0");
        call(&mut body, &[3, 22]);
        call(&mut body, &[3, 0, 1001, 29]);
        body.extend(b"\x0bSecond\0");
        call(&mut body, &[3, 22]);
        call(&mut body, &[1, 1001, 29]);
        body.extend(b"\x0bThird\0");
        call(&mut body, &[3, 22]);
        let script = scenario(body)?;
        let mut room = Room::enter(&script, &lib, &Scene::default())?;
        let first = room.canvas_effect.as_mut().context("missing initial effect")?;
        assert_eq!(first.waves, style == 3);
        first.tick(0);
        first.tick(16);
        let pulse = first.pulse();
        room.reply(&script, &lib, None)?;
        let upgraded = room.canvas_effect.as_ref().context("missing upgraded effect")?;
        assert!(upgraded.waves);
        assert_eq!(upgraded.pulse(), pulse);
        room.reply(&script, &lib, None)?;
        assert_eq!(room.wait, Wait::Message);
        assert!(room.canvas_effect.is_none());
    }
    let mut invalid = Vec::new();
    call(&mut invalid, &[99, 0, 1001, 29]);
    let error = Room::enter(&scenario(invalid)?, &lib, &Scene::default())
        .err().context("unknown style completed")?.to_string();
    assert!(error.contains("SYNTHETIC.MES") && error.contains("1001"), "{error}");
    Ok(())
}

#[test]
fn immediate_bgm_stop_clears_the_song_and_requests_zero_fade() -> Result<()> {
    let lib = Library::load(Module::parse("SYNTHETIC.LIB", vec![0; 9])?)?;
    let mut body = Vec::new();
    call(&mut body, &[0, 2, 15]);
    body.extend(b"\x0bAfter stop\0");
    call(&mut body, &[3, 22]);
    let scene = Scene { music: Some(14), ..Scene::default() };
    let room = Room::enter(&scenario(body)?, &lib, &scene)?;
    assert_eq!(room.wait, Wait::Message);
    assert_eq!(room.scene.music, None);
    assert_eq!(room.music_commands.last(), Some(&MusicCommand::FadeOut(0)));
    Ok(())
}
