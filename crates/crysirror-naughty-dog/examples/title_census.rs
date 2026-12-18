// SPDX-License-Identifier: MPL-2.0
//! Read-only package census of an installed Uncharted 1–3 disc:
//!   cargo run --release -p crysirror-naughty-dog --example title_census -- GAME_DIR [LEVEL...]
//! Selects the title layout (`crysirror_naughty_dog::title`) from the
//! `pakNN` files, then for every level package (all levels, or those named)
//! reads the item directory, decodes every VRAM_DESC texture and the
//! PM_COLLECTION_2 prototype meshes, and reports the counts and the first
//! errors. Unique actor packages get the directory and texture pass.
use anyhow::{Context, Result};
use crysirror_core::{service::AssetReader, state::ClientId, vfs::VfsProvider};
use crysirror_naughty_dog::{levels, mesh, package::Directory, texture::VramDesc, title::TITLES};
use crysirror_resource::{ArchiveMount, DecodeContext, FormatRegistry, read_all};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// A read-only disc file.
struct File(std::fs::File, u64);
impl AssetReader for File {
    fn len(&self) -> crysirror_core::Result<u64> {
        Ok(self.1)
    }
    fn read_at(&self, offset: u64, out: &mut [u8]) -> crysirror_core::Result<usize> {
        std::os::unix::fs::FileExt::read_at(&self.0, out, offset).map_err(|e| crysirror_core::Error::Io(e.to_string()))
    }
}

#[derive(Default)]
struct Tally {
    packages: usize,
    missing: Vec<String>,
    kinds: BTreeMap<String, usize>,
    textures: usize,
    meshes: usize,
    triangles: usize,
    /// Material groups; those with pass-0 samplers; those whose first
    /// sampler names a texture of the same package.
    groups: [usize; 3],
    /// Background collision triangles, degenerate ones, and PAT words.
    collision: [usize; 2],
    pats: BTreeMap<u32, usize>,
    errors: BTreeMap<String, (usize, String)>,
}
impl Tally {
    fn error(&mut self, stage: &str, what: &str, e: anyhow::Error) {
        let entry = self.errors.entry(stage.into()).or_insert((0, format!("{what}: {e:#}")));
        entry.0 += 1;
    }
}

fn resolve(mount: &ArchiveMount, name: &str) -> Option<String> {
    let exact = format!("{name}.pak");
    if mount.exists(&exact) {
        return Some(exact);
    }
    let mut numbered = (0..100).map(|n| format!("{name}{n}.pak")).filter(|p| mount.exists(p));
    let first = numbered.next()?;
    numbered.next().is_none().then_some(first)
}

fn census(mount: &ArchiveMount, name: &str, meshes: bool, t: &mut Tally) {
    let Some(path) = resolve(mount, name) else {
        t.missing.push(name.into());
        return;
    };
    let result = (|| -> Result<()> {
        let bytes = read_all(mount.open(&path)?.as_ref(), 512 << 20)?;
        let p = crysirror_core::service::MemoryAssetReader(bytes.into());
        let directory = Directory::read(&p).context("directory")?;
        t.packages += 1;
        for item in &directory.items {
            *t.kinds.entry(item.kind.clone()).or_default() += 1;
        }
        let mut ids = BTreeSet::new();
        for item in directory.items.iter().filter(|i| i.kind == "VRAM_DESC") {
            match VramDesc::read(&p, item.payload_offset).and_then(|d| { ids.insert(d.id); d.decode(&p, directory.texture_base) }) {
                Ok(_) => t.textures += 1,
                Err(e) => t.error("texture", name, e),
            }
        }
        if meshes && directory.items.iter().any(|i| i.kind == "COLLISION_DATA_HAVOK_BG") {
            let loaded = mesh::Loaded::read(&p, 512 << 20).context("relocation")?;
            match crysirror_naughty_dog::collision::level_object(&loaded) {
                Ok(o) => {
                    t.collision[0] += o.triangles.len();
                    for tri in &o.triangles {
                        let [a, b, c] = tri.vertices;
                        if (b - a).cross(c - a).length() < 1e-6 { t.collision[1] += 1; }
                        *t.pats.entry(tri.pat).or_default() += 1;
                    }
                    if std::env::var_os("CENSUS_BOUNDS").is_some() && let Some(first) = o.triangles.first() {
                        let (mut lo, mut hi) = (first.vertices[0], first.vertices[0]);
                        for v in o.triangles.iter().flat_map(|t| t.vertices) { lo = lo.min(v); hi = hi.max(v); }
                        println!("  {name}: collision {} triangles, bounds {lo:?} .. {hi:?}", o.triangles.len());
                    }
                }
                Err(e) => t.error("collision", name, e),
            }
        }
        if meshes && directory.items.iter().any(|i| i.kind == "PM_COLLECTION_2") {
            let loaded = mesh::Loaded::read(&p, 512 << 20).context("relocation")?;
            for item in directory.items.iter().filter(|i| i.kind == "PM_COLLECTION_2") {
                match mesh::prototype_meshes(&loaded, item.payload_offset as usize) {
                    Ok(m) => {
                        t.meshes += m.len();
                        t.triangles += m.iter().flat_map(|m| &m.fragments).map(|f| f.triangles.len()).sum::<usize>();
                        for g in m.iter().flat_map(|m| &m.groups) {
                            t.groups[0] += 1;
                            if let Some(first) = g.material.samplers.first() {
                                t.groups[1] += 1;
                                t.groups[2] += usize::from(ids.contains(first));
                            }
                        }
                    }
                    Err(e) => t.error("mesh", name, e),
                }
            }
        }
        Ok(())
    })();
    if let Err(e) = result {
        t.error("package", name, e);
    }
}

