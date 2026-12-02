//! Original FilePack bootstrap. Reads indexes and engine settings only; no
//! installer, external extractor, generated scenario or Windows DLL is run.
use super::*;
use crysirror_core::{service::AssetReader, state::ClientId};
use crysirror_resource::{ArchiveFormat, DecodeContext};
use std::{
    io::{Read, Seek, SeekFrom},
    sync::{Arc, Mutex},
};
struct Reader(Mutex<crate::source_path::SourceFile>);
impl AssetReader for Reader {
    fn len(&self) -> crysirror_core::Result<u64> {
        self.0
            .lock()
            .map_err(|_| crysirror_core::Error::Invalid("QLIE reader lock"))?
            .metadata()
            .map(|m| m.len())
            .map_err(|e| crysirror_core::Error::Io(e.to_string()))
    }
    fn read_at(&self, at: u64, out: &mut [u8]) -> crysirror_core::Result<usize> {
        let mut f = self
            .0
            .lock()
            .map_err(|_| crysirror_core::Error::Invalid("QLIE reader lock"))?;
        f.seek(SeekFrom::Start(at))
            .and_then(|_| f.read(out))
            .map_err(|e| crysirror_core::Error::Io(e.to_string()))
    }
}
pub(super) fn detect(dir: &SourcePath, names: &[String], name: &str) -> Result<Option<Plan>> {
    let prefix = find(names, "GameData").map(String::as_str).unwrap_or("");
    let root = dir.join(prefix).canonicalize()?;
    ensure!(
        root.starts_with(dir.canonicalize()?),
        "QLIE resource root escapes selected game"
    );
    if !root.is_dir() {
        return Ok(None);
    }
    let local = listing(&root)?;
    let format =
        crysirror_formats_arc::legacy_archive("qlie/pack").context("QLIE shared format missing")?;
    let mut files = with_ext(&local, "pack").cloned().collect::<Vec<_>>();
    ensure!(files.len() <= 128, "QLIE archive count budget");
    // Native dataN then update/patch archives, with numeric comparison.
    files.sort_by_key(|s| {
        let s = s.to_ascii_lowercase();
        let number = s
            .trim_start_matches("data")
            .trim_end_matches(".pack")
            .parse::<u32>()
            .ok();
        (number.is_none(), number.unwrap_or(0), s)
    });
    let mut mounts = Vec::new();
    let mut assets = std::collections::BTreeMap::new();
    let mut settings = None;
    let mut legacy_settings = None;
    let mut cx = DecodeContext::new(ClientId(1));
    cx.limits.max_entry_size = 1024 * 1024 * 1024;
    // Key companions remain scoped resources, not bytes serialized into the
    // launch plan. The same profile is retained by every runtime mount.
    let mut parameters = json!({});
    let executable = qlie_main_exe(dir, names);
    if let Some(executable) = &executable {
        parameters["executable"] = executable.clone().into();
    }
    let fkey = find(names, "key.fkey").cloned().or_else(|| {
        let dll = find(names, "DLL")?;
        let files = listing(&dir.join(dll)).ok()?;
        find(&files, "key.fkey").map(|file| format!("{dll}/{file}"))
    });
    if let Some(fkey) = fkey {
        parameters["fkey"] = fkey.into();
    } else if executable.is_none() {
        // No companion fkey and no executable key source: the native engine
        // falls back to its default (basic) cipher for encrypted entries.
        // A plain embedded pack_keyfile still takes precedence; an encrypted
        // one that cannot be decoded keeps entries Unsupported (see pack()).
        parameters["basic"] = true.into();
    }
    cx.parameters.insert("qlie/pack".into(), parameters.clone());
    let capability = dir.canonicalize()?;
    let resolver_root = capability.clone();
    cx.resolver = Some(Arc::new(move |name: &str| -> Result<Arc<dyn AssetReader>> {
        let path = crysirror_core::path::VfsPath::new(crysirror_core::path::Mount::Asset, name)
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let full = resolver_root.join(path.relative()).canonicalize()?;
        ensure!(full.starts_with(&resolver_root), "QLIE key companion escapes game root");
        Ok(Arc::new(Reader(Mutex::new(crate::source_path::SourceFile::open(full)?))))
    }));
    for file in files {
        let full = root.join(&file).canonicalize()?;
        ensure!(
            full.starts_with(&root),
            "QLIE archive escapes capability root"
        );
        let source = Arc::new(Reader(Mutex::new(crate::source_path::SourceFile::open(
            full,
        )?)));
        if format.probe(source.as_ref())?.confidence == 0 {
            continue;
        }
        cx.source_name = Some(if prefix.is_empty() { file.clone() } else { format!("{prefix}/{file}") });
        let archive = format.open(source, &cx)?;
        for e in archive.entries() {
            let path = e.path.replace('\\', "/");
            let logical = crysirror_qlie::program::canonical(&path)?;
            ensure!(assets.len() < 65536, "QLIE resource catalog limit");
            assets.insert(logical.clone(), path);
            if logical == "system/etc/game.txt" {
                settings = Some(crysirror_qlie::program::decode_text(
                    &crysirror_resource::read_all(archive.open(e.id, &cx)?.as_ref(), 65536)?,
                )?);
            } else if logical == "system/etc/game.dat" {
                // Older FilePack3.0 titles use the same CP932 INI payload
                // under game.dat. The archive cipher already decoded it.
                legacy_settings = Some(crysirror_qlie::program::decode_text(
                    &crysirror_resource::read_all(archive.open(e.id, &cx)?.as_ref(), 65536)?,
                )?);
            }
        }
        mounts.push(ArchiveMount {
            fallback: false,
            source: if prefix.is_empty() {
                file
            } else {
                format!("{prefix}/{file}")
            },
            target: "".into(),
            options: json!({"format":"qlie/pack","profile":"game"}),
        });
    }
    if mounts.is_empty() {
        return Ok(None);
    }
    // FilePack enumerates packed assets only. Native movie loaders also open
    // loose files below the installed Movie directory; keep actual names for
    // storage (notably macOS NFD) and composed/case-folded lookup keys.
    let mut movie_dirs = Vec::new();
    if let Some(movie) = find(names, "Movie") {
        movie_dirs.push(movie.clone());
    }
    if !prefix.is_empty() {
        if let Some(movie) = find(&local, "Movie") {
            movie_dirs.push(format!("{prefix}/{movie}"));
        }
    }
    for movie in movie_dirs {
        catalog_movies(dir, &movie, &mut assets)?;
    }
    let loose_overrides = catalog_loose_overrides(dir, names, &mut assets)?;
    if let Some(actual) = assets.get("system/etc/game.txt") {
        if let Some(text) = read_loose_text(dir, &capability, actual)? {
            settings = Some(text);
        }
    }
    if let Some(actual) = assets.get("system/etc/game.dat") {
        if let Some(text) = read_loose_text(dir, &capability, actual)? {
            legacy_settings = Some(text);
        }
    }
    ensure!(
        assets.contains_key("startup.s"),
        "QLIE original startup.s missing"
    );
    let settings = settings.or(legacy_settings)
        .context("QLIE original system/etc/game.txt or game.dat missing")?;
    let values = settings
        .lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_owned()))
        .collect::<std::collections::BTreeMap<_, _>>();
    let width = values
        .get("screenwidth")
        .context("QLIE ScreenWidth")?
        .parse::<u32>()?;
    let height = values
        .get("screenheight")
        .context("QLIE ScreenHeight")?
        .parse::<u32>()?;
    ensure!(
        (1..=8192).contains(&width) && (1..=8192).contains(&height),
        "QLIE screen geometry"
    );
    Ok(Some(Plan {
        engine: "QLIE",
        project: project(
            name,
            [width, height],
            "qlie",
            json!({
                "script":"startup.s",
                "assets":assets,
                "canvas":[width,height],
                "executable":executable,
                "loose_overrides":loose_overrides,
            }),
        ),
        mounts,
        profiles: std::collections::BTreeMap::from([(
            "game".into(),
            json!({"limits":{"max_entry_size":1024u64*1024*1024},"parameters":{"qlie/pack":parameters}}),
        )]),
        evidence: Vec::new(),
    }))
}

