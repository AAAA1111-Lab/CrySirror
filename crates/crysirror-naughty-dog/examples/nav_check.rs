// SPDX-License-Identifier: MPL-2.0
//! Print a package's splines (length, closed/linear) and nav meshes, and
//! the nav path between two spawners when named.
//!
//! `nav_check PACKAGE.pak [FROM-SPAWNER TO-SPAWNER]`
use anyhow::{Context, Result};
use crysirror_core::service::MemoryAssetReader;
use crysirror_naughty_dog::{mesh, nav, package::Directory, scene};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let source = MemoryAssetReader(std::fs::read(&args[0])?.into());
    let directory = Directory::read(&source)?;
    let p = mesh::Loaded::read(&source, 256 << 20)?;
    // Diagnostic only: exact authored polygon vertices; no geometry edits,
    // runtime navigation or player placement. Parent frames remain explicit.
    // Preserve retail big-endian 80-byte polygons for independent execution
    // of the NavMap rasterizer (2B4328). JSON alone omits neighbours and flags.
    if let Some(dir)=std::env::var_os("ND_NAV_RETAIL_RECORDS_DIR") {
        let dir=std::path::PathBuf::from(dir);
        for item in directory.items.iter().filter(|i|i.kind=="NAV_MESH_1") {
            let at=item.payload_offset as usize;
            let m=nav::NavMesh::read(&p,at)?;
            let base=p.ptr(at+0x34)?;
            let n=80*m.polys.len();
            let bytes=p.data.get(base..base+n).context("nav polygon array overrun")?;
            std::fs::write(dir.join(format!("{:08x}.bin",m.id)),bytes)?;
            let desc=serde_json::json!({"name":m.name,"id":m.id,"parent":m.parent,
                "origin":m.origin.to_array(),"count":m.polys.len()});
            std::fs::write(dir.join(format!("{:08x}.json",m.id)),serde_json::to_vec(&desc)?)?;
        }
        return Ok(());
    }
    if std::env::var_os("ND_NAV_POLYS_JSON").is_some() {
        let rows = nav::nav_meshes(&p, &directory)?.into_iter().map(|m| {
            let polys: Vec<_> = m.polys.iter().map(|q| q.vertices[..q.count].iter()
                .map(|v| (m.origin + *v).to_array()).collect::<Vec<_>>()).collect();
            serde_json::json!({"name":m.name, "parent":m.parent, "polys":polys})
        }).collect::<Vec<_>>();
        println!("{}", serde_json::to_string(&rows)?);
        return Ok(());
    }
    let verbose = std::env::var_os("ND_NAV_SPLINE_RECORDS").is_some();
    for s in nav::splines(&p, &directory)? {
        println!("spline {:08x} parent {:?} points {} closed {} linear {} length {:.3}", s.id, s.parent.map(|v| format!("{v:08x}")), s.points.len(), s.closed(), s.linear(), s.length());
        if verbose {
            println!("  properties {:x?} authored points {:?}", s.properties, s.points);
        }
    }
    let mut navigation = nav::Navigation::default();
    for m in nav::nav_meshes(&p, &directory)? {
        println!("nav mesh {} polys {} links {} origin {:?}", m.name, m.polys.len(), m.links.len(), m.origin);
        navigation.add(m);
    }
    if args.len() == 3 {
        let mut spawners = Vec::new();
        for item in directory.items.iter().filter(|i| i.kind == "SPAWNER_GROUP") {
            spawners.extend(scene::spawner_records(&p, item.payload_offset as usize)?);
        }
        let at = |n: &str| {
            if n.contains(',') {
                let values: Vec<f32> = n.split(',').map(str::parse).collect::<std::result::Result<_,_>>()?;
                anyhow::ensure!(values.len()==3,"expected x,y,z");
                Ok(glam::vec3(values[0],values[1],values[2]))
            } else {
                spawners.iter().find(|s| s.name == n).map(|s| glam::Vec3::from_array(s.position)).with_context(|| format!("no spawner {n}"))
            }
        };
        let (a, b) = (at(&args[1])?, at(&args[2])?);
        println!("endpoints {a:?} {:?}; {b:?} {:?}", navigation.find(a), navigation.find(b));
        if std::env::var_os("ND_NAV_NEAREST").is_some() {
            for point in [a,b] {
                let mut distances=Vec::new();
                for mesh in &navigation.meshes {
                    for (i,p) in mesh.polys.iter().enumerate() {
                        for k in 0..p.count {
                            let start=mesh.origin+p.vertices[k];let span=p.vertices[(k+1)%p.count]-p.vertices[k];
                            let at=start+span*((point-start).dot(span)/span.length_squared().max(1e-12)).clamp(0.,1.);
                            distances.push((point.distance(at),at,&mesh.name,i));
                        }
                    }
                }
                distances.sort_by(|u,v|u.0.total_cmp(&v.0));
                println!("closest poly boundary {point:?}: {:?}",distances.first());
            }
        }
        match navigation.path(a, b) {
            Some(path) => println!("path {:.2} m, {} points: {:?}", path.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>(), path.len(), path),
            None => println!("no path"),
        }
    }
    Ok(())
}
