// SPDX-License-Identifier: MPL-2.0
//! Export only a named installed package draw's indices, positions and placements
//! for camera-space cull/clipping replay. No textures or archive edits.
use anyhow::{Context, Result};
use crysirror_capfs::{ambient_authority, fs::Dir};
use crysirror_core::{service::AssetReader, state::ClientId, vfs::VfsProvider};
use crysirror_naughty_dog::{mesh,scene};
use crysirror_resource::{ArchiveMount, DecodeContext, FormatRegistry};
use std::{
    io::{Read, Seek, SeekFrom},
    sync::{Arc, Mutex},
};

struct File(Mutex<crysirror_capfs::fs::File>, u64);
impl AssetReader for File {
    fn len(&self) -> crysirror_core::Result<u64> {
        Ok(self.1)
    }
    fn read_at(&self, offset: u64, out: &mut [u8]) -> crysirror_core::Result<usize> {
        let mut f = self.0.lock().map_err(|_| crysirror_core::Error::Io("file lock poisoned".into()))?;
        f.seek(SeekFrom::Start(offset)).and_then(|_| f.read(out)).map_err(|e| crysirror_core::Error::Io(e.to_string()))
    }
}

fn main() -> Result<()> {
    let root = std::env::args_os().nth(1).context("usage: raster_primitive GAME_ROOT ARCHIVE ENTRY MESH PRIMITIVE")?;
    let dir = Dir::open_ambient_dir(root, ambient_authority())?.open_dir("PS3_GAME/USRDIR/build/main")?;
    let archive_name=std::env::args().nth(2).context("ARCHIVE")?;
    let f = dir.open(archive_name)?;
    let len = f.metadata()?.len();
    let mut registry = FormatRegistry::default();
    crysirror_formats_arc::register(&mut registry)?;
    let mut context = DecodeContext::new(ClientId(1));
    context.limits.max_entry_size = 256 * 1024 * 1024;
    let (_, archive) = registry.open(Arc::new(File(Mutex::new(f), len)), Some("sony/psarc"), &context)?;
    let mount=ArchiveMount::new(archive,context)?;
    let entry=std::env::args().nth(3).context("ENTRY")?;
    let mi:usize=std::env::args().nth(4).context("MESH")?.parse()?;
    let pi:usize=std::env::args().nth(5).context("PRIMITIVE")?.parse()?;
    let r=mount.open(&entry)?;let loaded=mesh::Loaded::read(r.as_ref(),512<<20)?;
    let mut meshes=scene::meshes_of(&loaded,&loaded.directory)?;
    if std::env::args().nth(6).as_deref()==Some("art"){scene::place_art_group(&mut meshes);}
    let d=scene::document_lit(entry.trim_end_matches(".pak"),&meshes,r.as_ref(),&loaded.directory,16,None,None)?;
    let (name,prims)=d.meshes.get(mi).context("mesh")?;let p=prims.get(pi).context("primitive")?;
    let m=p.material.and_then(|i|d.materials.get(i)).context("material")?;
    println!("{}",serde_json::json!({"mesh":name,"primitive":pi,"material":m.name, "groups":meshes.iter().enumerate().flat_map(|(i,v)|v.groups.iter().filter(|g|g.material.name==m.name).map(move |g|serde_json::json!({"mesh":i,"flags":g.draw_flags,"fragments":[g.fragments.start,g.fragments.end],"state":g.material.state,"passes":g.material.passes}))).collect::<Vec<_>>(),"double_sided":m.double_sided,"alpha_mode":m.alpha_mode,"indices":p.indices,"positions":p.positions,"normals":p.normals,"aux":p.aux,
       "nodes":d.nodes.iter().map(|n|serde_json::json!({"name":n.name,"mesh":n.mesh,"t":n.translation,"r":n.rotation,"s":n.scale,"children":n.children})).collect::<Vec<_>>(),"roots":d.roots}));
    Ok(())
}
