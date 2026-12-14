use super::*;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
};

fn path(key: &str) -> Result<PathBuf> {
    std::env::var_os(key)
        .map(PathBuf::from)
        .with_context(|| format!("set {key}"))
}

#[test]
fn committing_a_gallery_preload_does_not_replace_the_displayed_surface() -> Result<()> {
    use message_services::call;
    let mut body = Vec::new();
    body.extend(b"\x33insert.akb\0");
    call(&mut body, &[10, 12, 29]);
    call(&mut body, &[11, 12, 29]);
    let (mut room, script, library) = flash_script(body)?;
    assert!(matches!(room.wait, Wait::PrepareCutInLayer(_)));
    assert!(room.gallery_requests.is_empty());
    room.reply(&script, &library, None)?;
    assert_eq!(room.wait, Wait::Message);
    assert_eq!(room.gallery_requests, ["silky/layer/INSERT.AKB"]);
    assert!(room.preloaded_background.is_none());
    assert!(room.pending_background.is_none());
    assert_eq!(room.scene.background, "silky/layer/OLD.AKB");
    Ok(())
}

#[test]
fn consecutive_rule_masks_roll_independently_and_reset_when_accelerated() -> Result<()> {
    use crate::room::display_flash::Sample;
    use message_services::call;
    for (mode, op, speed, channels) in [
        (
            2,
            4,
            0,
            &[
                "red", "red", "green", "red", "red", "red", "red", "blue", "alpha", "red",
            ][..],
        ),
        (2, 4, 1, &["red"; 5][..]),
        (
            3,
            2,
            0,
            &["red", "red", "red", "blue", "alpha", "red", "red"][..],
        ),
    ] {
        let mut body = Vec::new();
        call(&mut body, &[mode, op, 1002, 29]);
        let (mut room, _, _) = flash_script(body)?;
        let mut clock = crate::motion::EffectClock::default();
        for (i, expected) in channels.iter().enumerate() {
            room.advance_flash(&mut clock, (i as u64 * 1000).div_ceil(60), speed, false)?;
            let Wait::DisplayFlash(flash) = room.wait else {
                bail!("missing pulse")
            };
            let Sample::Pulse {
                slot,
                threshold,
                subtract,
                ..
            } = flash.sample()
            else {
                bail!("missing pulse sample")
            };
            let (channel, offset) = flash.rule_channel(slot, threshold);
            assert_eq!(channel, *expected);
            assert_eq!(offset, if channel == "red" { threshold } else { 255 });
            if channel == "alpha" || channel == "blue" {
                assert_eq!(subtract, op == 4);
            }
        }
    }
    Ok(())
}

#[test]
fn rolling_pair_mask_retains_partial_bytes_until_the_surface_handoff() -> Result<()> {
    use crate::room::display_flash::{Sample, pair_mask_table};
    use message_services::call;
    let table = pair_mask_table();
    // Probe both sides of each native band boundary. Rule 101 was last
    // updated at 307, rule 102 at 409 and rule 204 at 512.
    assert_eq!(table[101], [101, 15, 49, 49]);
    assert_eq!(table[102], [102, 16, 0, 0]);
    assert_eq!(table[169], [169, 83, 15, 15]);
    assert_eq!(table[170], [170, 0, 16, 16]);
    assert_eq!(table[203], [203, 0, 49, 49]);
    assert_eq!(table[204], [204, 0, 50, 0]);
    assert_eq!(table[255], [255, 0, 101, 0]);
    let mut body = b"\x33next.akb\0".to_vec();
    call(&mut body, &[0, 12, 29]);
    call(&mut body, &[0, 4, 1002, 29]);
    let (mut room, _, _) = flash_script(body)?;
    let mut clock = crate::motion::EffectClock::default();
    for tick in [1_u64, 3, 4, 5, 6, 7] {
        room.advance_flash(&mut clock, ((tick - 1) * 1000).div_ceil(60), 0, false)?;
        let Wait::DisplayFlash(flash) = room.wait else {
            bail!("missing paired rules")
        };
        if let Sample::PairedRules { thresholds } = flash.sample() {
            let channels = [0, 1].map(|slot| flash.rule_channel(slot, thresholds[slot]));
            assert_eq!(
                channels,
                match tick {
                    1 => [("red", 170), ("red", 102)],
                    3 => [("green", 255), ("red", 307)],
                    4 => [("red", 512), ("blue", 255)],
                    5 => [("red", 512), ("alpha", 255)],
                    _ => bail!("unexpected rule duration"),
                }
            );
        }
        if tick == 6 {
            assert_eq!(
                flash.full_pair(),
                Some(["silky/layer/EFF02.AKB", "silky/layer/HG011100_02.AKB"])
            );
            assert_eq!(room.scene.background, "silky/layer/NEXT.AKB");
            assert_eq!(room.flash_surface()?, "silky/layer/OLD.AKB");
        } else {
            assert!(flash.full_pair().is_none());
            assert!(room.staged_background.is_none());
        }
    }
    assert_eq!(
        flash_sample(&room)?,
        Sample::Fade {
            asset: "silky/layer/HG011100_02.AKB",
            opacity: 252
        }
    );
    Ok(())
}

