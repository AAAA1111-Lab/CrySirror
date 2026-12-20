// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::source_path::SourceFile;
use crysirror_yuris::{self as yuris, Config};
use std::io::Read;

fn bounded(root: &SourcePath, name: &str) -> Result<Vec<u8>> {
    let path = root.join(name).canonicalize()?;
    ensure!(
        path.starts_with(root.canonicalize()?),
        "YU-RIS source escapes game root"
    );
    let mut data = Vec::new();
    SourceFile::open(path)?
        .take(65_537)
        .read_to_end(&mut data)?;
    ensure!(data.len() <= 65_536, "YU-RIS startup source too large");
    Ok(data)
}

pub(super) fn detect(dir: &SourcePath, name: &str) -> Result<Option<Plan>> {
    // Original loose authoring structure. Archives and executable names alone
    // are not proof of a supported profile.
    let cfg = "system/ysconfig.txt";
    if !dir.join(cfg).is_file() {
        return Ok(None);
    }
    let root = yuris::project_folder(&bounded(dir, cfg)?)?;
    let start = format!("{root}/script/system_start.yst");
    let scripts = format!("{root}/script/UserScript");
    let title = format!("{root}/script/UserDesign/タイトル画面設計.txt");
    if !dir.join(&start).is_file() || !dir.join(&scripts).is_dir() || !dir.join(&title).is_file() {
        return Ok(None);
    }
    if !yuris::is_eris_bootstrap(&bounded(dir, &start)?)? {
        return Ok(None);
    }
    let mut paths = Vec::new();
    ensure!(
        dir.join(&scripts)
            .canonicalize()?
            .starts_with(dir.canonicalize()?),
        "YU-RIS scripts escape game root"
    );
    for filename in listing(&dir.join(&scripts))? {
        if filename.to_ascii_lowercase().ends_with(".txt")
            && dir.join(&scripts).join(&filename).is_file()
        {
            paths.push(format!("{scripts}/{filename}"));
            ensure!(paths.len() <= 128, "YU-RIS scenario count budget");
        }
    }
    let config = Config {
        root,
        scripts: paths,
        font: "default".into(),
    };
    config.validate()?;
    Ok(Some(Plan {
        engine: "YU-RIS / ERIS (loose source)",
        project: project(
            name,
            yuris::CANVAS,
            yuris::ENGINE_ID,
            serde_json::to_value(config)?,
        ),
        evidence: vec![
            FileEvidence {
                path: cfg.into(),
                identity: None,
            },
            FileEvidence {
                path: start,
                identity: None,
            },
        ],
        profiles: Default::default(),
        mounts: vec![],
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loose_profile_requires_original_markers() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path();
        for d in ["system", "game/script/UserScript", "game/script/UserDesign"] {
            std::fs::create_dir_all(p.join(d)).unwrap();
        }
        std::fs::write(
            p.join("system/ysconfig.txt"),
            b"PROJECTFOLDER[PROJECTFOLDER=\"./game\"]",
        )
        .unwrap();
        std::fs::write(
            p.join("game/script/UserDesign/タイトル画面設計.txt"),
            b"RETURN[]",
        )
        .unwrap();
        std::fs::write(
            p.join("game/script/UserScript/start.txt"),
            b"#SCENARIO_START",
        )
        .unwrap();
        let root = SourcePath::local(p);
        assert!(detect(&root, "sample").unwrap().is_none());
        std::fs::write(
            p.join("game/script/system_start.yst"),
            b"#SYSTEM_START\r\nGO[#=es.ERIS]\r\n",
        )
        .unwrap();
        let plan = detect(&root, "sample").unwrap().unwrap();
        assert_eq!(plan.project["clients"][0]["adapter"], yuris::ENGINE_ID);
        assert!(plan.mounts.is_empty());
    }
}
