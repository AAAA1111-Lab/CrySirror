// SPDX-License-Identifier: MPL-2.0
//! Same live A0 collectible receiver; not the weapon/ammo path.
use crysirror_core::state::ClientId;
use crate::ss::World;
use super::{HostServices,LevelSpawnPlayer,Mount,Stage,VfsPath,json,sid,
    uc1_jungle_treasure_mount::{self as mount,Registered}};
use crate::uc1_jungle_treasure::{self as native, Birth,Catalog,Collected,Instance,NativeAction,Placement,Weak};

pub(super) fn weak_player(player:LevelSpawnPlayer)->Weak {
    Weak{entity:player.entity,generation:player.generation}
}

pub(super) fn live(stage:&Stage)->Option<Registered> {
    let item=stage.uc1_a0_treasure_live?;
    let name=sid(mount::NAME);
    let source=stage.uc1_a0_treasure_source?;
    let [entity]=stage.entities.get(&name)?.as_slice() else{return None;};
    let record=stage.spawners.get(&name)?;
    if source.position!=item.origin || source.collected || record.position!=item.origin
        || record.process_type!=native::FACTORY || record.art_group.as_deref()!=Some(mount::ART)
        || *entity!=item.weak.entity || item.weak.generation!=stage.binding_generation(name)
        || !stage.visible.contains(&name) || !stage.object_navigation.owns(name,*entity)
        || stage.ground.body_transform(*entity).is_some()
    {return None;}
    Some(item)
}

fn prepare(stage:&Stage,table:&[u8],profile:&Collected,player:LevelSpawnPlayer,
    offered:NativeAction,posted:NativeAction)->Option<(Registered,Collected,bool)> {
    let current=live(stage)?;
    if stage.current_player_component()!=Some(player) || posted.player!=weak_player(player)
        || posted.target!=current.weak || posted!=offered
    {return None;}
    let catalog=Catalog::read(table)?;
    let definition=catalog.get(mount::KIND)?;
    if definition.native_type!=mount::KIND || definition.art!=mount::ART
        || definition.title!=0x6650_31f2 || definition.pickup_message!=0x0ce9_e88c
    {return None;}
    // This exact raw placement and uncollected admission were already
    // authenticated at birth; a subsequent duplicate does not cancel
    // the original PickedUp enter's independent disposal.
    let placement=Placement{definition,position:current.origin,world_name:sid(mount::NAME),
        birth:Birth::Ambient,collected_type:false};
    let mut instance=Instance::from_registered(placement,current.weak)?;
    if !instance.accept_at_graph_signal(offered,posted){return None;}
    let mut next=profile.clone();
    let inserted=instance.enter_picked_up(&mut next)?;
    Some((current,next,inserted))
}

/// Same event previews stage changes, then commits the separate UC1
/// save namespace. On storage failure no collectible or user profile
/// is retired, and the caller releases its unsupported action.
pub(super) fn commit(host:&mut dyn HostServices,client:ClientId,stage:&mut Stage,table:&[u8],
    profile:&mut Collected,player:LevelSpawnPlayer,offered:NativeAction,posted:NativeAction)
    ->anyhow::Result<Option<bool>>
{
    let Some((current,next,inserted))=prepare(stage,table,profile,player,offered,posted)
        else{return Ok(None);};
    let name=sid(mount::NAME);
    let generation=current.weak.generation.checked_add(1)
        .ok_or_else(||anyhow::anyhow!("original collectible generation overflow"))?;
    if inserted {
        let path=VfsPath::new(Mount::Save,native::PROFILE_PATH)?;
        host.write_atomic(client,&path,&next.encode_profile())?;
        *profile=next;
    }
    stage.uc1_a0_treasure_live=None;
    stage.uc1_a0_treasure_source=None;
    stage.object_navigation.retire(name,&mut stage.navigation);
    stage.binding_generations.insert(name,generation);
    stage.visible.remove(&name);
    stage.poses.remove(&name);
    stage.animations.remove(&name);
    stage.entities.remove(&name);
    stage.ops.push(json!({"op":"despawn","id":current.weak.entity}));
    Ok(Some(inserted))
}