#[test]
fn paired_flash_keeps_surface_zero_until_both_rules_have_finished() -> Result<()> {
    use crate::room::display_flash::Sample;
    use message_services::call;
    let mut body = Vec::new();
    body.extend(b"\x33next.akb\0");
    call(&mut body, &[10, 12, 29]);
    call(&mut body, &[11, 12, 29]);
    body.extend(b"\x33next.akb\0");
    call(&mut body, &[0, 12, 29]);
    call(&mut body, &[0, 4, 1002, 29]);
    call(&mut body, &[2, 2, 1002, 29]);
    let (mut room, script, library) = flash_script(body)?;
    assert!(matches!(room.wait, Wait::PrepareCutInLayer(_)));
    room.reply(&script, &library, None)?;
    assert!(room.checkpoint().is_err());
    assert!(room.reply(&script, &library, None).is_err());
    assert_eq!(room.gallery_requests, ["silky/layer/NEXT.AKB"]);
    let mut clock = crate::motion::EffectClock::default();
    for tick in 0..=70_u64 {
        if tick != 0 {
            let now = ((tick - 1) * 1000).div_ceil(60);
            assert!(room.advance_flash(&mut clock, now, 0, false)?);
            assert!(!room.advance_flash(&mut clock, now, 0, false)?);
        }
        let Wait::DisplayFlash(flash) = room.wait else {
            bail!("missing paired rules")
        };
        if tick < 6 {
            assert_eq!(room.scene.background, "silky/layer/OLD.AKB");
            assert_eq!(
                room.requested_rule(0),
                Some((RuleMask::full(305), "silky/layer/EFF02.AKB"))
            );
            assert_eq!(
                room.requested_rule(1),
                Some((RuleMask::full(35), "silky/layer/HG011100_02.AKB"))
            );
            let thresholds = [
                [0, 0],
                [170, 102],
                [341, 204],
                [512, 307],
                [512, 409],
                [512, 512],
            ][tick as usize];
            assert_eq!(flash.sample(), Sample::PairedRules { thresholds });
        } else {
            assert_eq!(room.scene.background, "silky/layer/NEXT.AKB");
            assert!(room.pending_background.is_none());
            assert!(room.requested_rule(0).is_none() && room.requested_rule(1).is_none());
            let opacity = 255 - (255 * (tick - 6) / 64) as u8;
            assert_eq!(
                flash.sample(),
                Sample::Fade {
                    asset: "silky/layer/HG011100_02.AKB",
                    opacity
                }
            );
        }
        assert_eq!(flash.finished(), tick == 70);
    }
    room.reply(&script, &library, None)?;
    for tick in 1..=10_u64 {
        room.advance_flash(
            &mut clock,
            2000 + ((tick - 1) * 1000).div_ceil(60),
            0,
            false,
        )?;
        let Wait::DisplayFlash(flash) = room.wait else {
            bail!("missing expanding layer")
        };
        let step = tick.saturating_sub(2);
        let scale = 1.0 + 3.0 * step as f32 / 8.0;
        let opacity = 255 - (255 * step / 8) as u8;
        assert_eq!(flash.sample(), Sample::Expanding { scale, opacity });
        assert_eq!(flash.finished(), tick == 10);
    }
    room.reply(&script, &library, None)?;
    assert_eq!(room.wait, Wait::Message);
    assert_eq!(room.scene.background, "silky/layer/NEXT.AKB");
    Ok(())
}

fn flash_script(mut body: Vec<u8>) -> Result<(Room, Module, Library)> {
    body.extend(b"\x0bDone\0");
    message_services::call(&mut body, &[3, 22]);
    let script = message_services::scenario(body)?;
    let library = Library::load(Module::parse("SYNTHETIC.LIB", vec![0; 9])?)?;
    let scene = Scene {
        background: "silky/layer/OLD.AKB".into(),
        ..Scene::default()
    };
    Ok((Room::enter(&script, &library, &scene)?, script, library))
}

#[test]
fn rule_cover_holds_black_until_the_following_plain_reveal() -> Result<()> {
    use message_services::call;
    let mut body = Vec::new();
    call(&mut body, &[128, 61, 0, 2, 20]);
    call(&mut body, &[128, 1, 20]);
    let (mut room, script, library) = flash_script(body)?;
    assert_eq!(room.requested_rule(0), Some((RuleMask::full(61), "silky/layer/BLACK.AKB")));
    assert_eq!(room.cover_rule_offset(), Some(0));
    for (tick, expected) in [(1, 4), (64, 258), (128, 512)] {
        let Wait::Cover { step, .. } = &mut room.wait else { panic!() };
        *step = tick;
        assert_eq!(room.cover_rule_offset(), Some(expected));
    }
    room.reply(&script, &library, None)?;
    assert!(room.requested_rule(0).is_none());
    assert_eq!(room.cover_color(), Some([0, 0, 0, 255]));
    let Wait::Cover { step, reveal: true, .. } = &mut room.wait else { panic!() };
    *step = 128;
    room.reply(&script, &library, None)?;
    assert_eq!(room.cover_color(), None);
    assert_eq!(room.wait, Wait::Message);
    Ok(())
}

#[test]
fn movie_and_effect_flags_protect_each_task_only_at_its_start() -> Result<()> {
    use message_services::call;
    let mut body = Vec::new();
    call(&mut body, &[2, 2, 1002, 29]);
    let (mut room, _, _) = flash_script(body)?;
    for (speed, expected) in [(0, 129), (1, 64), (2, 1)] {
        room.display_speed = speed;
        room.vm.vars.set_global_int(55, 0x800);
        assert_eq!(room.effective_display_steps(129), expected);
        assert_eq!(room.effective_display_steps(1), 1);
        room.vm.vars.set_global_int(55, 0x4800);
        assert_eq!(room.effective_display_steps(129), 129);
    }
    let mut clock = crate::motion::EffectClock::default();
    room.advance_flash(&mut clock, 0, 2, false)?;
    room.vm.vars.set_global_int(55, 0x800);
    room.advance_flash(&mut clock, 33, 2, false)?;
    assert_eq!(
        flash_sample(&room)?,
        crate::room::display_flash::Sample::Expanding {
            scale: 1.0,
            opacity: 255
        }
    );
    room.advance_flash(&mut clock, 34, 2, false)?;
    assert_eq!(
        flash_sample(&room)?,
        crate::room::display_flash::Sample::Expanding {
            scale: 1.375,
            opacity: 224
        }
    );
    Ok(())
}

#[test]
fn dismissing_absent_objects_preserves_the_scene_and_creators_still_fail() -> Result<()> {
    use message_services::call;
    let mut body = Vec::new();
    call(&mut body, &[16, 0, 3, 13, 29]);
    call(&mut body, &[2, 13, 29]);
    let (room, _, _) = flash_script(body)?;
    assert_eq!(room.scene.background, "silky/layer/OLD.AKB");
    let mut create = Vec::new();
    call(&mut create, &[0, 13, 29]);
    assert!(flash_script(create).is_err());
    Ok(())
}