fn report(label: &str, t: &Tally) {
    println!("{label}: {} packages read, {} missing, {} textures, {} prototype meshes, {} triangles",
        t.packages, t.missing.len(), t.textures, t.meshes, t.triangles);
    println!("  material groups {}, with samplers {}, first sampler in package {}", t.groups[0], t.groups[1], t.groups[2]);
    let mut pats: Vec<_> = t.pats.iter().collect();
    pats.sort_by(|a, b| b.1.cmp(a.1));
    println!("  collision triangles {}, degenerate {}, top PAT {:x?}", t.collision[0], t.collision[1], &pats[..pats.len().min(6)]);
    if !t.missing.is_empty() {
        println!("  missing (first 8): {:?}", &t.missing[..t.missing.len().min(8)]);
    }
    let top: Vec<_> = t.kinds.iter().filter(|(_, n)| **n > 0).map(|(k, n)| format!("{k}={n}")).collect();
    println!("  kinds: {}", top.join(" "));
    for (stage, (n, first)) in &t.errors {
        println!("  {stage} errors: {n}; first: {first}");
    }
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = Path::new(args.first().context("GAME_DIR")?);
    let main = root.join("PS3_GAME/USRDIR/build/main");
    let title = TITLES
        .into_iter()
        .find(|t| main.join(t.package_archive()).is_file() && main.join(t.manifest()).is_file())
        .context("no Uncharted level manifest")?;
    println!("title {} ({})", title.name, title.id);
    let text = std::fs::read_to_string(main.join(title.manifest()))?;
    let all = levels(&text)?;
    let wanted: BTreeSet<&str> = args[1..].iter().map(String::as_str).collect();
    let mut registry = FormatRegistry::default();
    crysirror_formats_arc::register(&mut registry)?;
    let mut context = DecodeContext::new(ClientId(1));
    context.limits.max_entry_size = 512 << 20;
    let open = |name: &str| -> Result<ArchiveMount> {
        let f = std::fs::File::open(main.join(name))?;
        let len = f.metadata()?.len();
        let file: std::sync::Arc<dyn AssetReader> = std::sync::Arc::new(File(f, len));
        let (_, archive) = registry.open(file, Some("sony/psarc"), &context)?;
        ArchiveMount::new(archive, context.clone())
    };
    let packages = open(&title.package_archive())?;
    let actors = open(title.actors)?;
    let (mut levels_tally, mut actor_tally) = (Tally::default(), Tally::default());
    let mut seen_packages = BTreeSet::new();
    let mut seen_actors = BTreeSet::new();
    for (name, level) in &all {
        if !wanted.is_empty() && !wanted.contains(name.as_str()) {
            continue;
        }
        for package in &level.packages {
            if seen_packages.insert(package.clone()) {
                census(&packages, package, true, &mut levels_tally);
            }
        }
        for actor in &level.actors {
            if seen_actors.insert(actor.clone()) {
                census(&actors, actor, false, &mut actor_tally);
            }
        }
    }
    println!("{} levels in the manifest", all.len());
    report("level packages", &levels_tally);
    report("actor packages", &actor_tally);
    Ok(())
}
