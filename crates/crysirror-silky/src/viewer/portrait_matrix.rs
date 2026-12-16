//! Opt-in coverage for a local inventory of standing portrait PSBs.
use super::{ACTIONS, SUITS, Viewer};
use anyhow::{Context, Result, ensure};
use crysirror_puppet::PuppetSource;
use crysirror_puppet_eluna::{ElunaPuppet, emote_key_from_header};
use std::path::Path;

#[test]
#[ignore = "needs the original room standing models"]
fn standing_player_gain_matches_native_diffuse_and_preserves_masks_and_multiply() -> Result<()> {
    use crysirror_puppet::PartBlend;
    let root = std::env::var_os("KIMATEN_PORTRAIT_MODELS").context("local room standing models")?;
    for member in ["TB00_H0007.PSB", "TB01_H0007.PSB"] {
        let bytes = std::fs::read(Path::new(&root).join(member))?;
        let mut puppet = ElunaPuppet::from_psb(&[&bytes], emote_key_from_header(&bytes))?;
        puppet.crossfade_indexed_action(None, 168, 0., 0.)?;
        for index in [0,10,8] { puppet.play_indexed_overlay(index)?; }
        puppet.advance_windows_sdk_ms(500)?;
        let frame = puppet.frame_on_canvas([1280.,720.])?;
        let saved = puppet.checkpoint();
        puppet.set_windows_player_rgb([160; 3]);
        assert_eq!(puppet.frame_on_canvas([1280.,720.])?, frame);
        puppet.advance_windows_sdk_ms(0)?;
        let colored = puppet.frame_on_canvas([1280.,720.])?;
        puppet.restore_checkpoint(&saved);
        puppet.advance_windows_sdk_ms(0)?;
        let neutral = puppet.frame_on_canvas([1280.,720.])?;
        assert_eq!(colored.parts.len(), neutral.parts.len());
        let mut responsive = 0;
        let mut multiply = 0;
        for (a,b) in neutral.parts.iter().zip(&colored.parts) {
            assert_eq!((&a.id, &a.positions, &a.masks), (&b.id, &b.positions, &b.masks));
            if a.visible && matches!(a.blend, PartBlend::Normal | PartBlend::Darken) {
                for (old,new) in a.colors.iter().zip(&b.colors) {
                    assert_eq!(old[3], new[3]);
                    if (old[0] * 127.5 - 128.).abs() < 0.001 {
                        assert!((new[0] * 127.5 - 200.).abs() < 0.001);
                        responsive += 1;
                    }
                }
            } else {
                assert_eq!(a.colors, b.colors);
                multiply += usize::from(a.visible && a.blend == PartBlend::Multiply);
            }
        }
        assert!(responsive > 200 && multiply > 0, "{member} did not exercise both draw paths");
    }
    Ok(())
}

