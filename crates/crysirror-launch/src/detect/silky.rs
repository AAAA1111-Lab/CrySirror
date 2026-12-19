use super::*;
use std::io::Read;

pub(super) fn detect(
    dir: &SourcePath,
    names: &[String],
    name: &str,
    selected: Option<&str>,
) -> Result<Option<Plan>> {
    let Some(executable) = find(names, "kimaten_patch.exe") else {
        return Ok(None);
    };
    if selected.is_some_and(|file| !file.eq_ignore_ascii_case(executable)) {
        return Ok(None);
    }
    let root = dir.canonicalize()?;
    let file = dir.join(executable).canonicalize()?;
    ensure!(
        file.starts_with(&root),
        "Silky executable escapes source root"
    );
    let mut file = crate::source_path::SourceFile::open(file)?;
    ensure!(
        file.metadata()?.len() <= 8 << 20,
        "Silky executable metadata budget"
    );
    let mut bytes = Vec::new();
    file.by_ref().take((8 << 20) + 1).read_to_end(&mut bytes)?;
    crysirror_silky::verify_executable(&bytes)?;

    let mut mounts = Vec::new();
    for stem in ["script", "layer", "data", "music", "effect", "voice", "movie"] {
        let archive = format!("{stem}.arc");
        if stem == "movie" && find(names, &archive).is_none() { continue; }
        let source =
            find(names, &archive).with_context(|| format!("Silky title requires {archive}"))?;
        ensure!(
            dir.join(source).canonicalize()?.starts_with(&root),
            "Silky archive escapes source root"
        );
        mounts.push(ArchiveMount {
            source: source.clone(),
            target: format!("silky/{stem}"),
            fallback: false,
            options: json!({"format":"silky/arc"}),
        });
    }
    Ok(Some(Plan {
        engine: "Silky",
        project: project(
            name,
            [1280, 720],
            "silky",
            json!({"profile":"kimaten-patch-title","executable":executable}),
        ),
        profiles: Default::default(),
        mounts,
        evidence: Vec::new(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_other_selection_declines_and_a_filename_alone_cannot_match() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = SourcePath::local(tmp.path());
        let names = vec!["kimaten_patch.exe".to_string()];
        assert!(detect(&dir, &[], "test", None)?.is_none());
        assert!(detect(&dir, &names, "test", Some("other.exe"))?.is_none());
        std::fs::write(tmp.path().join(&names[0]), b"<StartUp>start.mes</StartUp>")?;
        assert!(detect(&dir, &names, "test", Some("KIMATEN_PATCH.EXE")).is_err());
        Ok(())
    }
}