fn flash_sample(room: &Room) -> Result<crate::room::display_flash::Sample> {
    let Wait::DisplayFlash(flash) = room.wait else {
        bail!("not in a flash")
    };
    Ok(flash.sample())
}

#[test]
fn flash_replacement_holds_surface_zero_and_only_a_still_visible_caption() -> Result<()> {
    use message_services::call;
    for (op, hide, immediate) in [(2, false, true), (4, true, true), (4, true, false)] {
        let mut body = b"\x0bBefore\0".to_vec();
        call(&mut body, &[3, 22]);
        if hide {
            call(&mut body, &[0, 2, 2]);
        }
        body.extend(b"\x32\0\0\0\0\x33sound.wav\0");
        call(&mut body, &[1, 16]);
        call(&mut body, &[2, op, 1002, 29]);
        if !immediate {
            call(&mut body, &[0, 2, 2]);
        }
        body.extend(b"\x33after.akb\0");
        call(&mut body, &[0, 12, 29]);
        call(&mut body, &[1, 2, 0, 0, 6, 720, 1280, 0, 0, 3, 19]);
        call(&mut body, &[2, 12, 29]);
        call(&mut body, &[16, 3, 12, 29]);
        let (mut room, script, library) = flash_script(body)?;
        assert_eq!(room.wait, Wait::Message);
        let before = room.page.as_ref().unwrap().text.clone();
        room.reply(&script, &library, None)?;
        if hide {
            assert_eq!(room.wait, Wait::Frame);
            room.reply(&script, &library, None)?;
        }
        assert!(matches!(room.wait, Wait::PlayEffect { .. }));
        assert_eq!(room.effect_page().is_some(), !hide);
        room.reply(&script, &library, None)?;
        assert!(room.page.is_none() && room.message_key().is_none());
        assert_eq!(room.effect_page().is_some(), !hide);
        room.advance_flash(&mut crate::motion::EffectClock::default(), 0, 0, true)?;
        room.reply(&script, &library, None)?;
        if immediate {
            assert_eq!(room.presentation_fade(), Some(("silky/layer/AFTER.AKB", 0)));
            assert_eq!(room.scene.background, "silky/layer/OLD.AKB");
            assert_eq!(room.effect_page().map(|page| &page.text), (!hide).then_some(&before));
            assert!(room.page.is_none() && room.message_key().is_none());
            let Wait::PresentationFade { step, steps } = &mut room.wait else { panic!() };
            assert_eq!(*steps, 16);
            *step = 8;
            assert_eq!(room.presentation_fade(), Some(("silky/layer/AFTER.AKB", 127)));
            if let Wait::PresentationFade { step, steps } = &mut room.wait {
                *step = *steps;
            }
        } else {
            assert_eq!(room.wait, Wait::Frame);
        }
        room.reply(&script, &library, None)?;
        assert_eq!(room.wait, Wait::Message);
        assert!(room.effect_page().is_none());
        assert_eq!(room.scene.background, "silky/layer/AFTER.AKB");
    }
    Ok(())
}

#[test]
fn flash_offset_and_split_pulses_have_distinct_exit_rules() -> Result<()> {
    use crate::room::display_flash::Sample::Pulse;
    use message_services::call;
    let mut body = b"\x32\x00\x00\x00\x02\x33cut.akb\0".to_vec();
    call(&mut body, &[1, 19]);
    call(&mut body, &[0, 999, 29]);
    call(&mut body, &[3, 999, 29]);
    call(&mut body, &[3, 999, 29]);
    call(&mut body, &[3, 2, 1002, 29]);
    call(&mut body, &[2, 4, 1002, 29]);
    let (mut room, script, library) = flash_script(body)?;
    assert!(matches!(room.wait, Wait::LoadCutInSurface(_)));
    room.cut_in_surface_bounds = Some([2, 3, 4, 5]);
    room.reply(&script, &library, None)?;
    assert_eq!(
        room.wait,
        Wait::CutIn {
            entering: true,
            step: 0
        }
    );
    room.wait = Wait::CutIn {
        entering: true,
        step: 8,
    };
    room.reply(&script, &library, None)?;
    assert!(room.cut_in_layer.is_none() && room.cut_in_layer_bounds.is_none());
    assert_eq!(room.cut_in_surface.as_deref(), Some("silky/layer/CUT.AKB"));
    assert_eq!(
        room.requested_rule(0),
        Some((RuleMask::full(19), "silky/layer/EFF05.AKB"))
    );
    let mut clock = crate::motion::EffectClock::default();
    for (step, threshold, subtract) in [
        (1_u64, 102, false),
        (11, 512, false),
        (12, 0, true),
        (35, 512, true),
    ] {
        room.advance_flash(&mut clock, ((step - 1) * 1000).div_ceil(60), 0, false)?;
        assert_eq!(
            flash_sample(&room)?,
            Pulse {
                slot: 0,
                y: 60,
                threshold,
                subtract
            }
        );
    }
    assert!(room.reply(&script, &library, None).is_err());
    room.advance_flash(&mut clock, 584, 0, false)?;
    room.reply(&script, &library, None)?;
    assert_eq!(
        room.requested_rule(0),
        Some((RuleMask::full(311), "silky/layer/EFF08.AKB"))
    );
    assert_eq!(
        room.requested_rule(1),
        Some((RuleMask::full(34), "silky/layer/EFF08.AKB"))
    );
    room.advance_flash(&mut clock, 900, 1, false)?;
    assert_eq!(
        flash_sample(&room)?,
        Pulse {
            slot: 0,
            y: 0,
            threshold: 512,
            subtract: false
        }
    );
    room.advance_flash(&mut clock, 917, 1, false)?;
    assert_eq!(
        flash_sample(&room)?,
        Pulse {
            slot: 1,
            y: 0,
            threshold: 0,
            subtract: true
        }
    );
    room.advance_flash(&mut clock, 967, 1, false)?;
    room.reply(&script, &library, None)?;
    assert_eq!(room.wait, Wait::Message);
    assert_eq!(room.scene.background, "silky/layer/OLD.AKB");
    Ok(())
}

