use super::*;
use crate::room::{Library, Module, tests::message_services::scenario};
use crate::story::Scene;

fn background(name: &[u8], enabled: i32, next: i32, time: i32) -> Vec<u8> {
    let mut data: Vec<u8> = [2, enabled, next, time, 100, 0]
        .into_iter()
        .flat_map(i32::to_le_bytes)
        .collect();
    data.extend_from_slice(name);
    data.resize(284, 0);
    data
}

fn member(events: &[Vec<u8>]) -> Vec<u8> {
    let mut data = (events.len() as i32).to_le_bytes().to_vec();
    for event in events {
        data.extend(event);
    }
    data
}

fn source(bytes: &[u8]) -> Result<VoiceTrack> {
    VoiceTrack::from_bytes("silky/data/TEST.VO".into(), bytes)
}

fn room(bytes: &[u8]) -> Result<Room> {
    let mut body = b"\x0bTest\0".to_vec();
    for v in [3_i32, 22] {
        body.push(0x32);
        body.extend(v.to_be_bytes());
    }
    body.push(0x18);
    let module = scenario(body)?;
    let lib = Library::load(Module::parse("TEST.LIB", vec![0; 9])?)?;
    let mut room = Room::enter(
        &module,
        &lib,
        &Scene {
            background: "silky/layer/OLD.AKB".into(),
            ..Default::default()
        },
    )?;
    room.voice_track = Some(source(bytes)?);
    Ok(room)
}

fn layer(room: &Room) -> Option<(&str, u8)> {
    room.voice_track.as_ref()?.background_layer()
}

fn cold(room: &mut Room, bytes: &[u8]) -> Result<()> {
    *room = Room::decode_checkpoint(&room.checkpoint()?)?;
    room.voice_track
        .as_mut()
        .unwrap()
        .bind_source(source(bytes)?)
}