fn catalog_movies(
    dir: &SourcePath,
    movie: &str,
    assets: &mut std::collections::BTreeMap<String, String>,
) -> Result<()> {
    let capability = dir.canonicalize()?;
    let mut pending = vec![(movie.to_owned(), 0)];
    let mut visited = std::collections::BTreeSet::new();
    let mut files = std::collections::BTreeMap::new();
    while let Some((relative, depth)) = pending.pop() {
        ensure!(depth <= 8 && visited.len() < 1024, "QLIE movie directory budget");
        let directory = dir.join(&relative).canonicalize()?;
        ensure!(directory.starts_with(&capability), "QLIE movie directory escapes game root");
        ensure!(visited.insert(directory.to_string()), "QLIE cyclic movie directory");
        for entry in directory.read_dir()? {
            let entry = entry?;
            let name = entry.file_name().into_string().map_err(|_| anyhow::anyhow!("QLIE non-Unicode movie filename"))?;
            let actual = format!("{relative}/{name}");
            let full = dir.join(&actual).canonicalize()?;
            ensure!(full.starts_with(&capability), "QLIE movie file escapes game root");
            let metadata = full.metadata()?;
            if metadata.is_dir() {
                pending.push((actual, depth + 1));
            } else if metadata.is_file() {
                ensure!(files.len() < 4096, "QLIE movie file count budget");
                let logical = crysirror_qlie::program::canonical(&actual)?;
                ensure!(!files.contains_key(&logical), "QLIE ambiguous normalized movie filename: {logical}");
                files.insert(logical, actual);
            }
        }
    }
    for (logical, actual) in files {
        ensure!(assets.len() < 65536, "QLIE resource catalog limit");
        assets.entry(logical).or_insert(actual);
    }
    Ok(())
}