#[test]
fn flash_leading_pulse_and_pair_share_one_vm_wait_even_when_cancelled() -> Result<()> {
    use crate::room::display_flash::Sample;
    use message_services::call;
    let mut body = Vec::new();
    call(&mut body, &[5, 1002, 29]);
    assert!(flash_script(body).is_err());
    let mut body = b"\x33next.akb\0".to_vec();
    call(&mut body, &[0, 12, 29]);
    call(&mut body, &[5, 1002, 29]);
    for cancel in [true, false] {
        let (mut room, script, library) = flash_script(body.clone())?;
        let mut clock = crate::motion::EffectClock::default();
        assert_eq!(
            room.requested_rule(0),
            Some((RuleMask::full(19), "silky/layer/EFF05.AKB"))
        );
        room.advance_flash(&mut clock, 0, 0, false)?;
        room.advance_flash(&mut clock, 300, 0, false)?;
        room.advance_flash(&mut clock, 584, 0, cancel)?;
        if !cancel {
            assert!(room.reply(&script, &library, None).is_err());
            assert_eq!(room.scene.background, "silky/layer/OLD.AKB");
            assert_eq!(
                room.requested_rule(0),
                Some((RuleMask::full(311), "silky/layer/EFF08.AKB"))
            );
            assert_eq!(
                room.requested_rule(1),
                Some((RuleMask::full(34), "silky/layer/EFF09.AKB"))
            );
            room.advance_flash(&mut clock, 2000, 0, false)?;
            room.advance_flash(&mut clock, 2084, 0, false)?;
            assert_eq!(
                flash_sample(&room)?,
                Sample::Fade {
                    asset: "silky/layer/EFF09.AKB",
                    opacity: 255
                }
            );
            assert_eq!(room.scene.background, "silky/layer/NEXT.AKB");
            room.advance_flash(&mut clock, 3150, 0, false)?;
        }
        room.reply(&script, &library, None)?;
        assert_eq!(room.wait, Wait::Message);
        assert_eq!(room.scene.background, "silky/layer/NEXT.AKB");
        assert!(room.pending_background.is_none() && room.staged_background.is_none());
    }
    Ok(())
}

#[test]
fn flash_delayed_rise_preserves_surface_two_across_preloads_and_releases_six() -> Result<()> {
    use crate::room::display_flash::Sample::Rise;
    use message_services::call;
    let mut body = b"\x33next.akb\0".to_vec();
    call(&mut body, &[0, 12, 29]);
    call(&mut body, &[1, 2, 0, 0, 6, 720, 1280, 0, 0, 3, 19]);
    body.extend(b"\x33other.akb\0");
    call(&mut body, &[10, 12, 29]);
    call(&mut body, &[11, 12, 29]);
    call(&mut body, &[6, 1002, 29]);
    for speed in [0, 2] {
        let (mut room, script, library) = flash_script(body.clone())?;
        room.reply(&script, &library, None)?;
        assert_eq!(room.flash_surface()?, "silky/layer/NEXT.AKB");
        assert_eq!(
            room.requested_rule(0),
            Some((RuleMask::full(45), "silky/layer/HG011400_02.AKB"))
        );
        let mut clock = crate::motion::EffectClock::default();
        room.advance_flash(&mut clock, 0, speed, false)?;
        if speed == 0 {
            for (step, first, threshold, surface) in [
                (64_u64, 127, 0, 0),
                (160, 255, 0, 0),
                (161, 255, 93, 0),
                (184, 255, 512, 0),
                (185, 255, 512, 3),
                (311, 255, 512, 255),
            ] {
                room.advance_flash(&mut clock, ((step - 1) * 1000).div_ceil(60), speed, false)?;
                assert_eq!(
                    flash_sample(&room)?,
                    Rise {
                        first,
                        threshold,
                        surface
                    }
                );
                assert_eq!(room.scene.background, "silky/layer/OLD.AKB");
                assert!(room.reply(&script, &library, None).is_err());
            }
            room.advance_flash(&mut clock, 5184, speed, false)?;
        }
        assert!(room.requested_rule(0).is_none() && room.flash_surface().is_err());
        room.reply(&script, &library, None)?;
        assert_eq!(room.wait, Wait::Message);
        assert_eq!(room.scene.background, "silky/layer/NEXT.AKB");
    }
    Ok(())
}

#[test]
fn staff_main_input_policy_migrates_once_and_preserves_script_changes() -> Result<()> {
    let (mut room, _, _) = flash_script(Vec::new())?;
    room.scenario = crate::profile::scenarios::OPENING.into();
    room.initialize_main_flags(true)?;
    assert_eq!(room.vm.vars.global_int(55)?, 0x88c);
    assert_eq!(room.movie_controls()?, (true, true));

    // A pre-policy SK02 from a blocked wait can have bit 7 clear. Preserve
    // both that state and the unrelated dialogue and skip controls.
    room.main_flags_initialized = false;
    room.vm.vars.set_global_int(55, 0x4200);
    let legacy = room.checkpoint()?;
    let mut migrated = Room::decode_checkpoint(&legacy)?;
    assert_eq!(migrated.vm.vars.global_int(55)?, 0x4a0c);
    assert_eq!(migrated.movie_controls()?, (true, false));
    migrated.vm.vars.set_global_int(55, 0x420c);
    let modern = migrated.checkpoint()?;
    let restored = Room::decode_checkpoint(&modern)?;
    assert_eq!(restored.vm.vars.global_int(55)?, 0x420c);
    assert_eq!(restored.movie_controls()?, (false, false));
    assert_eq!(restored.checkpoint()?, modern);
    Ok(())
}