#[test]
fn typed_payload_lengths_links_and_bounds() -> Result<()> {
    let bg = background(b"Room.akb", 1, -1, 3150);
    assert!(source(&member(&vec![bg.clone(); 129])).is_ok());
    for end in [0, 3, 15, 23, 24, 283] {
        assert!(source(&member(&[bg[..end].to_vec()])).is_err());
    }
    for (offset, value) in [
        (0, 1_i32),
        (8, 1),
        (8, -2),
        (8, 0),
        (12, -1),
        (16, 99),
        (20, 1),
    ] {
        let mut bad = bg.clone();
        bad[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        assert!(source(&member(&[bad])).is_err());
    }
    let mut bad = bg.clone();
    bad[24..].fill(b'A');
    assert!(source(&member(&[bad])).is_err());
    assert!(source(&member(&[background(b"../bad.akb", 1, -1, 0)])).is_err());
    let mut extra = member(&[bg]);
    extra.push(0);
    assert!(source(&extra).is_err());
    Ok(())
}

#[test]
fn delayed_surface_fades_once_per_frame_and_survives_cold_restore() -> Result<()> {
    let data = member(&[background(b"New.akb", 1, -1, 3150)]);
    let mut r = room(&data)?;
    assert!(!r.tick_voice_track(100)?);
    assert!(!r.tick_voice_track(3249)?);
    cold(&mut r, &data)?;
    assert!(!r.tick_voice_track(90_000)?);
    for i in 1..=11 {
        assert!(r.tick_voice_track(90_000 + i)?);
        assert_eq!(layer(&r), Some(("silky/layer/NEW.AKB", (22 * i) as u8)));
        assert!(!r.tick_voice_track(90_000 + i)?);
        assert_eq!(r.scene.background, "silky/layer/OLD.AKB");
        if i == 5 {
            cold(&mut r, &data)?;
            assert!(!r.tick_voice_track(90_005)?);
        }
    }
    assert!(r.gallery_requests.is_empty());
    assert!(r.tick_voice_track(90_040)?);
    assert_eq!(r.gallery_requests, ["silky/layer/NEW.AKB"]);
    assert_eq!(r.scene.background, "silky/layer/NEW.AKB");
    assert_eq!(layer(&r), None);
    cold(&mut r, &data)?;
    assert!(!r.tick_voice_track(61)?);
    assert!(!r.tick_voice_track(62)?);
    assert_eq!(
        r.page.as_ref().unwrap().scene.background,
        r.scene.background
    );
    r.finish_voice_track()?;
    Ok(())
}

#[test]
fn long_frame_does_one_step_and_early_exit_walks_backward_links() -> Result<()> {
    let bytes = member(&[
        background(b"Last.akb", 0, -1, 12_000),
        background(b"First.akb", 1, 0, 200),
    ]);
    let mut r = room(&bytes)?;
    assert!(!r.tick_voice_track(100)?);
    assert!(r.tick_voice_track(11_100)?);
    assert_eq!(layer(&r), Some(("silky/layer/FIRST.AKB", 22)));
    r.suspend_voice_clock();
    assert!(!r.tick_voice_track(20_000)?);
    r.finish_voice_track()?;
    assert_eq!(r.scene.background, "silky/layer/LAST.AKB");
    let vars = serde_json::to_value(&r.vm.vars)?;
    assert_eq!(
        vars["records"][&((3_u32) << 16).to_string()],
        serde_json::to_value(vec![Value::Bytes(b"Last.akb".to_vec())])?
    );
    Ok(())
}

#[test]
fn simultaneous_roots_and_linked_restore_follow_record_order() -> Result<()> {
    let data = member(&[
        background(b"One.akb", 1, 2, 0),
        background(b"Two.akb", 1, -1, 0),
        background(b"End.akb", 0, -1, 100),
    ]);
    let mut r = room(&data)?;
    for frame in 0..12 {
        assert!(r.tick_voice_track(frame)?);
    }
    assert_eq!(r.scene.background, "silky/layer/TWO.AKB");
    assert_eq!(layer(&r), Some(("silky/layer/END.AKB", 0)));
    cold(&mut r, &data)?;
    assert!(!r.tick_voice_track(1000)?);
    assert!(!r.tick_voice_track(1088)?);
    assert!(r.tick_voice_track(1089)?);
    assert_eq!(layer(&r), Some(("silky/layer/END.AKB", 22)));
    Ok(())
}

#[test]
fn cold_binding_rejects_another_resource_or_impossible_fade() -> Result<()> {
    let data = member(&[background(b"New.akb", 1, -1, 20)]);
    let mut track = source(&data)?;
    assert!(
        track
            .bind_source(source(&member(&[background(b"Other.akb", 1, -1, 20)]))?)
            .is_err()
    );
    track.fades.insert(0, 22);
    assert!(track.bind_source(source(&data)?).is_err());
    track.elapsed_ms = 20;
    track.fades.insert(0, 17);
    assert!(track.bind_source(source(&data)?).is_err());
    Ok(())
}

#[test]
fn voice_can_replace_the_visible_message_banks_while_the_page_is_waiting() -> Result<()> {
    let mut event: Vec<_> = [4_i32, 1, -1, 30, 2, 0, 50, 5, 0, -1, 5, 34, -1]
        .into_iter().flat_map(i32::to_le_bytes).collect();
    for bank in [b"IncomingA.psb", b"IncomingB.psb"] {
        let mut field = [0; 260];
        field[..bank.len()].copy_from_slice(bank);
        event.extend(field);
    }
    let bytes = member(&[event]);
    let mut room = room(&bytes)?;
    room.bind_message_face(["silky/data/FIRST.PSB".into(), "silky/data/SECOND.PSB".into()])?;
    room.message_face.as_mut().unwrap().visible = true;
    assert!(!room.tick_voice_track(100)?);
    assert!(!room.tick_voice_track(129)?);
    assert!(room.tick_voice_track(130)?);
    assert_eq!(room.outgoing_face.as_ref().unwrap().generation, 1);
    assert_eq!(room.message_face.as_ref().unwrap().generation, 2);
    assert_eq!(room.message_face.as_ref().unwrap().scene.pose, Some(5));
    assert_eq!(room.voice_track.as_ref().unwrap().message_alpha(), Some(31));
    assert!(!room.tick_voice_track(130)?);
    cold(&mut room, &bytes)?;
    assert!(!room.tick_voice_track(4000)?);
    assert_eq!(room.voice_track.as_ref().unwrap().message_alpha(), Some(31));
    for now in 4001..4008 { assert!(room.tick_voice_track(now)?); }
    assert!(room.outgoing_face.is_none());
    assert!(room.message_face.as_ref().unwrap().visible);
    assert_eq!(room.voice_track.as_ref().unwrap().message_alpha(), None);
    assert!(!room.tick_voice_track(4010)?);
    room.finish_voice_track()?;
    assert_eq!(room.message_face.as_ref().unwrap().scene.idle, Some(34));
    Ok(())
}

#[test]
fn portrait_records_share_the_clock_with_an_independent_background() -> Result<()> {
    let mut portrait: Vec<_> = [3_i32, 1, -1, 30, 2, 2, 80, 1, 1, 0, 12, 7, -1]
        .into_iter()
        .flat_map(i32::to_le_bytes)
        .collect();
    for bank in [b"A.psb", b"B.psb"] {
        let mut name = [0; 260];
        name[..bank.len()].copy_from_slice(bank);
        portrait.extend(name);
    }
    let bytes = member(&[background(b"One.akb", 1, -1, 20), portrait.clone()]);
    let mut room = room(&bytes)?;
    assert!(!room.tick_voice_track(100)?);
    assert!(room.tick_voice_track(130)?);
    assert_eq!(layer(&room), Some(("silky/layer/ONE.AKB", 22)));
    assert_eq!(room.scene.pose, Some(12));
    assert_eq!(room.scene.idle, Some(7));
    assert!(room.message_face.is_none());
    assert!(source(&member(&[portrait[..portrait.len() - 1].to_vec()])).is_err());
    portrait[..4].copy_from_slice(&4_i32.to_le_bytes());
    assert!(matches!(
        format::parse(&member(&[portrait]))?[0].effect,
        Effect::Portrait(PortraitCue {
            message_window: true,
            ..
        })
    ));
    Ok(())
}

#[test]
#[ignore = "requires the complete installed game VO inventory"]
fn installed_members_parse_or_identify_the_two_unreviewed_layouts() -> Result<()> {
    let root = std::env::var_os("KIMATEN_ROOM_CUES")
        .context("set KIMATEN_ROOM_CUES to the VO inventory")?;
    let mut backgrounds = 0;
    let mut accepted = 0;
    let mut rejected = Vec::new();
    for item in std::fs::read_dir(root)? {
        let path = item?.path();
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("vo"))
        {
            continue;
        }
        let data = std::fs::read(&path)?;
        match format::parse(&data) {
            Ok(events) => {
                accepted += 1;
                backgrounds += events
                    .iter()
                    .filter(|e| matches!(e.effect, Effect::Background { .. }))
                    .count();
            }
            Err(e) => {
                assert!(format!("{e:#}").contains("record 0"));
                rejected.push(
                    path.file_name()
                        .unwrap()
                        .to_string_lossy()
                        .to_ascii_uppercase(),
                );
            }
        }
    }
    rejected.sort();
    assert_eq!(rejected, ["KT_A0022.VO", "KT_A0067.VO"]);
    assert_eq!((accepted, backgrounds), (123, 10));
    Ok(())
}