fn catalog_loose_overrides(
    dir: &SourcePath,
    names: &[String],
    assets: &mut std::collections::BTreeMap<String, String>,
) -> Result<Vec<String>> {
    let capability = dir.canonicalize()?;
    let mut visited = std::collections::BTreeSet::new();
    let mut files = std::collections::BTreeMap::new();
    let mut pending = Vec::new();
    for entry_name in names {
        if entry_name.starts_with('.') {
            continue;
        }
        let full = dir.join(entry_name).canonicalize()?;
        ensure!(
            full.starts_with(&capability),
            "QLIE loose asset escapes game root"
        );
        let metadata = full.metadata()?;
        if metadata.is_dir() {
            if matches!(
                entry_name.to_ascii_lowercase().as_str(),
                "gamedata" | "dll" | "savedata" | "movie"
            ) {
                continue;
            }
            pending.push((entry_name.clone(), 0usize));
        } else if metadata.is_file() {
            let logical = crysirror_qlie::program::canonical(entry_name)?;
            if assets.contains_key(&logical) {
                ensure!(files.len() < 4096, "QLIE loose override file count budget");
                ensure!(
                    !files.contains_key(&logical),
                    "QLIE ambiguous normalized loose filename: {logical}"
                );
                files.insert(logical, entry_name.clone());
            }
        }
    }
    while let Some((relative, depth)) = pending.pop() {
        ensure!(depth <= 8 && visited.len() < 1024, "QLIE loose override directory budget");
        let directory = dir.join(&relative).canonicalize()?;
        ensure!(
            directory.starts_with(&capability),
            "QLIE loose override directory escapes game root"
        );
        ensure!(visited.insert(directory.to_string()), "QLIE cyclic loose override directory");
        for entry in directory.read_dir()? {
            let entry = entry?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| anyhow::anyhow!("QLIE non-Unicode loose filename"))?;
            if name.starts_with('.') {
                continue;
            }
            let actual = format!("{relative}/{name}");
            let full = dir.join(&actual).canonicalize()?;
            ensure!(
                full.starts_with(&capability),
                "QLIE loose asset escapes game root"
            );
            let metadata = full.metadata()?;
            if metadata.is_dir() {
                pending.push((actual, depth + 1));
            } else if metadata.is_file() {
                ensure!(files.len() < 4096, "QLIE loose override file count budget");
                let logical = crysirror_qlie::program::canonical(&actual)?;
                ensure!(
                    !files.contains_key(&logical),
                    "QLIE ambiguous normalized loose filename: {logical}"
                );
                files.insert(logical, actual);
            }
        }
    }
    let mut loose = Vec::with_capacity(files.len());
    for (logical, actual) in files {
        ensure!(assets.len() < 65536, "QLIE resource catalog limit");
        loose.push(actual.clone());
        assets.insert(logical, actual);
    }
    loose.sort();
    Ok(loose)
}

fn read_loose_text(
    dir: &SourcePath,
    capability: &SourcePath,
    relative: &str,
) -> Result<Option<String>> {
    let candidate = dir.join(relative);
    let Ok(full) = candidate.canonicalize() else {
        return Ok(None);
    };
    ensure!(
        full.starts_with(capability),
        "QLIE loose asset escapes game root"
    );
    if !full.metadata()?.is_file() {
        return Ok(None);
    }
    let source = Reader(Mutex::new(crate::source_path::SourceFile::open(full)?));
    Ok(Some(crysirror_qlie::program::decode_text(
        &crysirror_resource::read_all(&source, 65536)?,
    )?))
}

