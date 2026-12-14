use super::*;
use std::{collections::VecDeque, fs, io::Write, path::PathBuf};

#[test]
#[ignore = "requires the installed scenario archive, voice tracks and both R25 cross-chapter saves"]
fn installed_second_chapter_routes() -> Result<()> {
    let input = |key| {
        std::env::var_os(key)
            .map(PathBuf::from)
            .with_context(|| format!("set {key}"))
    };
    let assets = input("KIMATEN_SCENE_SCRIPTS")?;
    let cues = input("KIMATEN_ROOM_CUES")?;
    let load = |name: &str| Module::parse(name, fs::read(assets.join(name))?);
    let script = load("02.MES")?;
    let library = Library::load(load("LIBLARY.LIB")?)?;
    for (flag, seed) in [(0, "KIMATEN_MAIN02"), (3, "KIMATEN_ALT02")] {
        let mut room = Room::decode_checkpoint(&fs::read(input(seed)?)?)?;
        room.validate(&script, &library)?;
        assert_eq!((room.label(), room.wait_pc()), (Some(1), 0x2d9));
        let mut trace = std::env::var_os("KIMATEN_CHAPTER_TRACE")
            .map(PathBuf::from)
            .map(|d| fs::File::create(d.join(format!("second-{flag}.jsonl"))))
            .transpose()?;
        // Take the conversation on opposite sides of the investigation on the two routes.
        let mut decisions = VecDeque::from(if flag == 0 {
            vec![1, 4, 1, 1, 1, 1, 1, 1, 3, 2, 1, 100, 2]
        } else {
            vec![2, 1, 2, 4, 3, 1, 1, 100]
        });
        let mut chapter_pages = Vec::new();
        let mut crossed = false;
        let mut finished = false;
        for _ in 0..32_000 {
            assert_eq!(room.vm.vars.byte(101), flag);
            if let Some(f) = &mut trace {
                writeln!(f, "{}", room.diagnostics(&script, &library))?;
            }
            let response = match &mut room.wait {
                Wait::Message => {
                    if !crossed {
                        chapter_pages.push(room.label().unwrap());
                    }
                    None
                }
                Wait::LoadModule(path) => {
                    assert!(!crossed);
                    assert_eq!(path, "silky/script/02_02.MES");
                    assert_eq!(room.vm.label, Some(265));
                    assert_eq!(room.vm.pc, 0x2028d);
                    assert_eq!(chapter_pages, (1..=265).collect::<Vec<_>>());
                    room.module_loaded(&script, &library, load("02_02.MES")?)?;
                    crossed = true;
                    continue;
                }
                Wait::LoadVoice(path) => {
                    let name = path
                        .strip_prefix("silky/data/")
                        .context("unexpected voice path")?;
                    let track = VoiceTrack::from_bytes(path.clone(), &fs::read(cues.join(name))?)?;
                    room.voice_loaded(&script, &library, track)?;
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
                Wait::Action(_) | Wait::Hotspot { .. } => {
                    assert!(crossed);
                    let cold = Room::decode_checkpoint(&room.checkpoint()?)?;
                    cold.validate(room.loaded_module.as_deref().unwrap(), &library)?;
                    assert_eq!(cold.wait, room.wait);
                    assert_eq!(cold.vm.vars.byte(101), flag);
                    assert!(cold.previous_reads["02.MES"].contains(&265));
                    if let Some(answer) = decisions.pop_front() {
                        Some(answer)
                    } else {
                        assert_eq!(room.wait, Wait::Action([true, true, true, false]));
                        assert_eq!((room.vm.label, room.vm.pc), (Some(2), 0x241));
                        assert_eq!(
                            (110..=113)
                                .map(|i| room.vm.vars.byte(i))
                                .collect::<Vec<_>>(),
                            [1, 1, 3, 1]
                        );
                        assert!((0..6).all(|i| room.entry_status(i) == 2));
                        finished = true;
                        break;
                    }
                }
                _ => None,
            };
            room.reply(&script, &library, response)?;
        }
        assert!(
            finished,
            "the apartment investigation and conversation must return to the action menu"
        );
    }
    Ok(())
}

fn transfer_request(name: &str) -> Vec<u8> {
    let mut code = vec![0x33];
    code.extend_from_slice(name.as_bytes());
    code.push(0);
    for value in [0_i32, 21] {
        code.push(0x32);
        code.extend(value.to_be_bytes());
    }
    code.push(0x18);
    code
}

#[test]
fn self_transfer_keeps_acknowledged_pages_and_revisiting_restores_their_namespace() -> Result<()> {
    let script = || message_services::scenario(transfer_request("SYNTHETIC.MES"));
    let library = Library::load(Module::parse("SYNTHETIC.LIB", vec![0; 9])?)?;
    let opening = script()?;
    let mut room = Room::enter(&opening, &library, &Scene::default())?;
    room.read_labels.insert(14);
    room.module_loaded(&opening, &library, script()?)?;
    assert!(room.read_labels.contains(&14));
    assert!(room.previous_reads.is_empty());

    let depart = || message_services::scenario(transfer_request("SECOND.MES"));
    let opening = depart()?;
    let mut returning = vec![0; 8];
    returning.extend(transfer_request("SYNTHETIC.MES"));
    let second = Module::parse("SECOND.MES", returning)?;
    let mut room = Room::enter(&opening, &library, &Scene::default())?;
    room.read_labels.insert(14);
    room.module_loaded(&opening, &library, second)?;
    assert!(room.read_labels.is_empty());
    room.read_labels.insert(8);
    room.module_loaded(&opening, &library, depart()?)?;
    assert!(room.read_labels.contains(&14));
    assert!(!room.read_labels.contains(&8));
    assert!(room.previous_reads["SECOND.MES"].contains(&8));
    Ok(())
}