#[test]
fn staff_logo_scroll_and_natural_completion_use_the_elapsed_clock() -> Result<()> {
    use crate::room::staff::StaffFrame::{Logo, Roll};
    use message_services::call;
    for (mode, color, track, asset) in [
        (0, 0, 22, "silky/layer/STAFF01B.AKB"),
        (1, 255, 24, "silky/layer/STAFF01A.AKB"),
    ] {
        let mut body = Vec::new();
        call(&mut body, &[mode, 990, 29]);
        body.extend(b"\x32\x00\x00\x00\x12\x0e");
        call(&mut body, &[4000, 0, 26]);
        body.extend(b"\x33next.akb\0");
        call(&mut body, &[0, 12, 29]);
        let (mut room, script, library) = flash_script(body)?;
        assert_eq!(room.wait, Wait::Staff);
        assert!(room.checkpoint().is_err() && room.reply(&script, &library, Some(0)).is_err());
        assert_eq!(room.scene.music, Some(track));
        assert_eq!(room.music_commands, [MusicCommand::Play(track)]);
        for (ms, alpha) in [
            (0, 255),
            (1033, 255),
            (2033, 128),
            (3033, 0),
            (8033, 0),
            (10533, 127),
        ] {
            let (_, result) = room.advance_staff(ms, true)?;
            assert_eq!(result, None);
            assert_eq!(
                room.staff.unwrap().frame(),
                Logo {
                    cover: [color, color, color, alpha]
                }
            );
            assert_eq!(room.advance_staff(ms, false)?, (false, None));
        }
        for (ms, y) in [(13033, 680), (60017, -840), (106999, -2359)] {
            assert_eq!(room.advance_staff(ms, false)?.1, None);
            assert_eq!(room.staff.unwrap().frame(), Roll { asset, y });
        }
        assert_eq!(room.advance_staff(110000, false)?.1, Some(0));
        assert!(room.reply(&script, &library, Some(1)).is_err());
        room.reply(&script, &library, Some(0))?;
        assert_eq!(room.vm.vars.global_int(18)?, 0);
        assert_eq!(room.wait, Wait::Delay(4000));
        assert_eq!(room.staff.unwrap().frame(), Roll { asset, y: -2360 });
        room.reply(&script, &library, None)?;
        assert_eq!(room.wait, Wait::Message);
        assert!(room.staff.is_none());
    }
    Ok(())
}

#[test]
fn movie_runs_under_cover_before_join_and_close_allows_an_empty_slot() -> Result<()> {
    use message_services::call;
    let mut body = Vec::new();
    call(&mut body, &[0, 0, 0, 20]);
    body.extend(b"\x33transition.vsd\0");
    call(&mut body, &[0, 23]);
    call(&mut body, &[128, 1, 20]);
    call(&mut body, &[3, 23]);
    body.extend(b"\x32\x00\x00\x00\x12\x0e");
    call(&mut body, &[2, 23]);
    call(&mut body, &[2, 23]);
    let (mut room, script, library) = flash_script(body)?;
    assert!(matches!(room.wait, Wait::MovieOpen(_)));
    room.vm.vars.set_global_int(54, 12);
    room.vm.vars.set_global_int(55, 0x408c);
    room.reply(&script, &library, None)?;
    assert_eq!(room.vm.vars.global_int(54)?, 0);
    assert_eq!(room.vm.vars.global_int(55)?, 0x608c);
    assert_eq!(room.movie_controls()?, (false, false));
    assert_eq!(room.cover_color(), Some([0, 0, 0, 255]));
    assert!(room.checkpoint().is_err());
    let Wait::Cover { reveal: true, step, steps: 128, .. } = &mut room.wait else {
        bail!("missing movie reveal")
    };
    *step = 128;
    room.reply(&script, &library, None)?;
    assert_eq!(room.cover_color(), None);
    assert_eq!(room.wait, Wait::MovieWait);
    room.reply(&script, &library, Some(0))?;
    assert_eq!(room.vm.vars.global_int(18)?, 0);
    for _ in 0..2 {
        assert_eq!(room.wait, Wait::MovieClose);
        room.reply(&script, &library, None)?;
        assert_eq!(room.vm.vars.global_int(55)?, 0x408c);
    }
    assert_eq!(room.wait, Wait::Message);
    Ok(())
}

#[test]
fn staff_and_movie_cancel_present_the_script_prepared_fade() -> Result<()> {
    use message_services::call;
    for movie in [false, true] {
        let mut body = Vec::new();
        if movie {
            body.extend(b"\x33test.vsd\0");
            call(&mut body, &[0, 23]);
            call(&mut body, &[3, 23]);
        } else {
            call(&mut body, &[0, 990, 29]);
        }
        body.extend(b"\x32\x00\x00\x00\x12\x0e");
        if movie {
            call(&mut body, &[2, 23]);
        }
        body.extend(b"\x33replace.akb\0");
        call(&mut body, &[0, 12, 29]);
        call(&mut body, &[1, 2, 0, 0, 6, 720, 1280, 0, 0, 3, 19]);
        call(&mut body, &[2, 12, 29]);
        call(&mut body, &[128, 3, 12, 29]);
        let (mut room, script, library) = flash_script(body)?;
        if movie {
            room.reply(&script, &library, None)?;
            assert_eq!(room.wait, Wait::MovieWait);
        } else {
            room.vm.vars.set_global_int(55, 0x800);
            assert_eq!(room.advance_staff(30000, true)?.1, Some(1));
        }
        room.reply(&script, &library, Some(1))?;
        if movie {
            assert_eq!(room.wait, Wait::MovieClose);
            room.reply(&script, &library, None)?;
        }
        assert_eq!(room.vm.vars.global_int(18)?, 1);
        assert_eq!(room.staff.is_some(), !movie);
        assert_eq!(
            room.presentation_fade(),
            Some(("silky/layer/REPLACE.AKB", 0))
        );
        assert!(room.reply(&script, &library, None).is_err());
        let Wait::PresentationFade { step, steps } = &mut room.wait else {
            bail!("missing presentation fade")
        };
        assert_eq!((*step, *steps), (0, 128));
        *step = 64;
        assert_eq!(
            room.presentation_fade(),
            Some(("silky/layer/REPLACE.AKB", 127))
        );
        assert_eq!(room.scene.background, "silky/layer/OLD.AKB");
        if let Wait::PresentationFade { step, steps } = &mut room.wait {
            *step = *steps;
        }
        room.reply(&script, &library, None)?;
        assert_eq!(room.wait, Wait::Message);
        assert_eq!(room.scene.background, "silky/layer/REPLACE.AKB");
        assert!(
            room.staff.is_none()
                && room.staged_background.is_none()
                && room.pending_background.is_none()
        );
    }
    Ok(())
}

