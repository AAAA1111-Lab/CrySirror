// SPDX-License-Identifier: MPL-2.0
//! Same-owned UC1 slot-four receiver, after an actual original pickup
//! graph event. The earlier view/search cannot mint this event.
use super::{LevelSpawnPlayer,Stage,sid,uc1_jungle_pickup_mount::{Registered,SlotFourStock}};
use crate::{ss::World,uc1_weapons::Rounds};
use std::collections::BTreeMap;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) struct Item {
    pub(super) name:u32,
    pub(super) entity:u32,
    pub(super) generation:u64,
}
impl Item {
    pub(super) fn is_retained_hidden(self,stage:&Stage)->bool{
        stage.uc1_jungle_pickups.get(&self.name).is_some_and(|row|
            row.entity==self.entity && row.generation==self.generation)
            && stage.binding_generation(self.name)==self.generation
            && stage.object_navigation.owns(self.name,self.entity)
            && !stage.visible.contains(&self.name)
    }
    pub(super) fn from_live(stage:&Stage,name:u32)->Option<(Self,Registered)> {
        let row=*stage.uc1_jungle_pickups.get(&name)?;
        let [entity]=stage.entities.get(&name)?.as_slice() else{return None;};
        if row.entity!=*entity || row.generation!=stage.binding_generation(name)
            || !stage.object_navigation.owns(name,*entity) || !stage.visible.contains(&name)
            || stage.ground.uc1_binding_state(*entity).is_some()
            || stage.ground.body_transform(*entity).is_some()
        {return None;}
        Some((Self{name,entity:row.entity,generation:row.generation},row))
    }
}

#[derive(Clone,Copy)]
pub(super) struct Receiver {
    pub(super) actor:LevelSpawnPlayer,
    pub(super) item:Item,
    pub(super) action_incarnation:u64,
}

#[derive(Clone,Copy)]
pub(super) struct RaisedGrant {
    live:Receiver,
    armed_threshold:u32,
}
impl RaisedGrant {
    // Only the caller holding the freshly installed native Pickup action
    // and original verified motiontree may attach this receiver.
    pub(super) fn bind(live:Receiver,raised_authored_threshold:f32)->Option<Self>{
        (live.action_incarnation!=0 && raised_authored_threshold==7.)
            .then_some(Self{live,armed_threshold:raised_authored_threshold.to_bits()})
    }
    pub(super) fn crosses(self,current:Receiver,authored_current_ticks:f32)->bool {
        self.live.actor==current.actor && self.live.item==current.item
            && self.live.action_incarnation==current.action_incarnation
            && authored_current_ticks.is_finite()
            && authored_current_ticks>=f32::from_bits(self.armed_threshold)
    }
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) struct Receipt {
    pub(super) source:Item,
    pub(super) before:Rounds,
    pub(super) after:Rounds,
    pub(super) amount:u32,
}

fn ammo_offer(bounds:[i32;2],scale:f32,roll:f32)->Option<u32>{
    let [lo,hi]=bounds;
    if lo<0 || hi<lo || !scale.is_finite() || scale<0. || !(0. ..=1.).contains(&roll) {
        return None;
    }
    let width=((hi-lo) as f32).mul_add(scale,1.);
    let value=(lo as f32).mul_add(scale,width*roll).trunc();
    (value.is_finite() && value>=0. && value<4_294_967_296.)
        .then_some(value as u32)
}

/// 6134E4 / 61378C -> 32D7F8 / 32D830 -> 619448.
/// Validating all live operands first keeps a failed event from consuming
/// its original shared RNG draw or partially hiding the authored item.
pub(super) fn commit(
    stage:&mut Stage,slot:&mut SlotFourStock,current:Receiver,
    gate:RaisedGrant,authored_current_ticks:f32,weapons:&mut BTreeMap<u32,i32>,
)->Option<Receipt>{
    if stage.current_player_component()!=Some(current.actor)
        || !gate.crosses(current,authored_current_ticks)
    {return None;}
    let (item,src)=Item::from_live(stage,current.item.name)?;
    if item!=current.item || src.init.weapon!=sid("hand-grenade-b")
        || !slot.same_weapon_search_available(current.actor,src)?
    {return None;}
    let before=slot.rounds;
    let reserve=before.reserve;
    let old_total=i32::try_from(before.loaded.checked_add(reserve)?).ok()?;
    if weapons.get(&src.init.weapon).copied()!=Some(old_total)
        || before.loaded>src.stock.magazine {
        return None;
    }
    let factor=stage.uc1_weapons.as_ref()?.stock_pickup_multiplier()?;
    // Verified reconstructed gameplay stream; not combat_rng or a
    // sampler keyed by object name. The whole game RNG order is separate.
    let mut rng=stage.uc1_encounter_rng;
    let offered=ammo_offer(src.stock.fresh_reserve_bounds,factor,rng.unit_float())?;
    let loaded=before.loaded.checked_add(offered)?.min(src.stock.magazine);
    let amount=loaded.checked_sub(before.loaded)?;
    let total=i32::try_from(loaded.checked_add(reserve)?).ok()?;
    // Original 6123C0→611F58 retains the weak object and disables draw,
    // it does not retire navigation identity or remove the source. These
    // exact raw resting rows have initialized zero +125/+126/+127.
    if !stage.set_visible(item.name,false){return None;}
    stage.uc1_encounter_rng=rng;
    slot.rounds=Rounds{loaded,reserve};
    weapons.insert(src.init.weapon,total);
    Some(Receipt{source:item,before,after:slot.rounds,amount})
}

#[test]
fn native_grenade_offer_quantizes_selected_float_factor(){
    assert_eq!(ammo_offer([1,1],2.,0.),Some(2));
    assert_eq!(ammo_offer([1,1],2.,0.90),Some(2));
    assert_eq!(ammo_offer([1,1],2.,1.),Some(3));
    assert_eq!(ammo_offer([1,1],f32::NAN,0.5),None);
}