fn is_tool_exe(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [
        "support", "setup", "config", "uninst", "launcher", "update", "crash",
    ]
    .iter()
    .any(|t| lower.contains(t))
}

fn has_qlie_icon_key(dir: &SourcePath, capability: &SourcePath, name: &str) -> bool {
    let Ok(full) = dir.join(name).canonicalize() else {
        return false;
    };
    if !full.starts_with(capability) {
        return false;
    }
    let Ok(file) = crate::source_path::SourceFile::open(full) else {
        return false;
    };
    let source = Reader(Mutex::new(file));
    let Ok(bytes) = crysirror_resource::read_all(
        &source,
        crysirror_resource::pe::MAX_PE_BYTES as u64,
    ) else {
        return false;
    };
    let Ok(pe) = crysirror_resource::pe::PeData::parse(&bytes) else {
        return false;
    };
    let Ok(resources) = pe.raw_resources(
        &crysirror_resource::pe::PeResourceName::Id(10),
        &|| Ok(()),
    ) else {
        return false;
    };
    const COMPONENT: &[u8] = b"\x06TImage\x0cIconKeyImage";
    resources.into_iter().any(|r| {
        matches!(
            r.name,
            crysirror_resource::pe::PeResourceName::Name(ref n)
                if n.eq_ignore_ascii_case("TFORM1")
        ) && r.bytes.starts_with(b"TPF0")
            && r.bytes.windows(COMPONENT.len()).any(|w| w == COMPONENT)
    })
}

