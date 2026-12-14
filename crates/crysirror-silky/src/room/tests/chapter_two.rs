use super::*;
use std::{collections::BTreeMap, fs, path::PathBuf, sync::Arc};

/// Door and question IDs are input events. The installed program owns all flags,
/// branch destinations, notebook writes and return addresses.
fn decisions(module: &str, flag: u8, questions: [i32; 4]) -> Vec<i32> {
    match module {
        "02_04.MES" if flag == 0 => vec![3, 4, 5],
        "02_04.MES" => vec![5, 4, 3],
        "02_05.MES" => vec![2, 1, 1, 1, 1, 1, 2, 2, 3, 3, 100, 2, 2, 1, 2, 1, 1, 2, 3],
        "02_06.MES" => vec![
            2, 1, 1, 1, 1, 1, 2, 2, 100, 2, 2, 1, 2, 1, 1, 2, 2, 100, 2, 1, 1, 1, 1, 1, 2, 2, 100,
            2, 2, 1, 2, 1, 1, 2, 2, 100, 2, 1,
        ],
        "02_07.MES" => {
            let mut inputs = Vec::new();
            for answer in questions {
                inputs.extend([2, 1, answer]);
            }
            inputs.extend([2, 1, 1, 1, 1, 1, 2, 2, 100, 2, 2, 1, 2, 3]);
            inputs
        }
        _ => Vec::new(),
    }
}

/// Cold-decode every stable wait. The final message precedes the original soot effect.
#[test]
#[ignore = "requires installed scenarios, VO cues and both R27 apartment checkpoints"]
fn installed_second_chapter_nested_routes() -> Result<()> {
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
    for (flag, key, questions, stop_inside) in [
        (0, "KIMATEN_R28_MAIN", [4, 3, 2, 1], false),
        (3, "KIMATEN_R28_ALT", [1, 2, 3, 4], false),
        (3, "KIMATEN_R28_ALT", [1, 3, 4, 2], true),
        (3, "KIMATEN_R28_ALT", [4, 2, 1, 3], true),
    ] {
        let mut room = Room::decode_checkpoint(&fs::read(path(key)?)?)?;
        room.loaded_module = Some(Arc::new(load(&room.scenario)?));
        room.validate(&opening, &lib)?;
        let mut cursors: BTreeMap<String, usize> = BTreeMap::new();
        let mut calls = Vec::new();
        let inner_pc = [0x7821usize, 0x8663, 0xa2d3, 0xb397][questions[3] as usize - 1];
        let mut finished = false;
        let mut nested_pages = 0;
        let mut strip_calls = 0;
        let trace = std::env::var_os("KIMATEN_R28_SLOTS").map(PathBuf::from);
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
                let data = room.checkpoint()?;
                if let Some(trace) = trace.as_ref().filter(|_| !stop_inside) {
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
                if room.scenario == "02_07_Q2.MES" {
                    let callers = &serde_json::to_value(&room.vm)?["callers"];
                    assert_eq!(callers.as_array().map(Vec::len), Some(2));
                    assert_eq!(callers[0]["name"], "02_04.MES");
                    assert_eq!(callers[0]["return_pc"], 0x267);
                    assert_eq!(callers[1]["name"], "02_07.MES");
                    assert_eq!(callers[1]["return_pc"], inner_pc + 1);
                    assert!((175..=178).all(|index| room.vm.vars.byte(index) == 1));
                    nested_pages += 1;
                    if stop_inside {
                        finished = true;
                        break;
                    }
                }
                if room.scenario == "02_04.MES" && room.label() == Some(507) {
                    assert_eq!(room.wait, Wait::Message);
                    assert_eq!(room.wait_pc(), 0x3aec0);
                    assert!((810..815).all(|i| room.vm.vars.byte(i) == 1));
                    assert_eq!(room.vm.vars.byte(815), 0);
                    assert!(room.notebook_acquired());
                    assert_eq!(nested_pages, 25);
                    assert_eq!(strip_calls, 12);
                    let expected = if flag == 0 {
                        ["02_05.MES", "02_06.MES", "02_07.MES", "02_07_Q2.MES"]
                    } else {
                        ["02_07.MES", "02_07_Q2.MES", "02_06.MES", "02_05.MES"]
                    };
                    assert_eq!(
                        calls
                            .iter()
                            .map(|(_, _, target): &(String, usize, String)| target.as_str())
                            .collect::<Vec<_>>(),
                        expected
                    );
                    finished = true;
                    break;
                }
            }
            let response = match &mut room.wait {
                Wait::Action(_)
                | Wait::Hotspot { .. }
                | Wait::Navigation { .. }
                | Wait::Choice { .. } => {
                    let cursor = cursors.entry(room.scenario.clone()).or_default();
                    let inputs = decisions(&room.scenario, flag, questions);
                    let answer = *inputs
                        .get(*cursor)
                        .context("unexpected extra interactive wait")?;
                    *cursor += 1;
                    Some(answer)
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
                Wait::RevealStrip {
                    step, frames, mask, ..
                } => {
                    assert_eq!(mask.index, 300);
                    assert_eq!(mask.rect[2..], [1280, 42]);
                    strip_calls += 1;
                    *step = *frames;
                    None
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

        assert!(finished, "did not reach the expected scene boundary");
    }
    Ok(())
}
