// SPDX-License-Identifier: MPL-2.0
//! Only ordinary dry A1 direct-Continue raised pickup selection.
use super::{LevelSpawnPlayer,Stage,uc1_jungle_pickup_domain::Scope,
    uc1_jungle_pickup_mount::{self,SlotFourStock},uc1_jungle_pickup_grant::Item,
    uc1_jungle_pickup_birds::Envelope,sid};
use anyhow::Result;
use glam::{Quat,Vec2,Vec3};
use super::uc1_jungle_pickup_approach as original;
use std::collections::HashMap;

pub(super) struct Frame {
    pub(super) player:LevelSpawnPlayer,
    pub(super) position:Vec3,
    pub(super) body_rotation:Quat,
    /// Actual owned original Move with current idle move-ctrl +80=1.
    pub(super) action_incarnation:u64,
    /// Verified direct task/region producer fence, not an estimate based on
    /// the lack of reconstructed camera or on absence of ordinary Player UI.
    pub(super) complete_direct_region_contact:bool,
    /// Pressed (0x3f8), not held (0x400) and not the UI command bus.
    pub(super) native_triangle_pressed:bool,
}

pub(super) fn original_raised_item(
    stage:&Stage,stock:SlotFourStock,domain:&Scope,birds:&HashMap<u32,Envelope>,
    known:&super::uc1_jungle_pickup_reach::ReachAction,frame:Frame,
)->Result<Option<Item>>{
    let Frame{player,position,body_rotation,action_incarnation,
        complete_direct_region_contact,native_triangle_pressed}=frame;
    if !native_triangle_pressed || !complete_direct_region_contact
        || action_incarnation==0 || stage.current_player_component()!=Some(player)
        || !position.is_finite() || !body_rotation.is_normalized() {
        return Ok(None);
    }
    // The posed NeutralIdle is not a native body receipt. Admit this
    // stationary action only on the exact flat original shelf surface.
    for had_support in [false,true] {
        let Some(shape)=crate::uc1_player_graph::GroundCollisionMove::support_at(
            position.to_array(),had_support) else{return Ok(None);};
        let Some(floor)=stage.uc1_jungle_pickup_background.flat_shelf_source(shape)? else{return Ok(None);};
        let y=shape.origin[1]+shape.delta[1]*floor.fraction-shape.probe.radius;
        if floor.normal_q15!=[0,i16::MAX,0] || (y-position.y).abs()>=2e-5 {return Ok(None);}
    }
    let mut best:Option<(f32,Item)>=None;
    let mut tie=false;
    for (label,_,_,_) in uc1_jungle_pickup_mount::SOURCES {
        if known.consumed(stage,sid(label)) {continue;}
        let Some((weak,item))=Item::from_live(stage,sid(label)) else{return Ok(None);};
        let target=Vec3::from_array(item.origin);
        let offset=target-position;
        let d=Vec2::new(offset.x,offset.z);
        let xz=d.length();
        if !target.is_finite() || !xz.is_finite(){return Ok(None);}
        // 28804C/70/90 are independent strict early rejection cuts. They
        // already discard the original A1 pistol at this shelf.
        if !original::inside_ordinary_bounds(xz,offset.y){continue;}
        let Some(ahead)=original::inside_stock_ahead_sector(position.to_array(),item.origin,body_rotation.to_array())
            else{return Ok(None);};
        if original::passes_stock_proximity(xz,offset.y,ahead,None)!=Some(true) {
            // These cases need the exact native requested body velocity;
            // neither compatibility speed nor distance travelled supplies it.
            return Ok(None);
        }
        let Some(room)=stock.same_weapon_search_available(player,item) else{return Ok(None);};
        if !room {continue;}
        // Only the original raised branch, not low and not weapon-type
        // replacement. 2CC65C checks playerY-itemY < -.7 exactly.
        if -offset.y>=f32::from_bits(0xbf33_3333) || xz<=0.15 {
            return Ok(None);
        }
        let from=Vec3::new(position.x,target.y+0.15,position.z);
        let direction=d/xz;
        let travel=Vec3::new(d.x-0.15*direction.x,0.,d.y-0.15*direction.y);
        if domain.current_registered_source_cut(stage,player,birds,from,travel)?!=Some(true) {
            return Ok(None);
        }
        // Original regular already-held class returns equal +1 priority
        // and additive score 0. Scope excludes exact tie instead of guessing
        // opaque native weak-list order from the host HashMap order.
        if best.is_none_or(|(score,_)|xz<score) {
            best=Some((xz,weak));
            tie=false;
        } else if best.is_some_and(|(score,_)|xz==score){
            tie=true;
        }
    }
    Ok((!tie).then_some(best).flatten().map(|(_,id)|id))
}
