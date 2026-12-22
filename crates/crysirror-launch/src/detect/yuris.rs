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

fn collect_sources(
    root: &SourcePath,
    current: &str,
    depth: usize,
    extension: &str,
    entries: &mut usize,
    paths: &mut Vec<String>,
) -> Result<()> {
    ensure!(depth <= 7, "YU-RIS scenario nesting budget");
    let dir = root.join(current);
    ensure!(
        dir.canonicalize()?.starts_with(root.canonicalize()?),
        "YU-RIS scenario directory escapes game root"
    );
    for filename in listing(&dir)? {
        *entries += 1;
        ensure!(*entries <= 1024, "YU-RIS scenario discovery budget");
        let relative = format!("{current}/{filename}");
        let path = root.join(&relative);
        if path.is_dir() {
            collect_sources(root, &relative, depth + 1, extension, entries, paths)?;
        } else if filename.to_ascii_lowercase().ends_with(extension) && path.is_file() {
            ensure!(
                path.canonicalize()?.starts_with(root.canonicalize()?),
                "YU-RIS scenario file escapes game root"
            );
            paths.push(relative);
            ensure!(paths.len() <= 128, "YU-RIS scenario count budget");
        }
    }
    Ok(())
}

pub(super) fn detect(dir: &SourcePath, name: &str) -> Result<Option<Plan>> {
    // Original loose authoring structure. Archives and executable names alone
    // are not proof of a supported profile.
    let cfg = "system/ysconfig.txt";
    if !dir.join(cfg).is_file() {
        return detect_yst(dir, name);
    }
    let root = yuris::project_folder(&bounded(dir, cfg)?)?;
    let start = format!("{root}/script/system_start.yst");
    let scripts = format!("{root}/script/UserScript");
    if !dir.join(&start).is_file() || !dir.join(&scripts).is_dir() {
        return Ok(None);
    }
    let Some(profile) = yuris::bootstrap_profile(&bounded(dir, &start)?)? else {
        return Ok(None);
    };
    if !dir
        .join(format!("{root}/{}", profile.title_definition()))
        .is_file()
    {
        return Ok(None);
    }
    let mut paths = Vec::new();
    let mut entries = 0;
    collect_sources(dir, &scripts, 0, ".txt", &mut entries, &mut paths)?;
    paths.sort();
    let config = Config {
        root,
        scripts: paths,
        font: "default".into(),
        profile,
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

fn detect_yst(dir: &SourcePath, name: &str) -> Result<Option<Plan>> {
    let cfg = yuris::YST_PROJECT_CONFIG;
    let start = yuris::YST_SYSTEM_SOURCE;
    if !dir.join(cfg).is_file() || !dir.join(start).is_file() {
        return Ok(None);
    }
    let Some((canvas, sound)) =
        yuris::yst_project_settings(&bounded(dir, cfg)?, &bounded(dir, start)?)?
    else {
        return Ok(None);
    };
    let mut scripts = Vec::new();
    let mut entries = 0;
    collect_sources(dir, "script", 0, ".yst", &mut entries, &mut scripts)?;
    scripts.sort();
    let config = yuris::YstConfig {
        scripts,
        canvas,
        sound,
    };
    config.validate()?;
    Ok(Some(Plan {
        engine: "YU-RIS (standalone loose YST)",
        project: project(
            name,
            // Runtime requires an initial nonempty render target. The
            // monitor-sized VM does not execute or present until that
            // bootstrap target is replaced by admitted physical dimensions.
            if canvas == [0, 0] { [1, 1] } else { canvas },
            yuris::YST_ENGINE_ID,
            serde_json::to_value(config)?,
        ),
        evidence: [cfg, start]
            .into_iter()
            .map(|path| FileEvidence {
                path: path.into(),
                identity: None,
            })
            .collect(),
        profiles: Default::default(),
        mounts: vec![],
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standalone_yst_uses_plain_bootstrap_and_native_canvas() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path();
        std::fs::create_dir(p.join("config")).unwrap();
        std::fs::create_dir(p.join("script")).unwrap();
        std::fs::write(
            p.join(yuris::YST_PROJECT_CONFIG),
            b"SYSTEMMODE[RX=640 RY=480]
SYSTEMMODE[SOUND=1]",
        )
        .unwrap();
        let root = SourcePath::local(p);
        std::fs::write(
            p.join(yuris::YST_SYSTEM_SOURCE),
            b"#SOMETHING_ELSE
",
        )
        .unwrap();
        assert!(detect(&root, "sample").unwrap().is_none());
        std::fs::write(
            p.join(yuris::YST_SYSTEM_SOURCE),
            b"#SYSTEM_START
END[]",
        )
        .unwrap();
        let plan = detect(&root, "sample").unwrap().unwrap();
        assert_eq!(plan.project["clients"][0]["adapter"], yuris::YST_ENGINE_ID);
        assert_eq!(plan.project["canvas"], serde_json::json!([640, 480]));
        assert_eq!(
            plan.project["clients"][0]["config"]["scripts"],
            serde_json::json!(["script/system.yst"])
        );
        assert!(plan.mounts.is_empty());
    }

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
        assert!(
            plan.project["clients"][0]["config"]
                .get("profile")
                .is_none()
        );
        std::fs::create_dir_all(p.join("game/script/UserScript/addon/sub")).unwrap();
        std::fs::write(
            p.join("game/script/UserScript/addon/sub/opt.TXT"),
            b"#ADDON",
        )
        .unwrap();
        let plan = detect(&root, "sample").unwrap().unwrap();
        assert_eq!(
            plan.project["clients"][0]["config"]["scripts"],
            serde_json::json!([
                "game/script/UserScript/addon/sub/opt.TXT",
                "game/script/UserScript/start.txt"
            ])
        );
    }

    #[test]
    fn beta3_uses_its_own_title_marker_and_never_falls_back_to_beta4() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path();
        for d in [
            "system",
            "sample/script/UserScript",
            "sample/script/UserDefine",
            "sample/script/UserDesign",
        ] {
            std::fs::create_dir_all(p.join(d)).unwrap();
        }
        std::fs::write(
            p.join("system/ysconfig.txt"),
            b"PROJECTFOLDER[PROJECTFOLDER=\"./sample\"]",
        )
        .unwrap();
        std::fs::write(
            p.join("sample/script/system_start.yst"),
            b"#SYSTEM_START\nGOSUB[#=es.ERISMAIN]",
        )
        .unwrap();
        std::fs::write(
            p.join("sample/script/UserDesign/タイトル画面設計.txt"),
            b"RETURN[]",
        )
        .unwrap();
        std::fs::write(
            p.join("sample/script/UserScript/SCENARIO_START.txt"),
            b"#SCENARIO_START",
        )
        .unwrap();
        let root = SourcePath::local(p);
        assert!(detect(&root, "sample").unwrap().is_none());
        std::fs::write(
            p.join("sample/script/UserDefine/タイトル設計.txt"),
            b"RETURN[]",
        )
        .unwrap();
        let plan = detect(&root, "sample").unwrap().unwrap();
        assert_eq!(plan.project["clients"][0]["config"]["profile"], "eris092");
        #[cfg(unix)]
        {
            let elsewhere = tempfile::tempdir().unwrap();
            let script = elsewhere.path().join("outside.txt");
            std::fs::write(&script, b"#OUTSIDE").unwrap();
            std::os::unix::fs::symlink(script, p.join("sample/script/UserScript/escape.txt"))
                .unwrap();
            let error = detect(&root, "sample").err().unwrap();
            assert!(error.to_string().contains("escapes game root"));
        }
    }
}
