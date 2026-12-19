// SPDX-License-Identifier: MPL-2.0
//! Conservative union of the three original A-1 bird shape domains.
//! No host center/radius proxy, and no reliance on the absence of a
//! reconstructed active collider to decide visibility.
use super::SpawnerRecord;
use anyhow::{Context,Result,ensure};
use glam::{Quat,Vec3};
use crate::{mesh::Loaded,skeleton};

#[derive(Clone,Copy)]
pub(super) struct Envelope {
    pub(super) lo:Vec3,
    pub(super) hi:Vec3,
}

impl Envelope {
    pub(super) fn from_source(pak:&Loaded,original:&SpawnerRecord,scale:[f32;3])->Result<Self>{
        let art=original.art_group.as_deref().context("original bird art")?;
        let valid=match original.name.as_str() {
            "raven-3"|"raven-4"=>original.process_type==0xc164_c134 && art=="raven",
            "toucan-1"=>original.process_type==0xdd75_df68 && art=="toucan",
            _=>false,
        };
        ensure!(valid && original.parent.is_none() && original.flags==0
            && (Vec3::from_array(scale)-Vec3::ONE).abs().max_element()<2e-7,
            "unexpected original bird anchor/scale");
        let rig=skeleton::of_package(pak)?.context("native bird rig")?;
        ensure!(rig.parents.first()==Some(&None),"unexpected original bird root parent");
        let mut groups=pak.directory.items.iter().filter(|i|i.kind=="COLLISION_DATA_FOREGROUND");
        let body=groups.next().context("original joint-owned bird shape")?.payload_offset as usize;
        ensure!(groups.next().is_none(),"ambiguous bird compound");
        let art_data=pak.directory.items.iter().find(|i|i.kind=="ARTGROUP_DATA"&&i.name==art)
            .context("original bird art group")?.payload_offset as usize;
        ensure!(pak.ptr(art_data+0x30)?+32==body && (pak.u32(body)?,pak.u32(body+4)?)==(0x1001,1),
            "unexpected bird shape reference");
        let piece=pak.ptr(pak.ptr(body+8)?)?;
        ensure!(pak.u32(piece)?==0,"bird body not on original root");
        let data=pak.ptr(piece+4)?;
        let mode=pak.ptr(data+0x9c)?;
        ensure!(pak.u32(data)?==2 && pak.data.get(mode)==Some(&5) && pak.u32(data+0x50)?==12,
            "unexpected native bird rigid compound mode");
        let points=pak.ptr(data+0x60)?;
        let n=pak.u32(data+0x4c)? as usize;
        ensure!((1..=64).contains(&n),"out-of-bounds bird geometry");
        let xyz=|at|->Result<Vec3>{Ok(Vec3::new(pak.f32(at)?,pak.f32(at+4)?,pak.f32(at+8)?))};
        let offset=xyz(data+0xc0)?;
        let mut radial=0f32;
        for i in 0..n {
            let d=(xyz(points+12*i)?-offset).length();
            ensure!(d.is_finite(),"invalid original bird vertex");
            radial=radial.max(d);
        }
        ensure!(offset.is_finite() && (0.01..1.).contains(&radial),"invalid original bird shape bound");
        let (start,q,scale)=(Vec3::from_array(original.position),
            Quat::from_array(original.rotation),Vec3::from_array(scale));
        ensure!(start.is_finite() && q.is_normalized(),"invalid original bird locator");
        let bind=start+q*(scale*rig.rest[0].0);
        let (mut lo,mut hi)=(bind,bind);
        let clips=crate::anim::items(pak).collect::<Vec<_>>();
        ensure!(clips.len()==if art=="raven"{7}else{3},"unexpected original bird animation bank");
        for (name,at) in clips {
            ensure!(crate::anim::controller_clip_binds(pak,at,&rig)?,
                "original bird key owner mismatch");
            let clip=crate::anim::decode(pak,at,name,rig.animated)?;
            let root=clip.joints.first().context("original bird animation root")?;
            ensure!(!clip.additive && clip.unsupported.is_empty()
                && clip.align.iter().all(|(translation,_)|*translation==Vec3::ZERO)
                && root.scale.as_ref().is_none_or(|values|values.iter()
                    .all(|scale|(*scale-Vec3::ONE).abs().max_element()<0.005)),
                "unsupported bird alignment or source scale");
            let samples=root.translation.as_ref().context("native bird root keys")?;
            ensure!(samples.len()>1,"empty original bird motion");
            for &key in samples {
                let point=start+q*(scale*key);
                ensure!(point.is_finite(),"bad original bird translation");
                lo=lo.min(point);
                hi=hi.max(point);
            }
        }
        // Translation interpolates between adjacent source key samples;
        // arbitrary rotations preserve a ball around the position. The
        // relative offset and both supported scale bounds are included.
        let cover=Vec3::splat((radial+offset.length())*1.006);
        Ok(Self{lo:lo-cover,hi:hi+cover})
    }

    pub(super) fn strictly_disjoint(self,origin:Vec3,delta:Vec3)->Option<bool>{
        self.strictly_disjoint_sphere(origin,delta,0.12)
    }

    pub(super) fn strictly_disjoint_sphere(self,origin:Vec3,delta:Vec3,radius:f32)->Option<bool>{
        if !origin.is_finite() || !delta.is_finite() || !radius.is_finite() || radius<=0. {return None;}
        let pad=Vec3::splat(radius);
        let from=origin.min(origin+delta)-pad;
        let to=origin.max(origin+delta)+pad;
        Some(self.hi.cmplt(from).any() || self.lo.cmpgt(to).any())
    }
}