#[test]
fn spin_owns_the_surface_two_snapshot_and_restarts_only_on_reconstruction() -> Result<()> {
    use message_services::call;
    let mut body = Vec::new();
    call(&mut body, &[5, 0, 1001, 29]);
    call(&mut body, &[8, 0, 1001, 29]);
    body.extend(b"\x33first.akb\0");
    call(&mut body, &[0, 12, 29]);
    call(&mut body, &[7, 0, 1001, 29]);
    body.extend(b"\x33second.akb\0");
    call(&mut body, &[0, 12, 29]);
    body.extend(b"\x0bHold\0");
    call(&mut body, &[3, 22]);
    call(&mut body, &[8, 0, 1001, 29]);
    body.extend(b"\x0bBurst\0");
    call(&mut body, &[3, 22]);
    call(&mut body, &[1, 1001, 29]);
    let (mut room, script, library) = flash_script(body)?;
    assert_eq!(room.wait, Wait::Message);
    assert!(room.lights.is_none() && room.burst.is_none());
    let spin = room.spin.as_mut().context("missing rotation")?;
    assert_eq!(spin.source, "silky/layer/FIRST.AKB");
    spin.advance(15);
    spin.advance(65);
    assert_eq!(spin.angle(), 97);
    let bytes = room.checkpoint()?;
    let mut restored = Room::decode_checkpoint(&bytes)?;
    let effect = restored.spin.as_ref().context("lost rotation on load")?;
    assert_eq!(effect.source, "silky/layer/FIRST.AKB");
    assert_eq!(effect.angle(), 0);
    assert_eq!(restored.checkpoint()?, bytes);
    let mut conflict = Room::decode_checkpoint(&bytes)?;
    conflict.burst = Some(Default::default());
    let error = conflict.validate(&script, &library).unwrap_err();
    assert_eq!(error.to_string(), "conflicting saved surface effects");
    restored.reply(&script, &library, None)?;
    assert!(restored.spin.is_none() && restored.burst.is_some());
    restored.reply(&script, &library, None)?;
    assert_eq!(restored.wait, Wait::Message);
    assert!(restored.spin.is_none() && restored.burst.is_none());
    assert_eq!(restored.scene.background, "silky/layer/OLD.AKB");
    Ok(())
}

// Inputs are ordinary action, hotspot, topic and door IDs. 100 closes the hotspot list.
fn apartment_inputs(main: bool) -> Vec<i32> {
    let room_102 = [2, 1, 2, 2, 1, 2, 1, 2, 2, 1, 2, 1];
    let room_103 = [
        2, 1, 2, 2, 1, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 100, 2, 1, 2, 2, 1, 1, 1, 2, 100,
        3,
    ];
    let room_201 = [2, 1, 1, 2, 2, 1, 2, 1, 1, 2, 2, 1, 2, 1, 2, 2, 1, 2, 1];
    let room_202 = [2, 1, 1, 2, 2, 1, 2, 1, 1, 2, 2, 1, 2, 1, 2, 2, 1, 2, 1, 3];
    let mut inputs = vec![3, if main { 2 } else { 5 }];
    let order = if main { [2, 3, 4, 5] } else { [5, 4, 3, 2] };
    for door in order {
        inputs.push(door);
        inputs.extend_from_slice(match door {
            2 => &room_102,
            3 if main => &room_103,
            3 => &[3][..],
            4 => &room_201,
            5 => &room_202,
            _ => unreachable!(),
        });
    }
    inputs.push(if main { 1 } else { 2 });
    inputs
}

#[test]
#[ignore = "requires the installed chapter scripts, voice cues and an earned chapter checkpoint"]
fn installed_third_chapter_routes() -> Result<()> {
    if std::env::var_os("KIMATEN_R30_INPUT").is_some() {
        let inputs = serde_json::from_slice(&fs::read(path("KIMATEN_R30_INPUT")?)?)?;
        return replay(&path("KIMATEN_R30_START")?, inputs, Chapter::Third(None));
    }
    for (key, count) in [("KIMATEN_R30_MAIN", 0), ("KIMATEN_R30_ALT", 3)] {
        replay(
            &path(key)?,
            apartment_inputs(count == 0),
            Chapter::Third(Some(count)),
        )?;
    }
    Ok(())
}

