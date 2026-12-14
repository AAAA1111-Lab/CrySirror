// SPDX-License-Identifier: MPL-2.0
//! Inspect native static walkable surfaces and ledge records in a bounded area.
//! Usage: traversal_region X0 X1 Z0 Z1 Y0 Y1 PACKAGE.pak ...
//! Coordinates are those of the supplied level; this excludes moving/spawned bodies.
use anyhow::{Context, Result, ensure};
use crysirror_core::service::MemoryAssetReader;
use crysirror_naughty_dog::{collision, ground::Ground, mesh::Loaded};
fn main() -> Result<()> {
    let a: Vec<_> = std::env::args().skip(1).collect();
    ensure!(a.len() > 6, "expected X0 X1 Z0 Z1 Y0 Y1 PAK...");
    let b = a[..6]
        .iter()
        .map(|s| s.parse::<f32>())
        .collect::<Result<Vec<_>, _>>()?;
    let (x0, x1, z0, z1, y0, y1) = (b[0], b[1], b[2], b[3], b[4], b[5]);
    ensure!(
        [x1 - x0, z1 - z0, y1 - y0]
            .iter()
            .all(|n| (0.0..=100.).contains(n)),
        "invalid/too large native sample extent"
    );
    let mut floors = Ground::default();
    for path in &a[6..] {
        let p = Loaded::read(&MemoryAssetReader(std::fs::read(path)?.into()), 512 << 20)?;
        let o = collision::level_object(&p)?;
        floors.add_collision(&o.triangles);
        // Optional measured segment: test this path against the original
        // triangles and retain their package/index, PAT and sweep normal.
        // X Y Z DX DY DZ R; does not modify or place collision.
        if let Ok(spec)=std::env::var("ND_QUERY_SWEEP") {
            let v=spec.split(',').map(str::parse::<f32>).collect::<Result<Vec<_>,_>>()?;
            ensure!(v.len()==7, "expected X,Y,Z,DX,DY,DZ,R");
            let start=glam::Vec3::new(v[0],v[1],v[2]);
            let delta=glam::Vec3::new(v[3],v[4],v[5]);
            let lo=start.min(start+delta)-glam::Vec3::splat(v[6]);
            let hi=start.max(start+delta)+glam::Vec3::splat(v[6]);
            for (i,t) in o.triangles.iter().enumerate(){
                let [a,b,c]=t.vertices;
                if !a.min(b).min(c).cmple(hi).all() || !a.max(b).max(c).cmpge(lo).all() ||
                    (b-a).cross(c-a).length_squared()<1e-18 {continue;}
                if let Some((f,n))=crysirror_physics::sweep_ball_triangle(start,delta,v[6],t.vertices,1.)?{
                    println!("sweep {:?} triangle={i} t={f:.6} pat={:08x} normal={n:.5?} vertices={:.5?}",std::path::Path::new(path).file_name(),t.pat,t.vertices);
                }
            }
        }
        // Dump the disjoint corner set too when measuring a retail cover
        // request. Do not confuse an EDGE's low-cover bit with a CORNER flag.
        if std::env::var_os("ND_QUERY_COVER_FEATURES").is_some() {
            for (index, c) in o.features.corners.iter().enumerate() {
                let min=c.p0.min(c.p1);let max=c.p0.max(c.p1);
                if max.x<x0||min.x>x1||max.z<z0||min.z>z1||max.y<y0||min.y>y1 {continue}
                println!("corner {} {index} {:04x} {:?} {:?} {:?} {:?}",
                    std::path::Path::new(path).file_name().context("PAK")?.to_string_lossy(),
                    c.flags,c.p0.to_array(),c.p1.to_array(),c.n0.to_array(),c.n1.to_array());
            }
        }
        for (index, e) in o.features.edges.iter().enumerate() {
            let min = e.p0.min(e.p1);
            let max = e.p0.max(e.p1);
            if max.x < x0 || min.x > x1 || max.z < z0 || min.z > z1 || max.y < y0 || min.y > y1 {
                continue;
            }
            println!(
                "edge {} {index} {:04x} {:?} {:?} {:?} {:?}",
                std::path::Path::new(path)
                    .file_name()
                    .context("PAK")?
                    .to_string_lossy(),
                e.flags,
                e.p0.to_array(),
                e.p1.to_array(),
                e.n0.to_array(),
                e.n1.to_array()
            );
        }
    }
    floors.prepare();
    let walk_links = std::env::var_os("ND_QUERY_WALK_LINKS").is_some();
    for ix in 0..=((x1 - x0) * 2.).floor() as i32 {
        for iz in 0..=((z1 - z0) * 2.).floor() as i32 {
            let (x, z) = (x0 + 0.5 * ix as f32, z0 + 0.5 * iz as f32);
            let mut cap = y1;
            for _ in 0..12 {
                let Some(y) = floors.height(x, z, cap) else {
                    break;
                };
                if y < y0 {
                    break;
                }
                println!("floor {x} {z} {y:.3}");
                // Diagnostic planning grid, not a controller replay. Scene/static
                // rays approximate knee/chest clearance; moving props can differ.
                if walk_links {
                    for (dx,dz) in [(0.5f32,0.),(-0.5,0.),(0.,0.5),(0.,-0.5)] {
                        let (tx,tz)=(x+dx,z+dz);
                        if tx<x0 || tx>x1 || tz<z0 || tz>z1 { continue; }
                        let Some(ty)=floors.height(tx,tz,y+0.55) else {continue};
                        if ty<y-0.55 || ty<y0 || ty>y1 {continue}
                        if [0.4,1.2].into_iter().any(|h|
                            floors.raycast([x,y+h,z],[tx+dx*0.59,y+h,tz+dz*0.59]).is_some()) {continue}
                        println!("walk {x} {y:.3} {z} {tx} {ty:.3} {tz}");
                    }
                }
                cap = y - 0.125;
            }
        }
    }
    Ok(())
}
