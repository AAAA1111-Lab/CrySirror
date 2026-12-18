// SPDX-License-Identifier: MPL-2.0
//! Keep the decoder and menu responsive during campaign preloads.
//! Workers own CPU data only. All game state, uploads and draw order
//! remain on the session thread. Dropping the queue discards stale results.
use super::{AssetReader, Directory, MAX_TEXTURE, MODEL_LIMIT, PACKAGE_LIMIT, Session, read_all};
use crate::{
    mesh::{Loaded, Mesh},
    probes::ProbeField,
    scene,
};
use anyhow::{Context, Result};
use crysirror_asset::interchange::glb::Document;
use std::{
    sync::{Arc, mpsc},
    time::Instant,
};

pub(super) fn enabled(session: &Session) -> bool {
    cfg!(any(
        target_os = "macos",
        target_os = "windows",
        target_os = "linux"
    )) && session.movie_video
        && session.story_movie_options.is_some()
        && !session.started
}

pub(super) struct Job<T>(mpsc::Receiver<Result<T>>);

impl<T: Send + 'static> Job<T> {
    pub fn start(work: impl FnOnce() -> Result<T> + Send + 'static) -> Result<Self> {
        let (tx, rx) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("nd-movie-load".into())
            .spawn(move || {
                let _ = tx.send(work());
            })?;
        Ok(Self(rx))
    }

    pub fn poll(&self, playing: bool) -> Result<Option<T>> {
        // During playback never wait. After a skip allow a short sleep
        // instead of spinning when there is no movie clock to service.
        let budget = std::time::Duration::from_millis(if playing { 0 } else { 4 });
        match self.0.recv_timeout(budget) {
            Ok(result) => result.map(Some),
            Err(mpsc::RecvTimeoutError::Timeout) => Ok(None),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                anyhow::bail!("ND movie load worker exited")
            }
        }
    }
}

pub(super) type ClipIndex = std::collections::HashMap<String, std::collections::HashSet<u32>>;

/// Index only names. In particular, never inflate the VRAM tail or keep
/// unrelated actor packages resident to find the first scripted animation.
/// An unreadable directory stays on the ordinary fallible lookup path.
pub(super) fn clip_index(
    actors: &super::ArchiveMount,
    paths: std::collections::BTreeSet<String>,
) -> ClipIndex {
    paths
        .into_iter()
        .filter_map(|path| {
            let reader = actors.open_entry(&path).ok()?;
            let dir = Directory::read(reader.as_ref()).ok()?;
            let ids = dir
                .items
                .iter()
                .filter(|i| i.kind == "ANIM")
                .map(|i| super::sid(&i.name))
                .collect();
            Some((path, ids))
        })
        .collect()
}

pub(super) struct Package {
    pub package: Arc<dyn AssetReader>,
    pub loaded: Loaded,
    pub meshes: Vec<Mesh>,
    pub read_ms: u128,
    pub decode_ms: u128,
}

pub(super) fn read(reader: Arc<dyn AssetReader>) -> Result<Package> {
    let start = Instant::now();
    let package = Arc::new(crysirror_core::service::MemoryAssetReader(
        read_all(reader.as_ref(), PACKAGE_LIMIT)?.into(),
    ));
    let read_ms = start.elapsed().as_millis();
    let loaded = Loaded::read(package.as_ref(), PACKAGE_LIMIT)?;
    let meshes = scene::meshes_of(&loaded, &loaded.directory)?;
    Ok(Package {
        package,
        loaded,
        meshes,
        read_ms,
        decode_ms: start.elapsed().as_millis(),
    })
}

pub(super) enum Model {
    Ready(Vec<u8>),
    Split(Vec<Mesh>),
}

pub(super) fn export(name: &str, doc: &Document, count: usize) -> Result<Option<Vec<u8>>> {
    match doc.to_glb() {
        Ok(glb) if glb.len() <= MODEL_LIMIT => Ok(Some(glb)),
        Err(e) if count <= 1 => Err(e).with_context(|| format!("{name}: single mesh export")),
        _ => Ok(None),
    }
}

pub(super) fn encode(
    name: &str,
    meshes: Vec<Mesh>,
    package: &dyn AssetReader,
    directory: &Directory,
    probes: &ProbeField,
) -> Result<Model> {
    let probes = (!probes.is_empty()).then_some(probes);
    let doc = scene::document_lit(name, &meshes, package, directory, MAX_TEXTURE, probes, None)?;
    Ok(match export(name, &doc, meshes.len())? {
        Some(glb) => Model::Ready(glb),
        None => Model::Split(meshes),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uc3_pending_load_yields_and_errors_reach_the_owner() -> Result<()> {
        let (tx, rx) = mpsc::channel();
        let pending = Job::start(move || -> Result<()> {
            rx.recv()?;
            anyhow::bail!("bad mesh")
        })?;
        assert_eq!(pending.poll(true)?, None);
        tx.send(())?;
        let error = pending
            .0
            .recv_timeout(std::time::Duration::from_secs(5))?
            .unwrap_err();
        assert_eq!(error.to_string(), "bad mesh");
        Ok(())
    }
}

#[cfg(all(test, feature = "runtime"))]
#[test]
#[ignore = "requires UC3 actor33 archive"]
fn uc3_disc_index_has_the_same_clip_ids_as_full_relocation() -> Result<()> {
    let base = std::path::PathBuf::from(std::env::var("ND_UC3_MAIN")?);
    let mount = super::tests::installed_archive_at(&base, "uc3-anim-index", "actor33.psarc")?;
    let name = "anim-london-pub-upstairs.pak";
    let idx = clip_index(&mount, [name.to_string(), "missing.pak".into()].into());
    let reader = mount.open_entry(name)?;
    let loaded = Loaded::read(reader.as_ref(), PACKAGE_LIMIT)?;
    let ids: std::collections::HashSet<_> = crate::anim::items(&loaded)
        .map(|(n, _)| super::sid(n))
        .collect();
    assert!(!idx[name].is_empty());
    assert_eq!(idx[name], ids);
    assert!(!idx.contains_key("missing.pak"));
    Ok(())
}