pub(super) enum Chapter {
    Third(Option<u8>),
    Fourth { history: [u8; 4] },
    FourthEffect,
    FourthMap { label: i32, enabled: [bool; 6] },
    FourthPage { module: &'static str, label: i32, pc: usize },
}

pub(super) fn replay(start: &Path, decisions: Vec<i32>, chapter: Chapter) -> Result<()> {
    let fourth = !matches!(chapter, Chapter::Third(_));
    // An explicit ending replay may cross the original chapter-three test boundary.
    let through_title = matches!(chapter, Chapter::Third(None))
        && std::env::var("KIMATEN_R34_CONTINUE").as_deref() == Ok("1");
    let scripts = path("KIMATEN_SCENE_SCRIPTS")?;
    let cues = path("KIMATEN_ROOM_CUES")?;
    let load = |name: &str| crate::profile::scenarios::installed(name, &scripts);
    let opening = load("01.MES")?;
    let lib = Library::load(Module::parse(
        "LIBLARY.LIB",
        fs::read(scripts.join("LIBLARY.LIB"))?,
    )?)?;
    let voice = |member: &str| {
        let filename = member.strip_prefix("silky/data/").context("bad VO mount")?;
        VoiceTrack::from_bytes(member.to_owned(), &fs::read(cues.join(filename))?)
    };
    let bind = |r: &mut Room| -> Result<()> {
        r.loaded_module = Some(Arc::new(load(&r.scenario)?));
        r.vm.rebind_callers(load)?;
        if let Some(v) = &mut r.voice_track {
            v.bind_source(voice(v.member())?)?;
        }
        r.validate(&opening, &lib)
    };
    let mut room = Room::decode_checkpoint(&fs::read(start)?)?;
    bind(&mut room)?;
    if let Chapter::Third(Some(count)) = chapter {
        assert_eq!(
            (room.scenario.as_str(), room.label(), room.wait_pc()),
            ("03.MES", Some(1), 0x26d)
        );
        assert_eq!(room.vm.vars.byte(101), count);
    }
    let history = |r: &Room| [101, 3102, 3103, 3104].map(|id| r.vm.vars.byte(id));
    if let Chapter::FourthEffect = chapter {
        assert_eq!((room.scenario.as_str(), room.label(), room.wait_pc()), ("04_02.MES", Some(177), 0x13d8f));
        assert!(room.canvas_effect.is_none());
    }
    if let Chapter::Fourth { history: expected } = chapter {
        assert_eq!(history(&room), expected);
        assert_eq!(
            (room.scenario.as_str(), room.label(), room.wait_pc()),
            ("04.MES", Some(1), 0x233)
        );
    }
    let mut nested = false;
    let mut presented_evidence = false;
    let mut busy_effect_once = true;
    let mut polled_cancel = false;
    let mut inputs = decisions.into_iter();
    let out = if let Chapter::FourthMap { label, .. } | Chapter::FourthPage { label, .. } = chapter {
        assert_eq!((room.scenario.as_str(), room.label(), room.wait_pc()), ("04_02.MES", Some(250), 0x167fe));
        std::env::var_os("KIMATEN_R33_SLOTS").map(|root| PathBuf::from(root)
            .join(format!("{}-map-{label}",start.file_stem().unwrap().to_string_lossy())))
    } else if matches!(chapter, Chapter::FourthEffect) {
        std::env::var_os("KIMATEN_R32_SLOTS")
            .map(|root| PathBuf::from(root).join(start.file_stem().unwrap()))
    } else if fourth {
        std::env::var_os("KIMATEN_R31_SLOTS")
            .map(|root| PathBuf::from(root).join(start.file_stem().unwrap()))
    } else {
        std::env::var_os("KIMATEN_R30_SLOTS").map(PathBuf::from)
    };
    let mut log = None;
    if let Some(dir) = &out {
        fs::create_dir_all(dir)?;
        log = Some(fs::File::create(dir.join("waits.jsonl"))?);
    }
    let mut gained = std::collections::BTreeSet::new();
    let mut pages = 0;
    let mut text_presented = false;
    for tick in 0..85000 {
        for resource in room.gallery_requests.drain(..) {
            gained.insert(resource);
        }
        let menu = matches!(
            room.wait,
            Wait::Navigation { .. } | Wait::Action(_) | Wait::Evidence(_) | Wait::Choice { .. } | Wait::Hotspot { .. }
        );
        if menu || matches!(room.wait, Wait::Message) {
            let label = room.label().context("stable wait without a label")?;
            let inner = !fourth && room.scenario == "03_03_103.MES";
            if inner {
                let ctx = room.vm.context();
                let callers = ctx["scenarios"]
                    .as_array()
                    .context("missing scenario stack")?;
                assert_eq!(callers.len(), 2);
                assert_eq!(callers[0][0], "03_03.MES");
                assert_eq!(callers[1][0], "03_03_B-3.MES");
                nested = true;
            }
            if fourth || menu || inner || out.is_some() || room.scenario == "04.MES" {
                let bytes = room.checkpoint()?;
                if let Some(dir) = &out {
                    let diag = room.diagnostics(&opening, &lib);
                    let wait = diag["wait"].as_str().context("unnamed wait")?;
                    fs::write(
                        dir.join(format!("{tick:05}-{}-{label}-{wait}.cursor", room.scenario)),
                        &bytes,
                    )?;
                    writeln!(
                        log.as_mut().unwrap(),
                        "{}",
                        serde_json::json!({"tick":tick,"room":diag,"gallery":gained})
                    )?;
                }
                let mut restored = Room::decode_checkpoint(&bytes)?;
                bind(&mut restored)?;
                assert_eq!(bytes, restored.checkpoint()?);
                room = restored;
            }
            if let Chapter::FourthEffect = chapter {
                assert_eq!(room.scenario, "04_02.MES");
                if room.wait == Wait::Message {
                    let waves = room.canvas_effect.as_ref().map(|effect| effect.waves);
                    match label {
                        177 | 246..=249 => assert_eq!(waves, None),
                        178..=185 => assert_eq!(waves, Some(false)),
                        186..=245 => assert_eq!(waves, Some(true)),
                        250 => {
                            assert_eq!(waves, None);
                            assert!(room.scene.music.is_none());
                            return Ok(());
                        }
                        _ => bail!("unexpected waiting page {label}"),
                    }
                }
            }
            if let Chapter::FourthPage { module, label: end, pc } = chapter
                && room.scenario == module && room.wait == Wait::Message && label == end
            {
                assert_eq!(room.wait_pc(), pc);
                assert!(inputs.next().is_none());
                assert_eq!(room.vm.context()["scenarios"], serde_json::json!([]));
                if module == "05_BAD1.MES" { assert_eq!(room.vm.vars.byte(3105), 1); }
                return Ok(());
            }
            if let Chapter::FourthMap { label: end, enabled: expected } = chapter
                && label == end && room.scenario == "04_03.MES" && inputs.len() == 0
                && let Wait::Navigation { enabled, .. } = &room.wait {
                assert_eq!(*enabled, expected);
                assert_eq!(room.vm.context()["scenarios"], serde_json::json!([]));
                assert!(text_presented);
                return Ok(());
            }
            if let Chapter::Fourth { history: expected } = chapter {
                if room.scenario == "04_02.MES" && label == 177 && room.wait == Wait::Message {
                    assert_eq!(room.wait_pc(), 0x13d8f);
                    assert_eq!(inputs.len(), 0);
                    assert_eq!(history(&room), expected);
                    assert_eq!(room.vm.context()["scenarios"], serde_json::json!([]));
                    let background = if room.vm.vars.byte(807) == 3 {
                        "silky/layer/BG002_02E.AKB"
                    } else {
                        "silky/layer/BG002_02.AKB"
                    };
                    assert_eq!(room.scene.background, background);
                    assert!(gained.contains(background));
                    return Ok(());
                }
            }
            if !through_title && !fourth && room.scenario == "04.MES" && room.wait == Wait::Message {
                assert!(inputs.next().is_none() && pages > 0);
                assert_eq!((label, room.wait_pc()), (1, 0x233));
                assert_eq!(room.vm.context()["scenarios"], serde_json::json!([]));
                if let Chapter::Third(Some(count)) = chapter {
                    assert_eq!(room.vm.vars.byte(101), count);
                    assert_eq!(room.vm.vars.byte(3103), u8::from(count == 0));
                    assert_eq!(room.vm.vars.byte(3104), u8::from(count == 3));
                    assert_eq!(presented_evidence, count == 0);
                    assert_eq!(nested, count == 0);
                    assert!(polled_cancel);
                }
                eprintln!("END {} {label} {:#x}", room.scenario, room.wait_pc());
                return Ok(());
            }
            pages += 1;
        }
        let answer = match &mut room.wait {
            Wait::Action(_)
            | Wait::Evidence(_)
            | Wait::Navigation { .. }
            | Wait::Hotspot { .. }
            | Wait::Choice { .. } => {
                let answer = inputs.next();
                eprintln!(
                    "INPUT {} {} {:#x} {} -> {answer:?}",
                    room.scenario,
                    room.label().unwrap_or(-1),
                    room.wait_pc(),
                    serde_json::to_string(&room.wait)?
                );
                Some(answer.context("missing recorded player input")?)
            }
            Wait::LoadModule(path) => {
                let name = path
                    .strip_prefix("silky/script/")
                    .context("bad story mount")?;
                eprintln!("TRANSFER {} {:#x} {name}", room.scenario, room.vm.pc);
                let module = if path == crate::profile::TITLE_SCRIPT {
                    crate::profile::title_module(fs::read(scripts.join(name))?)?
                } else {
                    load(name)?
                };
                room.module_loaded(&opening, &lib, module)?;
                continue;
            }
            Wait::ReturnTitle(article) => {
                let article = *article;
                assert!(matches!(chapter, Chapter::Third(None)));
                assert_eq!(inputs.len(), 0);
                assert_eq!((room.scenario.as_str(), room.wait_pc()), ("MAIN.MES", 0));
                assert_eq!(room.vm.context()["scenarios"], serde_json::json!([]));
                assert!(room.checkpoint().is_err());
                eprintln!(
                    "RETURN_TITLE article={article} B[3007,3101..3108]={:?} pages={pages}",
                    [3007, 3101, 3102, 3103, 3104, 3105, 3106, 3107, 3108]
                        .map(|flag| room.vm.vars.byte(flag))
                );
                return Ok(());
            }
            Wait::LoadVoice(path) => {
                let track = voice(path)?;
                room.voice_loaded(&opening, &lib, track)?;
                continue;
            }
            Wait::MovieSetting if std::env::var_os("KIMATEN_MOVIES_OFF").is_some() => Some(0),
            Wait::AutoRead | Wait::CgAnimation | Wait::MovieSetting => {
                Some(i32::from(room.wait != Wait::AutoRead))
            }
            Wait::Staff => {
                let cancel = std::env::var_os("KIMATEN_CANCEL_STAFF").is_some();
                let elapsed = if cancel { 15_000 } else { u64::from(crate::room::staff::END_MS) };
                let (_, result) = room.advance_staff(elapsed, cancel)?;
                eprintln!("STAFF {} elapsed={elapsed} result={result:?}", room.scenario);
                Some(result.context("staff cancel was not granted")?)
            }
            Wait::MovieWait
            | Wait::SkipActive
            | Wait::NoticesActive
            | Wait::VoicePlaying
            | Wait::PollInput(_) => {
                polled_cancel |= matches!(room.wait, Wait::PollInput(0x101));
                Some(0)
            }
            Wait::EffectPlaying(_) => Some(i32::from(std::mem::take(&mut busy_effect_once))),
            Wait::ConfirmDelay { .. } => None,
            Wait::LightExit { step } => {
                *step = 48;
                None
            }
            Wait::ZoomFlash { step } => {
                *step = 8;
                None
            }
            Wait::Cover { step, steps, .. } | Wait::PresentationFade { step, steps } => {
                *step = *steps;
                None
            }
            Wait::RevealStrip { step, frames, .. } => {
                *step = *frames;
                None
            }
            Wait::MessageFaceFade { step, steps, .. } => {
                *step = *steps;
                None
            }
            Wait::EvidenceCards(cards) => {
                presented_evidence = true;
                cards.advance(true);
                None
            }
            Wait::TextEffect => {
                assert_eq!(room.scene.music, Some(15));
                assert!(!text_presented && room.checkpoint().is_err());
                room.text_effect.start(42, 0);
                for tick in 1..=255u64 {
                    assert!(room.text_effect.advance((tick * 1000).div_ceil(60)));
                }
                text_presented = true;
                None
            }
            Wait::RuleFlash { step } => {
                *step = 11;
                None
            }
            Wait::DisplayFlash(_) => {
                room.advance_flash(&mut crate::motion::EffectClock::default(), 0, 0, true)?;
                None
            }
            Wait::CutIn { step, .. } => {
                *step = 8;
                None
            }
            Wait::CgTransition => {
                room.cg
                    .ramp
                    .as_mut()
                    .context("CG transition without ramp")?
                    .advance(true);
                None
            }
            Wait::Surface => {
                if room.surface_tween().is_some() {
                    room.advance_surface(true)?;
                }
                None
            }
            _ => None,
        };
        room.reply(&opening, &lib, answer).with_context(|| {
            format!(
                "{}:{:#x} {:?} {:?}",
                room.scenario,
                room.vm.pc,
                room.label(),
                room.wait
            )
        })?;
    }
    bail!("story did not reach the expected checkpoint within its replay budget")
}