fn sample_model(root: &Path, suit: usize, side: u8, bank: usize) -> Result<()> {
    let mut viewer = Viewer {
        suit,
        ..Viewer::default()
    };
    let mut model = None;
    for action in 0..ACTIONS {
        let expressions = if bank == 0 { 0..8 } else { 8..14 };
        viewer.face = (expressions.start + action % expressions.len()) as u8;
        viewer.stance = 3 * side + (action % 3) as u8;
        viewer.blush = action % 2 != 0;
        viewer.action = Some(action);
        viewer.refresh();

        let file = Path::new(viewer.scene.portrait.as_deref().unwrap())
            .file_name()
            .unwrap();
        if model.is_none() {
            let path = root.join(file);
            let bytes = std::fs::read(&path).with_context(|| path.display().to_string())?;
            let puppet = ElunaPuppet::from_psb(&[&bytes], emote_key_from_header(&bytes))?;
            let rest = puppet.checkpoint();
            model = Some((puppet, rest));
        }
        let (puppet, rest) = model.as_mut().unwrap();
        puppet.restore_checkpoint(rest);
        puppet.crossfade_indexed_action(None, viewer.scene.pose.unwrap(), 24., 1.)?;
        for index in std::iter::once(viewer.scene.face.unwrap()).chain(viewer.layers()) {
            puppet.play_indexed_overlay(index)?;
        }
        puppet.advance(400.)?;
        let frame = puppet.frame_on_canvas([1280., 720.])?;
        frame.validate()?;
        ensure!(frame.parts.iter().any(|p| p.visible), "no visible geometry");
        let diag = puppet.diagnostics();
        ensure!(
            diag.missing_textures == 0,
            "{file:?}, action {} missing textures",
            action + 1
        );
    }
    let (puppet, rest) = model.as_mut().unwrap();
    let mut reference = None;
    for history in [&[][..], &[0][..], &[1][..], &[7, 1][..]] {
        puppet.restore_checkpoint(rest);
        puppet.play_indexed_overlay(0)?;
        for &index in history {
            let label = puppet.crossfade_indexed_action(None, index, 24., 1.)?;
            puppet.advance(1000.)?;
            puppet.stop_sdk_timeline(&label)?;
        }
        puppet.crossfade_indexed_action(None, 7, 24., 1.)?;
        for _ in 0..180 {
            puppet.advance(1000. / 60.)?;
        }
        let gaze = ["head_LR", "face_eye_LR", "body_LR"].map(|n| puppet.parameter_value(n));
        ensure!(gaze.iter().all(Option::is_some), "missing gaze controls");
        if let Some(expected) = reference {
            ensure!(
                gaze == expected,
                "action 008 retained history {history:?}: {gaze:?}, expected {expected:?}"
            );
        } else {
            reference = Some(gaze);
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires KIMATEN_PORTRAIT_MODELS pointing to the owner's local PSBs"]
fn child_mesh_physics_markers_follow_the_head_at_both_viewer_scales() -> Result<()> {
    let directory = std::env::var_os("KIMATEN_PORTRAIT_MODELS").context("local PSB directory")?;
    let bytes = std::fs::read(Path::new(&directory).join("TA10_H0007.PSB"))?;
    for scale in [0.51, 1.] {
        let mut puppet = ElunaPuppet::from_psb(&[&bytes], emote_key_from_header(&bytes))?;
        puppet.set_placement([0., 221.], scale)?;
        puppet.stop_sdk_timeline("")?;
        for tick in 1..=30 {
            puppet.advance((tick * 1000 / 60 - (tick - 1) * 1000 / 60) as f32)?;
        }
        puppet.set_sdk_variable("head_UD", 20.)?;
        puppet.advance(16.)?;
        let values = puppet.evaluated_variables();
        for (key, expected) in [
            ("hair_UD_front", -32.03726), ("hair_UD", -15.16370),
            ("bust_UD", -8.66817), ("quake_UD", -8.84899),
        ] {
            let actual = values.get(key).context(key)?;
            ensure!((actual - expected).abs() < 0.01, "{key} at {scale}: {actual}, expected {expected}");
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires KIMATEN_PORTRAIT_MODELS pointing to the owner's local PSBs"]
fn published_pose_precedes_its_new_physics_outputs() -> Result<()> {
    let directory = std::env::var_os("KIMATEN_PORTRAIT_MODELS").context("local PSB directory")?;
    let bytes = std::fs::read(Path::new(&directory).join("TA10_H0007.PSB"))?;
    let mut puppet = ElunaPuppet::from_psb(&[&bytes], emote_key_from_header(&bytes))?;
    puppet.set_placement([0., 221.], 0.51)?;
    puppet.stop_sdk_timeline("")?;
    for tick in 1..=30 {
        puppet.advance((tick * 1000 / 60 - (tick - 1) * 1000 / 60) as f32)?;
    }
    let hair = |puppet: &ElunaPuppet| -> Result<_> {
        let frame = puppet.frame_on_canvas([1280., 720.])?;
        let part = frame.parts.into_iter().find(|p| p.id.starts_with("■後髪#"))
            .context("rear hair drawable")?;
        Ok(part)
    };
    let rest = hair(&puppet)?;
    assert_eq!(rest.positions.len(), 4);
    puppet.set_placement([20., 221.], 0.51)?;
    assert_eq!(hair(&puppet)?, rest, "SetCoord changed the published canvas");
    puppet.advance(16.)?;
    ensure!((puppet.evaluated_variables()["hair_LR"] + 10.61374).abs() < 0.01);
    let first = hair(&puppet)?;
    assert_eq!(first.uvs, rest.uvs);
    assert_eq!(first.positions.len(), rest.positions.len());
    for (a, b) in rest.positions.iter().zip(first.positions) {
        ensure!((a[0] + 20. - b[0]).hypot(a[1] - b[1]) < 0.02, "physics applied one frame early");
    }
    puppet.advance(17.)?;
    // Native submission changes from a quad to a 9x10-cell mesh when the
    // solver output first becomes visible. Compare every new vertex with
    // the undistorted resting quad at that vertex's own atlas UV.
    let second = hair(&puppet)?;
    assert_eq!(second.positions.len(), 110);
    assert_eq!(second.uvs.len(), 110);
    let span = [rest.uvs[3][0] - rest.uvs[0][0], rest.uvs[3][1] - rest.uvs[0][1]];
    let mut max_displacement = 0_f32;
    for (xy, uv) in second.positions.iter().zip(second.uvs) {
        let u = (uv[0] - rest.uvs[0][0]) / span[0];
        let v = (uv[1] - rest.uvs[0][1]) / span[1];
        let [x, y] = [0, 1].map(|i| rest.positions[0][i]
            + u * (rest.positions[1][i] - rest.positions[0][i])
            + v * (rest.positions[2][i] - rest.positions[0][i]));
        max_displacement = max_displacement.max((xy[0] - x - 20.).hypot(xy[1] - y));
    }
    ensure!((max_displacement - 21.80008).abs() < 0.02, "second update moved {max_displacement} pixels");
    Ok(())
}

#[test]
#[ignore = "requires KIMATEN_PORTRAIT_MODELS pointing to the owner's local PSBs"]
fn zero_update_publishes_sdk_commands_without_advancing_time() -> Result<()> {
    let directory = std::env::var_os("KIMATEN_PORTRAIT_MODELS").context("local PSB directory")?;
    let bytes = std::fs::read(Path::new(&directory).join("TA10_H0007.PSB"))?;
    let mut puppet = ElunaPuppet::from_psb(&[&bytes], emote_key_from_header(&bytes))?;
    let canvas = [1280., 720.];
    let initial = puppet.checkpoint();
    puppet.set_placement([0., 221.], 0.51)?;
    puppet.stop_sdk_timeline("")?;
    assert!(!puppet.frame()?.parts.is_empty());
    assert!(puppet.frame_on_canvas(canvas)?.parts.is_empty());
    puppet.advance(0.25)?;
    assert!(puppet.frame_on_canvas(canvas)?.parts.is_empty());
    puppet.advance(0.)?;
    let rest = puppet.frame_on_canvas(canvas)?;
    assert!(!rest.parts.is_empty());
    puppet.set_placement([90., 175.], 0.65)?;
    puppet.set_sdk_variable("face_eye_open", 10.)?;
    assert_eq!(puppet.frame_on_canvas(canvas)?, rest);
    assert_eq!(puppet.parameter_value("face_eye_open"), Some(0.));
    puppet.advance(0.)?;
    assert_eq!(puppet.parameter_value("face_eye_open"), Some(10.));
    let eyes = puppet.frame_on_canvas(canvas)?;
    assert_ne!(eyes, rest);
    let cp = puppet.checkpoint();
    puppet.play_indexed_overlay(1)?;
    assert_eq!(puppet.parameter_value("face_eye_open"), Some(10.));
    assert_eq!(puppet.frame_on_canvas(canvas)?, eyes);
    puppet.advance(0.)?;
    assert_eq!(puppet.parameter_value("face_eye_open"), Some(20.));
    let overlay = puppet.frame_on_canvas(canvas)?;
    assert_ne!(overlay, eyes);
    puppet.advance(0.)?;
    assert_eq!(puppet.frame_on_canvas(canvas)?, overlay);
    puppet.restore_checkpoint(&cp);
    assert_eq!(puppet.frame_on_canvas(canvas)?, eyes);
    puppet.restore_checkpoint(&initial);
    assert!(puppet.frame_on_canvas(canvas)?.parts.is_empty());
    Ok(())
}

#[test]
#[ignore = "requires KIMATEN_PORTRAIT_MODELS pointing to the owner's local PSBs"]
fn sdk_variable_writes_publish_the_pose_on_update() -> Result<()> {
    let directory = std::env::var_os("KIMATEN_PORTRAIT_MODELS").context("local PSB directory")?;
    let bytes = std::fs::read(Path::new(&directory).join("TA10_H0007.PSB"))?;
    let mut puppet = ElunaPuppet::from_psb(&[&bytes], emote_key_from_header(&bytes))?;
    puppet.advance(16.)?;
    let before = puppet.frame_on_canvas([1280., 720.])?;
    for (name, value) in [("face_eye_open", 10.), ("face_talk", 5.), ("head_LR", 20.), ("face_cheek", 1.)] {
        puppet.set_sdk_variable(name, value)?;
    }
    // An ordinary variable is readable at once. The eye, mouth and head
    // controllers hold their published outputs until the next update.
    assert_eq!(puppet.parameter_value("face_cheek"), Some(1.));
    for name in ["face_eye_open", "face_talk", "head_LR"] {
        assert_eq!(puppet.parameter_value(name), Some(0.), "{name}");
    }
    let positions = |frame: &crysirror_puppet::PuppetFrame| {
        frame.parts.iter().map(|part| part.positions.clone()).collect::<Vec<_>>()
    };
    assert_eq!(positions(&before), positions(&puppet.frame_on_canvas([1280., 720.])?));
    puppet.advance(17.)?;
    for (name, value) in [("face_eye_open", 10.), ("face_talk", 5.), ("head_LR", 20.)] {
        assert_eq!(puppet.parameter_value(name), Some(value), "{name}");
    }
    assert_ne!(positions(&before), positions(&puppet.frame_on_canvas([1280., 720.])?));
    Ok(())
}

#[test]
#[ignore = "requires KIMATEN_PORTRAIT_MODELS pointing to the owner's local PSBs"]
fn action_008_eye_grids_match_native_triangle_strips() -> Result<()> {
    let directory = std::env::var_os("KIMATEN_PORTRAIT_MODELS").context("local PSB directory")?;
    let bytes = std::fs::read(Path::new(&directory).join("TA10_H0007.PSB"))?;
    let mut puppet = ElunaPuppet::from_psb(&[&bytes], emote_key_from_header(&bytes))?;
    puppet.crossfade_indexed_action(None, 7, 24., 1.)?;
    for overlay in [0, 10, 8] {
        puppet.play_indexed_overlay(overlay)?;
    }
    for tick in 1..=30 {
        puppet.advance((tick * 1000 / 60 - (tick - 1) * 1000 / 60) as f32)?;
    }
    let frame = puppet.frame_on_canvas([1280., 720.])?;
    for (prefix, cols, rows, count) in [
        ("eye_R#", 10, 14, 1), ("eye_L#", 10, 14, 1), ("shirome#", 12, 12, 2),
    ] {
        let parts: Vec<_> = frame.parts.iter().filter(|p| p.id.starts_with(prefix)).collect();
        assert_eq!(parts.len(), count, "{prefix}");
        for part in parts {
            assert_eq!(part.uvs.len(), cols * rows, "{}", part.id);
            assert_eq!(part.uvs.iter().take_while(|uv| uv[1] == part.uvs[0][1]).count(), cols);
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires KIMATEN_PORTRAIT_MODELS pointing to the owner's local PSBs"]
fn a_nested_motion_and_its_hosts_masked_drawables_share_the_frame() -> Result<()> {
    let directory = std::env::var_os("KIMATEN_PORTRAIT_MODELS").context("local PSB directory")?;
    let bytes = std::fs::read(Path::new(&directory).join("TA10_H0007.PSB"))?;
    let mut puppet = ElunaPuppet::from_psb(&[&bytes], emote_key_from_header(&bytes))?;
    puppet.set_placement([0., 221.], 0.51)?;
    puppet.crossfade_indexed_action(None, 166, 24., 1.)?;
    for overlay in [0, 10, 8] {
        puppet.play_indexed_overlay(overlay)?;
    }
    for tick in 1..=30 {
        puppet.advance((tick * 1000 / 60 - (tick - 1) * 1000 / 60) as f32)?;
    }
    let frame = puppet.frame_on_canvas([1280., 720.])?;
    // Three separately identified 2048-atlas crops in the native D3D9 frame.
    for crop in [[925, 769, 1004, 976], [1781, 1077, 2044, 1532], [1877, 1, 1953, 334]] {
        let part = frame.parts.iter().find(|p| {
            let (Some(a), Some(b)) = (p.uvs.first(), p.uvs.last()) else { return false };
            [a[0], a[1], b[0], b[1]].map(|v| (2048. * v).round() as i32) == crop
        }).with_context(|| format!("missing native draw with atlas crop {crop:?}"))?;
        ensure!(part.visible && !part.masks.is_empty(), "unmasked or hidden {}", part.id);
    }
    // The two arm details are transparent in the colour pass, but the
    // driver's composite stencil still samples their texture alpha at full strength.
    for crop in [[1789, 697, 1954, 1241], [465, 1149, 665, 1409]] {
        let (index, source) = frame.parts.iter().enumerate().find(|(_, part)| {
            let (Some(a), Some(b)) = (part.uvs.first(), part.uvs.last()) else { return false };
            [a[0], a[1], b[0], b[1]].map(|v| (2048. * v).round() as i32) == crop
        }).with_context(|| format!("missing native stencil source {crop:?}"))?;
        ensure!(!source.visible && source.colors.iter().all(|c| c[3] == 1.));
        ensure!(frame.parts.iter().any(|p| p.visible && p.masks.contains(&index)));
    }
    Ok(())
}

#[test]
#[ignore = "requires KIMATEN_PORTRAIT_MODELS pointing to the owner's 48 local PSBs"]
fn all_standing_models_and_action_indices() -> Result<()> {
    let directory = std::env::var_os("KIMATEN_PORTRAIT_MODELS").context("local PSB directory")?;
    let root = Path::new(&directory);
    std::thread::scope(|scope| {
        let mut workers = Vec::new();
        for lane in 0..4 {
            workers.push(scope.spawn(move || -> Result<()> {
                for suit in (lane..SUITS.len()).step_by(4) {
                    for side in 0..2 {
                        for bank in 0..2 {
                            sample_model(root, suit, side, bank).with_context(|| {
                                format!("outfit {}, view {side}, bank {bank}", SUITS[suit])
                            })?;
                        }
                    }
                }
                Ok(())
            }));
        }
        for worker in workers {
            worker.join().expect("portrait matrix worker")?;
        }
        Ok(())
    })
}
