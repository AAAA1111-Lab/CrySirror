use super::*;
use std::{fs, io::Write, path::PathBuf};

#[test]
#[ignore = "requires installed scripts, both accepted R24 checkpoints and voice cues"]
fn installed_main_cg_routes_enter_the_next_scenario() -> Result<()> {
    let dir = |key| {
        std::env::var_os(key)
            .map(PathBuf::from)
            .with_context(|| format!("set {key}"))
    };
    let scripts = dir("KIMATEN_SCENE_SCRIPTS")?;
    let cues = dir("KIMATEN_ROOM_CUES")?;
    let module = |name: &str| Module::parse(name, fs::read(scripts.join(name))?);
    let script = module("01_02.MES")?;
    let library = Library::load(module("LIBLARY.LIB")?)?;
    for (flag, seed) in [(0, "KIMATEN_MAIN450"), (3, "KIMATEN_ALT450")] {
        for animation in [true, false] {
            let mut room = Room::decode_checkpoint(&fs::read(dir(seed)?)?)?;
            room.validate(&script, &library)?;
            let output = std::env::var_os("KIMATEN_MAIN_CG_TRACE").map(PathBuf::from);
            let mut trace = output
                .as_ref()
                .map(|d| fs::File::create(d.join(format!("main-{flag}-{animation}.jsonl"))))
                .transpose()?;
            let mut calls = Vec::new();
            assert_eq!(room.recall_grants(&[3101, 3102, 3103, 3104, 3105, 3106, 3107, 3108]), 0);
            let mut transferred = false;
            for _ in 0..24_000 {
                calls.append(&mut room.cg_calls);
                if let Some(file) = &mut trace {
                    writeln!(file, "{}", room.diagnostics(&script, &library))?;
                }
                match &mut room.wait {
                    Wait::Message => {
                        let label = room.label().unwrap();
                        assert_eq!(room.vm.vars.byte(101), flag);
                        if let Some(d) = &output
                            && (matches!(
                                label,
                                450 | 452
                                    | 458
                                    | 471
                                    | 486
                                    | 506
                                    | 570
                                    | 618
                                    | 626
                                    | 650
                                    | 719
                                    | 750
                                    | 759
                                    | 760
                            ) || transferred)
                        {
                            let data = room.checkpoint()?;
                            fs::write(
                                d.join(format!(
                                    "{}-{flag}-{animation}-{label}.cursor",
                                    room.scenario
                                )),
                                &data,
                            )?;
                            let mut cold = Room::decode_checkpoint(&data)?;
                            cold.loaded_module = room.loaded_module.clone();
                            cold.validate(&script, &library)?;
                        }
                        if transferred {
                            break;
                        }
                    }
                    Wait::LoadModule(path) => {
                        assert_eq!(path, "silky/script/02.MES");
                        assert_eq!(room.label(), Some(760));
                        room.module_loaded(&script, &library, module("02.MES")?)?;
                        transferred = true;
                        continue;
                    }
                    Wait::LoadVoice(path) => {
                        let name = path.rsplit('/').next().unwrap();
                        let track =
                            VoiceTrack::from_bytes(path.clone(), &fs::read(cues.join(name))?)?;
                        room.voice_loaded(&script, &library, track)?;
                        continue;
                    }
                    Wait::Surface => {
                        if room.surface_tween().is_some() {
                            room.advance_surface(true)?;
                        }
                    }
                    Wait::CgTransition => {
                        room.cg.ramp.as_mut().unwrap().advance(true);
                    }
                    Wait::MessageFaceFade { step, steps, .. } => *step = *steps,
                    Wait::Cover { step, steps, .. } => *step = *steps,
                    Wait::CutIn { step, .. } => *step = 8,
                    Wait::AutoRead | Wait::CgAnimation => {
                        let setting = i32::from(room.wait == Wait::CgAnimation && animation);
                        room.reply(&script, &library, Some(setting))?;
                        continue;
                    }
                    _ => {}
                }
                room.reply(&script, &library, None)?;
            }
            if let Some(d) = output {
                fs::write(
                    d.join(format!("calls-{flag}-{animation}.json")),
                    serde_json::to_vec_pretty(&calls)?,
                )?;
            }
            assert_eq!(
                calls
                    .iter()
                    .filter(|(_, _, _, c)| matches!(c, crate::dynamic_cg::CgCommand::Load(_)))
                    .count(),
                13
            );
            assert!(transferred && room.scenario == "02.MES" && room.wait == Wait::Message);
            assert_eq!((room.label(), room.wait_pc()), (Some(1), 0x2d9));
            assert!(room.cg.planes.iter().all(Option::is_none));
            assert_eq!(room.recall_grants(&[3101, 3102, 3103, 3104, 3105, 3106, 3107, 3108]), 1);
            assert_eq!(room.scene.background, "silky/layer/BG009_00.AKB");
        }
    }
    Ok(())
}
