// SPDX-License-Identifier: MPL-2.0
//! The installed tanker volume's FP59 subtracts its signed AG detail normal.
//! The host volume evaluator adds it. For this one verified emitter, publish a
//! private linear detail image whose AG samples encode the negative vector.
use super::Directory;
use crate::{mesh::Loaded, particle::ParticleMaterial, texture::VramDesc};
use anyhow::{Result, ensure};
use crysirror_core::service::AssetReader;
use crysirror_image::ImageSurface;

pub(super) const MATERIAL: u32 = 0xbc41_b27f;
const EMITTER: u32 = 0x6d11_ac9d;
const OWNER: u32 = 0x0260_6bf4;
const DETAIL: u32 = 0x534a_d0cd;
const DETAIL_IMAGE: u32 = 0x4e46_00f0;

pub(super) enum Publication {
    Pending(ImageSurface),
    Ready(String),
}
impl Publication {
    pub(super) fn publish(&mut self, host: &mut dyn super::HostServices, client: super::ClientId) {
        let Self::Pending(image) = self else { return };
        // Stable, content-addressed generated image. Do not advance the
        // session's existing entity/model ID namespace or emitter seeds.
        if let Ok(path) = host.upload_rgba(client, DETAIL_IMAGE, image.width, image.height, &image.rgba) {
            *self = Self::Ready(path.relative().to_owned());
        }
    }

    pub(super) fn ready(&self) -> Option<&str> {
        match self { Self::Ready(path) => Some(path), Self::Pending(_) => None }
    }
}

pub(super) fn requests_detail(owner: u32, label: &str, emitters: &[u32]) -> bool {
    owner == OWNER && label == "fx-igc-tankerexplosion-3" && emitters.contains(&EMITTER)
}

pub(super) fn asset(
    pkg: &Loaded, table: usize, material: &ParticleMaterial, reader: &dyn AssetReader, directory: &Directory,
) -> Result<Option<ImageSurface>> {
    let Some(v) = material.volume.as_ref().filter(|v| !v.linear_heat) else { return Ok(None) };
    if material.samplers.get(v.slots[4]) != Some(&DETAIL) { return Ok(None); }

    let count = pkg.u32(table + 12)? as usize;
    ensure!(count <= 4096, "ND material table size");
    let mats = pkg.ptr(table + 32)?;
    let programs = pkg.ptr(table + 28)?;
    let Some(m) = (0..count).filter_map(|i| pkg.ptr(mats + 4*i).ok())
        .find(|m| pkg.u32(m + 24).ok() == Some(MATERIAL)) else { return Ok(None) };
    if pkg.u32(m + 12)? != 5 { return Ok(None); }
    let passes = pkg.ptr(m + 16)?;
    for i in 0..5 {
        let data = pkg.ptr(pkg.ptr(passes + 4*i)? + 16)?;
        let idx = usize::from(pkg.u16(data)?);
        if idx >= pkg.u32(table + 8)? as usize { return Ok(None); }
        let fp = pkg.ptr(programs + 16*idx + 12)?;
        let len = pkg.u32(fp)? as usize;
        if len != 0x840 { return Ok(None); }
        let start = fp + pkg.u32(fp + 16)? as usize;
        let Some(words) = pkg.data.get(start..start + len) else { return Ok(None) };
        if words.iter().fold(0xcbf29ce484222325u64, |acc, &b| (acc ^ u64::from(b)).wrapping_mul(0x100000001b3))
            != 0x097056ea0dff6bd5 {
            return Ok(None);
        }
    }
    let Some(item) = directory.items.iter().filter(|i| i.kind == "VRAM_DESC")
        .find(|i| pkg.u32(i.payload_offset as usize + 12).ok() == Some(DETAIL)) else { return Ok(None); };
    // BC3, straight ARGB channel routing in the texture descriptor, read
    // through the existing linear normal binding. Never modify shared art.
    if pkg.u32(item.payload_offset as usize + 20)? != 0x0800_aae4 { return Ok(None); }
    let sign_tex = VramDesc::read(reader, item.payload_offset)?;
    if sign_tex.faces != 1 { return Ok(None); }
    let mut surface = sign_tex.decode(reader, directory.texture_base)?;
    for px in surface.rgba.chunks_exact_mut(4) {
        px[1] = 255 - px[1];
        px[3] = 255 - px[3];
    }
    Ok(Some(surface))
}

pub(super) fn detail_inputs(
    material: u32, owner: u32, emitter: u32, label: &str, current: &[String; 6], native_detail: Option<&str>,
) -> [String; 6] {
    let mut out = current.clone();
    if material == MATERIAL && requests_detail(owner, label, &[emitter])
        && let Some(normal) = native_detail {
        // LitVolume detail = T0,T2,T3,T4,T5,T6-and-T7. T4 is not coverage.
        out[3] = normal.to_owned();
    }
    out
}

#[cfg(all(test, feature = "runtime"))]
mod tests {
    use super::*;
    use crate::{game::ModuleSource, particle, scene};
    use crate::adapter::tests::installed_archive;
    use crate::adapter::{sid, PACKAGE_LIMIT};
    use crysirror_core::vfs::VfsProvider;

