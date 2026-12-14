use super::*;
use serde::Deserialize;
use sha2::{Digest, Sha256};

#[test]
fn first_burst_uses_parent_and_child_random_streams_in_order() {
    let mut field = Soot::start(SootStyle::StillAir).unwrap();
    let seeds = [
        625644691, 1973661107, 1953896601, 4087596401, 3310491232, 750534796, 3030156252,
        1688066670, 3143739853,
    ];
    assert_eq!(field.seed_count(), seeds.len());
    field.tick(&seeds).unwrap();
    assert_eq!(field.pool.ticks_to_burst(), 18);
    assert_eq!(
        field.sprites().collect::<Vec<_>>(),
        [
            (0, [132, 668], 4),
            (1, [63, 602], 0),
            (2, [927, 603], 0),
            (3, [1026, 603], 0)
        ]
    );
    let bytes = serde_json::to_vec(&field).unwrap();
    let mut restored: Soot = serde_json::from_slice(&bytes).unwrap();
    restored.validate().unwrap();
    for f in [&mut field, &mut restored] {
        f.tick(&[123]).unwrap();
    }
    assert_eq!(field.pool, restored.pool);
}

#[test]
fn dense_phase_prefetch_matches_the_following_tick() -> Result<()> {
    let mut field = Soot::start(SootStyle::Draft)?;
    for _ in 0..260 {
        let [_, ahead] = field.overlay_phases().unwrap();
        field.tick(&vec![17; field.seed_count()])?;
        assert_eq!(field.overlay_phases().unwrap()[0], ahead);
    }
    assert_eq!(field.overlay_phases(), Some([512, 512]));
    assert!(Soot::start(SootStyle::Pale)?.overlay_phases().is_none());
    Ok(())
}

#[derive(Deserialize)]
struct Capture {
    mode: u32,
    steps: Vec<Step>,
}
#[derive(Deserialize)]
struct Step {
    seeds: Vec<u32>,
    sha256: String,
}

#[test]
#[ignore = "requires the private numeric reference trace from the installed game"]
fn installed_emitter_state_and_blits_match_reference_ticks() -> Result<()> {
    use anyhow::Context;
    let path = std::env::var_os("KIMATEN_R29_PARTICLES").context("set KIMATEN_R29_PARTICLES")?;
    let captures: Vec<Capture> = serde_json::from_slice(&std::fs::read(path)?)?;
    assert_eq!(captures.len(), 3);
    for (index, case) in captures.iter().enumerate() {
        assert_eq!(case.mode, index as u32);
        assert!(case.steps.len() >= 900);
        let mut field =
            Soot::start([SootStyle::StillAir, SootStyle::Draft, SootStyle::Pale][index])?;
        for step in &case.steps {
            field.tick(&step.seeds)?;
            let mut digest = Sha256::new();
            digest.update(field.pool.ticks_to_burst().to_le_bytes());
            digest.update((field.pool.sprites().count() as u32).to_le_bytes());
            for ((slot, s), (_, xy, alpha)) in field.pool.sprites().zip(field.sprites()) {
                digest.update((slot as u32).to_le_bytes());
                for f in s.position {
                    digest.update(f.to_le_bytes());
                }
                digest.update(s.delay.to_le_bytes());
                digest.update(case.mode.to_le_bytes());
                digest.update((-s.velocity[1]).to_le_bytes());
                digest.update(s.age().to_le_bytes());
                digest.update(s.amplitude.to_le_bytes());
                digest.update(s.phase.to_le_bytes());
                for n in xy {
                    digest.update(n.to_le_bytes());
                }
                digest.update([alpha]);
            }
            assert_eq!(
                format!("{:x}", digest.finalize()),
                step.sha256,
                "mode {} tick {}",
                case.mode,
                field.ticks
            );
        }
    }
    Ok(())
}
