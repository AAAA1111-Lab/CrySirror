use super::*;
use std::{collections::VecDeque, fs, path::PathBuf, sync::Arc};

/// Start with the complete R26 apartment checkpoint, including its clue and read records.
#[test]
#[ignore = "requires installed scenarios, VO cues and both R26 apartment checkpoints"]
fn installed_apartment_navigation_and_return() -> Result<()> {
    let path = |key| {
        std::env::var_os(key)
            .map(PathBuf::from)
            .with_context(|| format!("set {key}"))
    };
    let source = path("KIMATEN_SCENE_SCRIPTS")?;
    let cues = path("KIMATEN_ROOM_CUES")?;
    let voice_source = |member: &str| {
        let file = member.strip_prefix("silky/data/").context("bad VO path")?;
        VoiceTrack::from_bytes(member.to_owned(), &fs::read(cues.join(file))?)
    };
    let load = |name: &str| crate::profile::scenarios::installed(name, &source);
    let opening = load("01.MES")?;
    let lib = Library::load(Module::parse(
        "LIBLARY.LIB",
        fs::read(source.join("LIBLARY.LIB"))?,
    )?)?;
    for (flag, key) in [(0, "KIMATEN_APARTMENT_MAIN"), (3, "KIMATEN_APARTMENT_ALT")] {
        let mut room = Room::decode_checkpoint(&fs::read(path(key)?)?)?;
        room.loaded_module = Some(Arc::new(load(&room.scenario)?));
        room.validate(&opening, &lib)?;
        let mut doors = if flag == 0 {
            VecDeque::from(vec![100, 1, 2])
        } else {
            VecDeque::from(vec![100, 3, 4, 5, 1, 2])
        };
        let mut first = if flag == 0 {
            VecDeque::from(vec![2, 1, 1, 2, 3, 4, 5, 100, 3])
        } else {
            VecDeque::from(vec![1, 4, 3, 2, 1, 5, 100, 2, 3])
        };
        let mut second = VecDeque::from([2, 1, 1, 2, 1, 2, 1, 1, 1, 1, 1, 2, 100, 1, 2, 1, 2, 3]);
        let mut calls = Vec::new();
        let mut finished = false;
        let trace = std::env::var_os("KIMATEN_APARTMENT_TRACE").map(PathBuf::from);
        for tick in 0..24000 {
            assert_eq!(room.vm.vars.byte(101), flag);
            let stable = matches!(
                room.wait,
                Wait::Message
                    | Wait::Action(_)
                    | Wait::Hotspot { .. }
                    | Wait::Navigation { .. }
                    | Wait::Choice { .. }
            );
            if stable {
                if matches!(room.wait, Wait::Navigation { .. }) {
                    assert_eq!(room.navigation_click(Some(1), true, true), None);
                    assert_eq!(room.navigation_click(Some(2), false, false), None);
                    assert_eq!(room.navigation_click(Some(2), true, true), None);
                    assert_eq!(room.navigation_click(Some(2), false, false), Some(2));
                    assert_eq!(room.navigation_click(None, true, true), None);
                    assert_eq!(room.navigation_click(Some(1), false, false), None);
                    assert_eq!(room.navigation_click(Some(1), true, true), None);
                }
                if room.scenario == "02_03.MES" && room.label() == Some(43) {
                    assert_eq!(room.scene.background, "silky/layer/BG003_102_01.AKB");
                }
                let data = room.checkpoint()?;
                if let Some(trace) = &trace {
                    use std::io::Write;
                    let dir = trace.join(flag.to_string());
                    fs::create_dir_all(&dir)?;
                    let label = room.label().context("stable wait without label")?;
                    let diag = room.diagnostics(&opening, &lib);
                    let wait = diag["wait"].as_str().context("missing diagnostic wait")?;
                    let mut log = fs::OpenOptions::new()
                        .append(true)
                        .create(true)
                        .open(dir.join("waits.jsonl"))?;
                    writeln!(log, "{}", diag)?;
                    if room.wait != Wait::Message
                        || [
                            0, 1, 4, 19, 24, 34, 35, 41, 42, 43, 58, 76, 105, 109, 115, 117, 144,
                            151, 186, 207, 225, 234, 265, 328,
                        ]
                        .contains(&label)
                        || room.scenario == "02_04.MES"
                    {
                        fs::write(
                            dir.join(format!("{tick:05}-{}-{label}-{wait}.cursor", room.scenario)),
                            &data,
                        )?;
                    }
                }
                let mut restored = Room::decode_checkpoint(&data)?;
                restored.loaded_module = Some(Arc::new(load(&restored.scenario)?));
                restored.vm.rebind_callers(load)?;
                if let Some(track) = &mut restored.voice_track {
                    track.bind_source(voice_source(track.member())?)?;
                }
                restored.validate(&opening, &lib)?;
                assert!(restored.pressed_door.is_none());
                assert_eq!(restored.checkpoint()?, data);
                room = restored;
                if room.scenario == "02_04.MES"
                    && matches!(room.wait, Wait::Message | Wait::Navigation { .. })
                {
                    finished = true;
                    break;
                }
            }
            let response = match &mut room.wait {
                Wait::Action(_)
                | Wait::Hotspot { .. }
                | Wait::Navigation { .. }
                | Wait::Choice { .. } => {
                    let answer = match room.scenario.as_str() {
                        "02_02.MES" | "02_03.MES" if matches!(room.wait, Wait::Action(_)) => {
                            Some(3)
                        }
                        "02_02.MES" | "02_03.MES" => doors.pop_front(),
                        "02_A-2.MES" => first.pop_front(),
                        "02_B-2.MES" => second.pop_front(),
                        _ => None,
                    };
                    eprintln!(
                        "{key} {} {:?} {:?} -> {answer:?}",
                        room.scenario,
                        room.label(),
                        room.wait
                    );
                    Some(answer.context("unexpected extra menu")?)
                }
                Wait::LoadModule(path) => {
                    let name = path
                        .strip_prefix("silky/script/")
                        .context("bad script path")?;
                    calls.push((room.scenario.clone(), room.vm.pc, name.to_owned()));
                    let module = load(name)?;
                    room.module_loaded(&opening, &lib, module)?;
                    continue;
                }
                Wait::LoadVoice(path) => {
                    let voice = voice_source(path)?;
                    room.voice_loaded(&opening, &lib, voice)?;
                    continue;
                }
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
                    room.cg.ramp.as_mut().context("missing ramp")?.advance(true);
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
            room.reply(&opening, &lib, response)?;
        }
        eprintln!("{key} scenario calls {calls:?}");
        assert!(
            finished && doors.is_empty() && first.is_empty() && second.is_empty(),
            "incomplete apartment route"
        );
        let actual: Vec<_> = calls
            .iter()
            .map(|(src, pc, dst)| (src.as_str(), *pc, dst.as_str()))
            .collect();
        let expected = if flag == 0 {
            vec![
                ("02_02.MES", 0xce6b, "02_A-2.MES"),
                ("02_02.MES", 0x10c1c, "02_B-2.MES"),
                ("02_02.MES", 0x10c32, "02_04.MES"),
            ]
        } else {
            vec![
                ("02_02.MES", 0x17e87, "02_03.MES"),
                ("02_03.MES", 0x474f, "02_A-2.MES"),
                ("02_03.MES", 0x74e9, "02_B-2.MES"),
                ("02_03.MES", 0xf35f, "02_04.MES"),
            ]
        };
        assert_eq!(actual, expected);
    }
    Ok(())
}
