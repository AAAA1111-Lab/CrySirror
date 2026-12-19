use super::*;
use std::{fs, io::Write, path::PathBuf, sync::Arc};

#[test]
#[ignore = "requires installed scenarios and both accepted R28 apartment endings"]
fn installed_second_chapter_ending() -> Result<()> {
    let path = |key| {
        std::env::var_os(key)
            .map(PathBuf::from)
            .with_context(|| format!("set {key}"))
    };
    let scripts = path("KIMATEN_SCENE_SCRIPTS")?;
    let cues = path("KIMATEN_ROOM_CUES")?;
    let module = |name: &str| crate::profile::scenarios::installed(name, &scripts);
    let opening = module("01.MES")?;
    let library = Library::load(Module::parse(
        "LIBLARY.LIB",
        fs::read(scripts.join("LIBLARY.LIB"))?,
    )?)?;
    for (flag, key, answer) in [(0, "KIMATEN_R29_MAIN", 1), (3, "KIMATEN_R29_ALT", 2)] {
        let mut room = Room::decode_checkpoint(&fs::read(path(key)?)?)?;
        room.loaded_module = Some(Arc::new(module(&room.scenario)?));
        room.validate(&opening, &library)?;
        let out = std::env::var_os("KIMATEN_R29_TRACES").map(PathBuf::from);
        let mut log = None;
        if let Some(dir) = &out {
            fs::create_dir_all(dir.join(flag.to_string()))?;
            log = Some(fs::File::create(dir.join(format!("route-{flag}.jsonl")))?);
        }
        let mut calls = Vec::new();
        let mut choices = Vec::new();
        let mut soot_seen = false;
        let mut unlocked = std::collections::BTreeSet::new();
        let mut gallery = std::collections::BTreeSet::new();
        let mut complete = false;
        for tick in 0..24000 {
            for path in room
                .gallery_requests
                .drain(..)
                .filter(|path| path.starts_with("silky/layer/HG"))
            {
                gallery.insert(path);
            }
            if let Some(dir) = &out {
                let images = gallery.iter().cloned().collect::<Vec<_>>();
                if unlocked.insert(images.len()) {
                    fs::write(
                        dir.join(flag.to_string())
                            .join(format!("{tick:05}-gallery.json")),
                        serde_json::to_vec(&images)?,
                    )?;
                }
            }
            assert_eq!(room.vm.vars.byte(101), flag);
            if let Some(file) = &mut log {
                writeln!(file, "{}", room.diagnostics(&opening, &library))?;
            }
            soot_seen |= room.soot.is_some();
            let input = match &mut room.wait {
                Wait::Message | Wait::Choice { .. } => {
                    let label = room.label().unwrap();
                    if room.scenario == "02_08.MES" && label == 510 {
                        assert_eq!(
                            room.page
                                .as_ref()
                                .and_then(|page| page.lip_curve.as_deref()),
                            Some("silky/data/KT_A1429.CSV")
                        );
                    }
                    let bytes = room.checkpoint()?;
                    if let Some(dir) = &out {
                        fs::write(
                            dir.join(flag.to_string())
                                .join(format!("{tick:05}-{}-{label}.cursor", room.scenario)),
                            &bytes,
                        )?;
                    }
                    let mut restored = Room::decode_checkpoint(&bytes)?;
                    restored.loaded_module = Some(Arc::new(module(&restored.scenario)?));
                    restored.vm.rebind_callers(module)?;
                    if let Some(track) = &mut restored.voice_track {
                        let name = track.member().rsplit('/').next().unwrap();
                        track.bind_source(VoiceTrack::from_bytes(
                            track.member().to_owned(),
                            &fs::read(cues.join(name))?,
                        )?)?;
                    }
                    restored.validate(&opening, &library)?;
                    assert_eq!(restored.checkpoint()?, bytes);
                    room = restored;
                    if room.scenario == "03.MES" {
                        assert_eq!((room.label(), room.wait_pc()), (Some(1), 0x26d));
                        assert!(matches!(room.wait, Wait::Message) && room.soot.is_none());
                        assert!(room.standing_change.is_none());
                        assert!(
                            serde_json::to_value(&room.vm)?["callers"]
                                .as_array()
                                .is_none_or(Vec::is_empty)
                        );
                        complete = true;
                        break;
                    }
                    if matches!(room.wait, Wait::Choice { .. }) {
                        choices.push((room.scenario.clone(), label));
                        Some(answer)
                    } else {
                        None
                    }
                }
                Wait::LoadModule(path) => {
                    let target = path.rsplit('/').next().unwrap().to_owned();
                    assert!(room.soot.is_none());
                    calls.push(target.clone());
                    room.module_loaded(&opening, &library, module(&target)?)?;
                    continue;
                }
                Wait::LoadVoice(path) => {
                    let voice = VoiceTrack::from_bytes(
                        path.to_owned(),
                        &fs::read(cues.join(path.rsplit('/').next().unwrap()))?,
                    )?;
                    room.voice_loaded(&opening, &library, voice)?;
                    continue;
                }
                Wait::MovieSetting => Some(1),
                Wait::MovieWait | Wait::NoticesActive => Some(0),
                Wait::AutoRead | Wait::CgAnimation => {
                    Some(i32::from(room.wait == Wait::CgAnimation))
                }
                Wait::Surface => {
                    if room.surface_tween().is_some() {
                        room.advance_surface(true)?;
                    }
                    None
                }
                Wait::CgTransition => {
                    room.cg.ramp.as_mut().unwrap().advance(true);
                    None
                }
                Wait::Cover { step, steps, .. } => {
                    *step = *steps;
                    None
                }
                Wait::MessageFaceFade { step, steps, .. } => {
                    *step = *steps;
                    None
                }
                Wait::CutIn { step, .. } => {
                    *step = 8;
                    None
                }
                _ => None,
            };
            room.reply(&opening, &library, input).with_context(|| {
                format!(
                    "{}:{:#x} {:?} {:?}",
                    room.scenario,
                    room.vm.pc,
                    room.label(),
                    room.wait
                )
            })?;
        }
        assert!(complete && soot_seen);
        assert_eq!(calls, ["02_08.MES", "03.MES"]);
        assert_eq!(choices, [("02_08.MES".to_owned(), 127)]);
        assert_eq!(room.vm.vars.byte(3102), u8::from(flag == 0));
        assert!(gallery.contains("silky/layer/HG020000_34.AKB"));
        assert_eq!(gallery.contains("silky/layer/HG010400_22.AKB"), flag == 0);
        assert_eq!(gallery.len(), if flag == 0 { 24 } else { 5 });
    }
    Ok(())
}