fn qlie_main_exe(dir: &SourcePath, names: &[String]) -> Option<String> {
    let exes: Vec<&String> = with_ext(names, "exe")
        .filter(|n| !is_tool_exe(n))
        .collect();
    if let Some(e) = exes.iter().find(|e| {
        find(names, &format!("{e}.sig")).is_some() || find(names, &format!("{e}.emb")).is_some()
    }) {
        return Some((*e).clone());
    }
    if exes.len() <= 1 {
        return exes.first().map(|e| (*e).clone());
    }
    let sized: Vec<(String, u64)> = exes
        .into_iter()
        .map(|e| {
            let len = dir.join(e).metadata().map(|m| m.len()).unwrap_or(0);
            (e.clone(), len)
        })
        .collect();
    let max_pe = crysirror_resource::pe::MAX_PE_BYTES as u64;
    if let Ok(capability) = dir.canonicalize() {
        if let Some((best, _)) = sized
            .iter()
            .filter(|(n, len)| *len <= max_pe && has_qlie_icon_key(dir, &capability, n))
            .max_by_key(|(_, len)| *len)
        {
            return Some(best.clone());
        }
    }
    if let Some((best, _)) = sized
        .iter()
        .filter(|(_, len)| *len <= max_pe)
        .max_by_key(|(_, len)| *len)
    {
        return Some(best.clone());
    }
    sized.into_iter().max_by_key(|(_, len)| *len).map(|(n, _)| n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crysirror_core::{
        path::{Mount, VfsPath},
        service::ClientStorage,
        state::ClientId,
        vfs::MemoryProvider,
    };
    use crysirror_runtime::vfs::DiskVfs;

    #[test]
    fn loose_override_catalog_replaces_pack_spelling_and_skips_host_dirs() {
        let root = tempfile::tempdir().unwrap();
        let p = root.path();
        std::fs::create_dir_all(p.join("script/dvdmediacheck")).unwrap();
        std::fs::write(p.join("script/dvdmediacheck/list.txt"), b"").unwrap();
        std::fs::write(p.join("script/patch.s"), b"\\end\n").unwrap();
        std::fs::write(p.join("startup.s"), b"\\end\n").unwrap();
        std::fs::write(p.join("Readme.txt"), b"readme").unwrap();
        std::fs::write(p.join("ERRORLOG.txt"), b"err").unwrap();
        std::fs::write(p.join("game.exe"), b"MZ").unwrap();
        std::fs::create_dir_all(p.join("DLL")).unwrap();
        std::fs::write(p.join("DLL/Copyright.txt"), b"c").unwrap();
        std::fs::create_dir_all(p.join("GameData/System")).unwrap();
        std::fs::write(p.join("GameData/System/config.txt"), b"cfg").unwrap();
        std::fs::create_dir_all(p.join("SaveData")).unwrap();
        std::fs::write(p.join("SaveData/SavePath.txt"), b"save").unwrap();
        std::fs::create_dir_all(p.join(".hidden")).unwrap();
        std::fs::write(p.join(".hidden/ignore.txt"), b"hid").unwrap();

        let source = SourcePath::local(p);
        let names = listing(&source).unwrap();
        let mut assets = std::collections::BTreeMap::from([
            (
                "script/dvdmediacheck/list.txt".to_owned(),
                "Script/DVDMediaCheck/list.txt".to_owned(),
            ),
            ("startup.s".to_owned(), "Startup.s".to_owned()),
        ]);
        let loose = catalog_loose_overrides(&source, &names, &mut assets).unwrap();
        assert_eq!(
            loose,
            vec![
                "script/dvdmediacheck/list.txt",
                "script/patch.s",
                "startup.s",
            ]
        );

        assert_eq!(
            assets.get("script/dvdmediacheck/list.txt").map(String::as_str),
            Some("script/dvdmediacheck/list.txt")
        );
        assert_eq!(
            assets.get("script/patch.s").map(String::as_str),
            Some("script/patch.s")
        );
        assert_eq!(assets.get("startup.s").map(String::as_str), Some("startup.s"));
        for excluded in [
            "readme.txt",
            "errorlog.txt",
            "game.exe",
            "dll/copyright.txt",
            "gamedata/system/config.txt",
            "savedata/savepath.txt",
            ".hidden/ignore.txt",
        ] {
            assert!(!assets.contains_key(excluded), "unexpected catalog entry: {excluded}");
        }
    }

    #[test]
    fn loose_files_overlay_prefers_loose_then_higher_pack_then_lower_pack() {
        let assets_dir = tempfile::tempdir().unwrap();
        let state_dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(assets_dir.path().join("script/dvdmediacheck")).unwrap();
        std::fs::write(assets_dir.path().join("script/dvdmediacheck/list.txt"), b"").unwrap();

        let mut fs = DiskVfs::new(assets_dir.path(), state_dir.path()).unwrap();
        fs.register(ClientId(1), "qlie", "test").unwrap();

        let mut data0 = MemoryProvider::new();
        data0.insert("script/dvdmediacheck/list.txt", b"pack0".to_vec()).unwrap();
        data0.insert("shared.txt", b"from_pack0".to_vec()).unwrap();
        data0.insert("only0.txt", b"only0".to_vec()).unwrap();

        let mut data1 = MemoryProvider::new();
        data1.insert("script/dvdmediacheck/list.txt", b"pack1".to_vec()).unwrap();
        data1.insert("shared.txt", b"from_pack1".to_vec()).unwrap();

        // Mount data0 then data1 via normal mount_provider (LIFO), then LooseFiles on top.
        fs.mount_provider(ClientId(1), "", Arc::new(data0)).unwrap();
        fs.mount_provider(ClientId(1), "", Arc::new(data1)).unwrap();
        fs.mount_loose_files(
            ClientId(1),
            vec!["script/dvdmediacheck/list.txt".to_owned()],
        )
        .unwrap();

        let storage = fs.storage(ClientId(1)).unwrap();
        let list_path = VfsPath::new(Mount::Asset, "script/dvdmediacheck/list.txt").unwrap();
        assert!(storage.read(&list_path).unwrap().is_empty());
        assert_eq!(storage.open_asset(&list_path).unwrap().len().unwrap(), 0);
        assert!(storage.serving_container(&list_path).is_none());
        assert_eq!(
            storage.read(&VfsPath::new(Mount::Asset, "shared.txt").unwrap()).unwrap(),
            b"from_pack1"
        );
        assert_eq!(
            storage.read(&VfsPath::new(Mount::Asset, "only0.txt").unwrap()).unwrap(),
            b"only0"
        );
        assert_eq!(
            storage.metadata(Mount::Asset, "script/nonexistent.txt").unwrap(),
            None
        );
    }

    #[test]
    fn qlie_main_exe_skips_oversized_packed_exe_and_prefers_in_budget_candidate() {
        let root = tempfile::tempdir().unwrap();
        let p = root.path();
        std::fs::write(p.join("native_game.exe"), vec![0u8; 1000]).unwrap();
        let oversized = std::fs::File::create(p.join("packed_cn.exe")).unwrap();
        oversized
            .set_len(crysirror_resource::pe::MAX_PE_BYTES as u64 + 1024)
            .unwrap();
        std::fs::write(p.join("UnInstall.exe"), vec![0u8; 2000]).unwrap();

        let source = SourcePath::local(p);
        let names = listing(&source).unwrap();
        assert_eq!(qlie_main_exe(&source, &names).as_deref(), Some("native_game.exe"));
    }
}
