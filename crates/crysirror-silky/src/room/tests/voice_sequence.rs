use super::*;
use std::{fs, io::Write, path::PathBuf};

#[test]
#[ignore = "requires installed MES/VO and the two accepted R23 SK02 checkpoints at the join"]
fn installed_voice_sequence_preserves_both_investigation_histories() -> Result<()> {
    let root = |name| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .with_context(|| format!("set {name}"))
    };
    let scripts = root("KIMATEN_SCENE_SCRIPTS")?;
    let cues = root("KIMATEN_ROOM_CUES")?;
    let scenario = Module::parse("01_02.MES", fs::read(scripts.join("01_02.MES"))?)?;
    let library = Library::load(Module::parse(
        "LIBLARY.LIB",
        fs::read(scripts.join("LIBLARY.LIB"))?,
    )?)?;
    for (flag, seed) in [(0, "KIMATEN_MAIN242"), (3, "KIMATEN_ALT242")] {
        let mut room = Room::decode_checkpoint(&fs::read(root(seed)?)?)?;
        room.validate(&scenario, &library)?;
        assert_eq!(room.label(), Some(242));
        let mut trace = std::env::var_os("KIMATEN_VO_TRACE")
            .map(|d| fs::File::create(PathBuf::from(d).join(format!("voice-{flag}.jsonl"))))
            .transpose()?;
        let mut seen = Vec::new();
        for _ in 0..8192 {
            match &mut room.wait {
                Wait::Message => {
                    let label = room.label().unwrap();
                    assert_eq!(room.vm.vars.byte(101), flag);
                    if let Some(out) = &mut trace {
                        let s = serde_json::to_value(&room)?;
                        writeln!(
                            out,
                            "{}",
                            serde_json::json!({
                              "label": label,"pc":room.vm.pc,"flags":(100..107).map(|i|room.vm.vars.byte(i)).collect::<Vec<_>>(),
                              "scene":room.scene,"message_face":s["message_face"],"voice":s["voice"],
                              "track":s["voice_track"], "records":s["vm"]["vars"]["records"]
                            })
                        )?;
                    }
                    if matches!(label, 382 | 394) {
                        seen.push(label);
                        let (name, ms) = if label == 382 {
                            ("KT_A0241.VO", 3150)
                        } else {
                            ("KT_A0244.VO", 2031)
                        };
                        assert!(room.voice_track.as_ref().unwrap().member().ends_with(name));
                        assert!(!room.tick_voice_track(500)?);
                        if flag == 0 {
                            assert!(!room.tick_voice_track(499 + ms)?);
                            for n in 0..12 {
                                assert!(room.tick_voice_track(500 + ms + n * 16)?);
                            }
                            assert_eq!(room.scene.background, "silky/layer/HG010100_00.AKB");
                            let mut restored = Room::decode_checkpoint(&room.checkpoint()?)?;
                            restored.validate(&scenario, &library)?;
                            let track = restored.voice_track.as_mut().unwrap();
                            track.bind_source(VoiceTrack::from_bytes(
                                track.member().to_owned(),
                                &fs::read(cues.join(name))?,
                            )?)?;
                            assert!(!restored.tick_voice_track(400)?);
                            room = restored;
                        }
                    }
                    if matches!(label, 383 | 395) {
                        assert_eq!(room.scene.background, "silky/layer/HG010100_00.AKB");
                    }
                    if label == 450 {
                        assert_eq!(seen, [382, 394]);
                        assert_eq!(room.scene.background, "silky/layer/BG009_00B.AKB");
                        break;
                    }
                }
                Wait::LoadVoice(member) => {
                    let name = member.clone();
                    let track = VoiceTrack::from_bytes(
                        name.clone(),
                        &fs::read(cues.join(name.rsplit('/').next().unwrap()))?,
                    )?;
                    room.voice_loaded(&scenario, &library, track)?;
                    continue;
                }
                Wait::Surface => {
                    for _ in 0..64 {
                        if room.surface_tween().is_none() {
                            break;
                        }
                        room.advance_surface(false)?;
                    }
                }
                Wait::MessageFaceFade { step, steps, .. } => *step = *steps,
                Wait::Cover { step, steps, .. } => *step = *steps,
                Wait::CutIn { step, .. } => *step = 8,
                Wait::AutoRead => {
                    room.reply(&scenario, &library, Some(0))?;
                    continue;
                }
                _ => {}
            }
            room.reply(&scenario, &library, None)?;
        }
        assert_eq!(room.label(), Some(450));
    }
    Ok(())
}