    #[test]
    #[ignore = "requires installed BCAS20097; offline material only"]
    fn installed_p660_tanker_smoke_uses_isolated_native_detail_normal() -> Result<()> {
        let a = installed_archive("tanker-detail", "pak22.psarc")?;
        let d = installed_archive("tanker-detail-dc", "dc1.psarc")?;
        let r = a.open("particle.pak")?;
        let p = Loaded::read(r.as_ref(), PACKAGE_LIMIT)?;
        let item = p.directory.items.iter().find(|x| x.kind=="MATERIAL_TABLE_1").unwrap();
        let lookup = particle::materials(&p,item.payload_offset as usize)?;
        let owner = Loaded::read(a.open("train-wreck-a-fg-ingame10.pak")?.as_ref(), PACKAGE_LIMIT)?;
        let group = owner.directory.items.iter().find(|x| x.kind=="SPAWNER_GROUP").unwrap();
        let spawns = scene::spawner_records(&owner,group.payload_offset as usize)?;
        let spawner = spawns.iter().find(|s|sid(&s.name)==OWNER).unwrap();
        let part = ModuleSource::read(&d,"part-trainwreck")?;
        let lib = particle::Library::parse("part-trainwreck",&part)?;
        let material = &lookup[&MATERIAL];
        let entry = lib.groups.iter().find(|(key, _)|spawner.properties.iter()
            .any(|(k,v)| *k == sid("particle-group") && matches!(v,crate::ss::Property::Str(n) if **key==sid(n)))).unwrap().1;
        assert!(requests_detail(OWNER,&spawner.name,entry));
        assert!(!requests_detail(OWNER, "lookalike-owner", entry));
        let effect = &lib.effects[&EMITTER];
        assert_eq!(effect.material,MATERIAL);
        assert_eq!(effect.pass_bucket,3);
        assert!(material.premultiplied_coverage && material.blend==(1,0x303));
        assert_eq!(material.volume.as_ref().unwrap().slots.map(|i|material.samplers[i]),
          [0xbda669e2,0x523fe82e,0x5d2c1074,0x0325c805,0x534ad0cd,0x33cddf7d,0x490871e5]);
        let image=asset(&p,item.payload_offset as usize,material,r.as_ref(),&p.directory)?.expect("original FP59 + T4");
        let tex=p.directory.items.iter().find(|x|x.kind=="VRAM_DESC" && p.u32(x.payload_offset as usize+12).ok()==Some(DETAIL)).unwrap();
        let raw=VramDesc::read(r.as_ref(),tex.payload_offset)?.decode(r.as_ref(),p.directory.texture_base)?;
        let q=(61 * raw.width as usize + 75)*4;
        let pixel=&raw.rgba[q..q+4];
        assert_eq!(pixel,&[0,89,0,189]);
        assert_eq!((image.width,image.height),(256,256));
        let decode = |tex:&[u8]| [tex[3],tex[1]].map(|v| 2.*f64::from(v)/255.-1.);
        let native = decode(pixel).map(|v|-v);
        let old=decode(pixel);
        let updated=decode(&image.rgba[q..q+4]);
        assert!((old[0]-native[0]).abs()>0.9 && (old[1]-native[1]).abs()>0.5);
        assert!(updated.into_iter().zip(native).all(|(a,b)|(a-b).abs()<1e-12));
        assert!(raw.rgba.chunks_exact(4).zip(image.rgba.chunks_exact(4)).all(|(a,b)|
            b==[a[0],255-a[1],a[2],255-a[3]]));

        let base=std::array::from_fn(|idx|format!("input-{idx}"));
        assert!(Publication::Pending(image).ready().is_none());
        let published=Publication::Ready("native-view".into());
        let mut expected=base.clone();
        expected[3]="native-view".into();
        assert_eq!(detail_inputs(effect.material,OWNER,EMITTER,&spawner.name,&base,published.ready()),expected);
        assert_eq!(detail_inputs(effect.material,OWNER,EMITTER,&spawner.name,&base,None),base);
        let later=lib.effects.values().find(|e|e.name=="igc-train-wreck-tankerexplode-a/smokeOut-emitter").unwrap();
        assert!(lookup[&later.material].volume.as_ref().unwrap().linear_heat);
        assert!(asset(&p,item.payload_offset as usize,&lookup[&later.material],r.as_ref(),&p.directory)?.is_none());
        let adjacent=lib.effects.iter().find(|(_,e)|e.name=="igc-train-wreck-tanker-fire-b/volumeSmoke-emitter").unwrap();
        assert_eq!(adjacent.1.material,MATERIAL);
        assert_eq!(detail_inputs(adjacent.1.material,OWNER,*adjacent.0,&spawner.name,&base,Some("native-view")),base);
        assert_eq!(detail_inputs(effect.material,OWNER^1,EMITTER,"other-owner",&base,Some("native-view")),base);
        assert_eq!(detail_inputs(effect.material,OWNER,EMITTER,"lookalike-owner",&base,Some("native-view")),base);
        Ok(())
    }
}
