use super::chapter_three::{Chapter, replay};
use anyhow::{Context, Result};
use std::path::PathBuf;

#[test]
#[ignore = "requires installed scripts, voice cues and both earned label-250 checkpoints"]
fn installed_fourth_chapter_text_effect_to_apartment() -> Result<()> {
    let root = PathBuf::from(std::env::var_os("KIMATEN_R33_CHECKPOINTS").context("set KIMATEN_R33_CHECKPOINTS")?);
    for name in ["history-a.cursor", "history-b.cursor"] {
        replay(&root.join(name), Vec::new(), Chapter::FourthMap {
            label: 1, enabled: [false, false, true, true, true, false],
        })?;
    }
    Ok(())
}

#[test]
#[ignore = "requires installed scripts, voice cues and both earned label-250 checkpoints"]
fn installed_fourth_chapter_202_topics_and_nested_return() -> Result<()> {
    let root = PathBuf::from(std::env::var_os("KIMATEN_R33_CHECKPOINTS").context("set KIMATEN_R33_CHECKPOINTS")?);
    // One route enters 202 directly. The other reaches it from the inner
    // map in 103, reverses the topic order, and chooses different residents.
    for (name, inputs) in [
        ("history-a.cursor", vec![5, 1, 2, 3, 4, 1, 2]),
        ("history-b.cursor", vec![3, 5, 2, 4, 1, 3, 3, 2]),
    ] {
        replay(&root.join(name), inputs, Chapter::FourthMap {
            label: 35, enabled: [false, false, true, true, false, false],
        })?;
    }
    Ok(())
}

#[test]
#[ignore = "requires installed scripts, voice cues and earned chapter-four checkpoints"]
fn installed_fourth_chapter_apartment_visits_and_departure() -> Result<()> {
    let root = PathBuf::from(std::env::var_os("KIMATEN_R33_CHECKPOINTS").context("set KIMATEN_R33_CHECKPOINTS")?);
    let conversations = [2, 1, 2, 1, 2, 1, 2, 2, 1, 2, 2, 1, 3];
    for (name, mut visits, module, label, pc) in [
        ("history-a.cursor", vec![5, 1, 2, 3, 4, 1, 2, 4, 3], "04_04.MES", 19, 0x1df3),
        ("history-b.cursor", vec![3, 4, 5, 2, 4, 1, 3, 2, 3], "04_05.MES", 140, 0xd4ae),
    ] {
        visits.extend(conversations);
        replay(&root.join(name), visits, Chapter::FourthPage { module, label, pc })?;
    }
    Ok(())
}

#[test]
#[ignore = "requires installed scripts, voice cues and the earned first chapter-four history"]
fn installed_fourth_chapter_decision_selects_distinct_exits() -> Result<()> {
    let root = PathBuf::from(std::env::var_os("KIMATEN_R33_CHECKPOINTS").context("set KIMATEN_R33_CHECKPOINTS")?);
    let start = root.join("history-a.cursor");
    let visits = [5, 1, 2, 3, 4, 1, 2, 4, 3, 2, 1, 2, 1, 2, 1, 2, 2, 1, 2, 2, 1, 3];
    for (answer, module, label, pc) in [
        (1, "05_BAD1.MES", 1, 0x30a),
        (2, "04_05.MES", 140, 0xd4ae),
    ] {
        let mut inputs = visits.to_vec();
        inputs.push(answer);
        replay(&start, inputs, Chapter::FourthPage { module, label, pc })?;
    }
    Ok(())
}

// Checkpoints are earned with normal chapter-three choices. Inputs below are
// action and region IDs. 100 returns from the hotspot map.
fn investigation(route: &str, flags: [u8; 4], decisions: &[i32]) -> Result<()> {
    let root =
        std::env::var_os("KIMATEN_R31_CHECKPOINTS").context("set KIMATEN_R31_CHECKPOINTS")?;
    let start = PathBuf::from(root).join(format!("{route}.cursor"));
    replay(
        &start,
        decisions.to_vec(),
        Chapter::Fourth { history: flags },
    )
}

#[test]
#[ignore = "requires the installed Kimaten scripts, voice cues and earned SK02 checkpoint"]
fn installed_fourth_chapter_full_0() -> Result<()> {
    investigation("full-0", [0, 1, 1, 0], &[1, 3, 1, 2, 4, 100, 2, 3])
}

#[test]
#[ignore = "requires the installed Kimaten scripts, voice cues and earned SK02 checkpoint"]
fn installed_fourth_chapter_cross_0() -> Result<()> {
    investigation(
        "cross-0",
        [0, 0, 0, 0],
        &[2, 1, 4, 4, 3, 3, 2, 2, 1, 1, 100, 2, 3],
    )
}

#[test]
#[ignore = "requires the installed Kimaten scripts, voice cues and earned SK02 checkpoint"]
fn installed_fourth_chapter_full_3() -> Result<()> {
    investigation("full-3", [3, 0, 0, 1], &[1, 4, 2, 3, 1, 100, 2, 2, 2, 2, 3])
}

#[test]
#[ignore = "requires the installed Kimaten scripts, voice cues and earned SK02 checkpoint"]
fn installed_fourth_chapter_cross_3() -> Result<()> {
    investigation(
        "cross-3",
        [3, 1, 1, 0],
        &[2, 2, 1, 4, 4, 4, 2, 2, 2, 3, 3, 3, 1, 1, 1, 100, 2, 2, 3],
    )
}

#[test]
#[ignore = "requires the installed scripts, cues and both earned label-177 backgrounds"]
fn installed_fourth_chapter_pulse_upgrade_and_release_on_both_routes() -> Result<()> {
    let root = std::env::var_os("KIMATEN_R32_CHECKPOINTS").context("set KIMATEN_R32_CHECKPOINTS")?;
    for route in ["full-0", "full-3"] {
        let start = PathBuf::from(&root).join(format!("{route}.cursor"));
        replay(&start, vec![], Chapter::FourthEffect)?;
    }
    Ok(())
}
