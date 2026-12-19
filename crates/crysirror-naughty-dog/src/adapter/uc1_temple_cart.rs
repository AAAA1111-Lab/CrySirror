// SPDX-License-Identifier: MPL-2.0
//! Mounted first Temple cart incarnations. Pose, rail, and collision
//! are independently sourced, never inferred from the render mesh.
use super::*;
use crate::uc1_temple_props::{CART_BANK,CART_SPLINE_INSTANCE,CartPart,CartRail};

pub(super) struct MountCart {
    pub(super) part:CartPart,
    pub(super) complete:bool,
    pub(super) visible:bool,
    pub(super) pose:Uc1GatePose,
    pub(super) origin:[f32;3],
    pub(super) rotation:glam::Quat,
    pub(super) initial:Vec<crate::collision::Object>,
    pub(super) terminal:Vec<crate::collision::Object>,
}

const CART:u32=sid("temple-spanish-cart-2");
const HERO:u32=sid("player");
const CART_CLIP:u32=sid("cart-push-cart");
const HERO_CLIP:u32=sid("hero-push-cart");
pub(super) const CART_HUD:u32=sid("*hud-triangle-hold*");
const CRUSH:u32=sid("temple-spanish-cart-crushed-1");

pub(super) struct Crushing {
    actor:(u32,u64),
    pub(super) started:f64,
    pub(super) terminal:bool,
}


pub(super) struct LiveCart {
    pub(super) part:CartPart,
    pub(super) entity:u32,
    pub(super) terminal:Vec<crate::collision::Object>,
}

#[derive(Clone,Copy,Debug)]
pub(super) enum PushState { Waiting, Ease(f64), Pushing(bool), Positioned }

pub(super) struct Push {
    player:LevelSpawnPlayer,
    cart:(u32,u64),
    pub(super) fraction:f32,
    pub(super) phase:f32,
    state:PushState,
    serial:[u64;2],
    at:f64,
    pub(super) receipt:bool,
    #[cfg(test)]
    pub(super) target:Option<([f32;3],[f32;4])>,
}

#[cfg(test)]
impl Push {
    pub(super) fn debug(&self)->(u32,f64,PushState,[u64;2],f32,f32,bool) {
        (self.cart.0,self.at,self.state,self.serial,self.fraction,self.phase,self.receipt)
    }
}

pub(super) fn is_push_start(object:u32,clip:u32,options:&crate::ss::Animate)->bool{
    options.track==0 && options.producer==Some(sid("player-push-start"))
        && ((object==CART&&clip==CART_CLIP)||(object==HERO&&clip==HERO_CLIP))
}

pub(super) fn owns_clip(rig:&RigRef,clip:u32)->bool{
    matches!(rig,RigRef::Player) && [HERO_CLIP,sid("hero-jump-off-cart")].contains(&clip)
        || matches!(rig,RigRef::Own(art) if art==CartPart::Cart.art()) && clip==CART_CLIP
}

pub(super) fn source(game:&crate::game::Game,spawner:&SpawnerRecord)->Option<CartPart>{
    let part=[CartPart::Cart,CartPart::Crushed].into_iter().find(|p|p.placement(spawner))?;
    let state=game.uc1_state_object(spawner)?;
    part.graph(state).then_some(part)
}

impl MountCart {
    pub(super) fn load(session:&Session,part:CartPart,bag:&crate::mesh::Loaded,
        rig:&crate::skeleton::Skeleton)->Result<Self>
    {
        use crate::task::Activation;
        let game=session.game.as_ref().filter(|g|g.rt.dc.uc1).context("mounted original Temple cart")?;
        let rt=&game.rt;
        let side=rt.inner.tasks.find_in_node(sid("temple-1"),sid("forward-trip")).context("stock forward-trip")?;
        let door=rt.inner.tasks.find_in_node(sid("temple-1"),sid("door-1")).context("stock door-1")?;
        let completed=rt.inner.tasks.activation(&rt.dc,door)?==Activation::Complete;
        let forward=rt.inner.tasks.activation(&rt.dc,side)?==Activation::Running;
        let (visible,pose,origin,rotation)={
            let rail=session.stage.splines.get(&CART_SPLINE_INSTANCE).and_then(CartRail::read)
                .context("mounted Temple cart route")?;
            let (at,derivative)=rail.sample(if part==CartPart::Cart{0.}else{1.});
            let q=glam::Quat::from_rotation_arc(glam::Vec3::Z,derivative.normalize());
            let (visible,pose)=match part {
                CartPart::Cart=>{
                    let bank=session.actors.open(CART_BANK)?;
                    let bank=crate::mesh::Loaded::read(bank.as_ref(),PACKAGE_LIMIT)?;
                    (!completed&&forward,uc1_frozen_prop_pose_with_loop(&bank,rig,"cart-push-cart",0.,true)?)
                }
                CartPart::Crushed if completed=>(true,uc1_frozen_prop_pose(bag,rig,"crush",1.)?),
                CartPart::Crushed=>(false,uc1_frozen_prop_pose_with_loop(bag,rig,"idle",0.,true)?),
            };
            (visible,pose,at.to_array(),q)
        };
        let initial=uc1_bound_prop_collision(rig,crate::collision::uc1_temple_cart_initial_shapes(bag,part)?)?;
        let terminal=if part==CartPart::Crushed{crate::collision::uc1_temple_cart_terminal_shapes(bag)?}else{Vec::new()};
        Ok(Self{part,complete:completed,visible,pose,origin,rotation,initial,terminal})
    }
}

fn frame(tracks:&[(glam::Vec3,glam::Quat)],phase:f32)->Option<glam::Mat4>{
    let t=phase.clamp(0.,1.)*tracks.len().checked_sub(1)? as f32;
    let (pos,q)=*tracks.get(t as usize)?;
    let (next_pos,next_q)=tracks[(t as usize+1).min(tracks.len()-1)];
    Some(glam::Mat4::from_rotation_translation(q.slerp(next_q,t.fract()).normalize(),
        pos.lerp(next_pos,t.fract())))
}

fn reference(clip:&LibraryClip,phase:f32)->Option<glam::Mat4>{
    Some(frame(&clip.align,phase).unwrap_or(glam::Mat4::IDENTITY)*frame(&clip.ap_reference,phase)?)
}

fn freeze_cart(stage:&mut Stage,serial:u64)->bool{
    let Some(anim)=stage.animations.get_mut(&CART).filter(|a|a.serial==serial&&a.looping&&!a.failed)else{return false};
    let Some(time)=anim.duration.and_then(|d|anim.sample_time(anim.elapsed(stage.now),d))else{return false};
    // The StateObject requests previous normalized key, not its
    // cumulative playback time. Freezing an already wrapped cycle
    // must never look like crossing a nonloop terminal key.
    anim.base=time;
    anim.start=stage.now;
    anim.speed=0.;
    true
}

fn columns(m:glam::Mat4)->([f32;3],[f32;4]){
    let (_,rotation,pos)=m.to_scale_rotation_translation();
    (pos.to_array(),rotation.to_array())
}

pub(super) fn push_contact(stage:&Stage,cart:&LibraryClip,hero:&LibraryClip,phase:f32)->Option<glam::Mat4>{
    // player-position: 1ba5b4 → 89000, 891d8. Both clip APs
    // are independent; the actor contact is not the cart root/hand joint.
    let matrix=*stage.poses.get(&CART)?;
    Some(matrix*reference(cart,phase)?*reference(hero,phase)?.inverse())
}

impl NaughtyDogVm {
    pub(super) fn poll_uc1_temple_cart(&self,host:&mut dyn HostServices,session:&mut Session)->Result<()> {
        use crate::task::Activation;
        let Some(g)=session.game.as_ref().filter(|g|g.rt.dc.uc1)else{return Ok(())};
        if !session.plan.as_ref().is_some_and(|p|p.level=="temple-1"){return Ok(())}
        let graph=&g.rt.inner.tasks;
        let Some(forward)=graph.find_in_node(sid("temple-1"),sid("forward-trip"))else{return Ok(())};
        if graph.activation(&g.rt.dc,forward)?!=Activation::Running
            || graph.uc1_named_task_complete(&g.rt.dc,"temple-1-door-1")? {return Ok(())}
        let stage=&mut session.stage;
        let Some(player)=stage.current_player_component()else{return Ok(())};
        let Some(cart)=stage.uc1_temple_carts.get(&CART).filter(|c|c.part==CartPart::Cart)else{return Ok(())};
        let binding=(cart.entity,stage.binding_generation(CART));
        if !stage.visible.contains(&CART) || stage.entities.get(&CART).is_none_or(|ids|ids.as_slice()!=[cart.entity]){
            return Ok(())
        }
        let Some(rail)=stage.splines.get(&CART_SPLINE_INSTANCE).and_then(CartRail::read)else{return Ok(())};
        let push=stage.uc1_temple_cart_push.get_or_insert(Push{player,cart:binding,fraction:0.,phase:0.,
            state:PushState::Waiting,serial:[0;2],at:stage.now,receipt:false,
            #[cfg(test)]
            target:None,
        });
        if push.player!=player || push.cart!=binding || matches!(push.state,PushState::Positioned){return Ok(())}
        let cart_rig=RigRef::Own(CartPart::Cart.art().into());
        if session.entity_rigs.get(&binding.0)!=Some(&cart_rig)
            || session.entity_rigs.get(&player.entity)!=Some(&RigRef::Player){return Ok(())}
        let cart=self.animation_library(host,session,&cart_rig,CART_CLIP,false)?;
        let hero=self.animation_library(host,session,&RigRef::Player,HERO_CLIP,false)?;
        if cart.collision_clip.is_none() || !cart.looping || !hero.looping || cart.additive || hero.additive
            || reference(&cart,0.).is_none() || reference(&hero,0.).is_none(){return Ok(())}
        let stage=&mut session.stage;
        let Some(mut push)=stage.uc1_temple_cart_push.take()else{return Ok(())};
        let event=(||->Result<()> {
            let now=stage.now;
            let dt=(now-push.at).max(0.) as f32;
            push.at=now;
            let release=stage.pad.released&crate::pad::TRIANGLE!=0;
            if matches!(push.state,PushState::Waiting){
                let Some(target)=push_contact(stage,&cart,&hero,push.phase)else{return Ok(())};
                let Some((at,rot))=stage.locator(HERO)else{return Ok(())};
                let (wanted,forward)=columns(target);
                #[cfg(test)]
                {push.target=Some((wanted,forward));}
                let current=glam::Quat::from_array(rot)*glam::Vec3::Z;
                let angle=current.dot(glam::Quat::from_array(forward)*glam::Vec3::Z)
                    .clamp(-1.,1.).acos().to_degrees();
                if glam::Vec3::from_array(at).distance(glam::Vec3::from_array(wanted))>=1. || angle>=90.
                    || stage.animations.contains_key(&HERO) || stage.uc1_control_lock.is_some(){return Ok(())}
                stage.uc1_display_button_hud(CART_HUD);
                if !stage.pad.hit(crate::pad::TRIANGLE){return Ok(())}
                let ap=columns(*stage.poses.get(&CART).context("mounted cart root")?
                    *reference(&cart,push.phase).context("cart AP rotation track")?);
                for (i,(id,clip)) in [(CART,CART_CLIP),(HERO,HERO_CLIP)].into_iter().enumerate(){
                    ensure!(stage.animate(id,clip,&crate::ss::Animate{
                        producer:Some(sid("player-push-start")), rate:Some(0.),start_phase:push.phase,
                        blend_in:Some(0.4),locator:(i==1).then_some(ap),..Default::default()
                    }),"mounted Temple cart receiver changed");
                    push.serial[i]=stage.animation_token(id);
                }
                push.state=PushState::Ease(now);
                return Ok(())
            }
            let loaded=[CART,HERO].into_iter().zip(push.serial).all(|(id,serial)|
                stage.animations.get(&id).is_some_and(|anim|anim.serial==serial&&!anim.failed&&anim.source.is_some()));
            if !loaded {return Ok(())}
            push.phase=stage.animation_phase(CART).unwrap_or(push.phase);
            if let PushState::Ease(at)=push.state {
                // The native ease state's release row has no target; it
                // just renews the hold HUD. Reset belongs to player-push.
                if release {stage.uc1_display_button_hud(CART_HUD);}
                if !crate::uc1_encounter::igc_wait_elapsed(at,now,0.4){return Ok(())}
                stage.set_animation_speed(CART,1.);
                stage.set_animation_speed(HERO,1.);
                push.state=PushState::Pushing(false);
                return Ok(())
            }
            if matches!(push.state,PushState::Pushing(false)) && release {
                ensure!(freeze_cart(stage,push.serial[0]),"stock cart frozen key must come from the live loop");
                stage.stop_animation(HERO,0,0.);
                stage.uc1_display_button_hud(CART_HUD);
                push.state=PushState::Waiting;
                return Ok(())
            }
            if !matches!(push.state,PushState::Pushing(_)){return Ok(())}
            let Some(fraction)=rail.advance(push.fraction,dt)else{return Ok(())};
            push.fraction=fraction;
            let (position,tangent)=rail.sample(fraction);
            let rotation=glam::Quat::from_rotation_arc(glam::Vec3::Z,tangent.normalize());
            let matrix=glam::Mat4::from_rotation_translation(rotation,position);
            stage.place(CART,position.to_array(),rotation.to_array());
            stage.ground.move_body(binding.0,matrix.to_cols_array());
            // The locator is continuously refreshed; the controller's
            // clip-space reference remains the original start witness.
            stage.update_ap_ref(HERO,columns(matrix*reference(&cart,push.phase).context("live cart AP")?),None);
            if fraction>0.38 {push.state=PushState::Pushing(true);}
            if fraction>0.99 {
                ensure!(freeze_cart(stage,push.serial[0]),"stock cart frozen key must come from the live loop");
                stage.stop_animation(HERO,0,0.);
                let g=session.game.as_mut().context("mounted Temple cart task dispatcher")?;
                if let Some(hint)=g.rt.inner.tasks.find_in_node(sid("temple-1"),sid("hint-cart")) {
                    g.rt.finish_task(stage,hint,true)?;
                }
                push.state=PushState::Positioned;
                push.receipt=true;
                stage.log("UC1 Temple cart: original threshold emitted scoped cart-in-position".into());
            }
            Ok(())
        })();
        stage.uc1_temple_cart_push=Some(push);
        event
    }
}

pub(super) fn cart_positioned(stage:&Stage,player:LevelSpawnPlayer)->bool{
    stage.uc1_temple_cart_push.as_ref().is_some_and(|p|p.receipt && p.player==player
        && stage.current_player_component()==Some(player)
        && stage.binding_generation(CART)==p.cart.1
        && stage.entities.get(&CART).is_some_and(|v|v.as_slice()==[p.cart.0]))
}

impl NaughtyDogVm{
    pub(super) fn start_uc1_temple_cart_crush(&self,host:&mut dyn HostServices,session:&mut Session,
        player:LevelSpawnPlayer,rows:[u32;2])->Result<Option<Crushing>>{
        let stage=&session.stage;
        if !cart_positioned(stage,player){return Ok(None)}
        let Some(Crushing{actor,..})=stage.uc1_temple_carts.get(&CRUSH)
            .filter(|c|c.part==CartPart::Crushed && c.terminal.len()==2
                && !stage.visible.contains(&CRUSH)
                && stage.entities.get(&CRUSH).is_some_and(|v|v.as_slice()==[c.entity]))
            .map(|c|Crushing {actor:(c.entity,stage.binding_generation(CRUSH)),started:stage.now,terminal:false})
        else{return Ok(None)};
        let rig=RigRef::Own(CartPart::Crushed.art().into());
        if session.entity_rigs.get(&actor.0)!=Some(&rig){return Ok(None)}
        let clip=self.animation_library(host,session,&rig,sid("crush"),false)?;
        if clip.additive || clip.looping || clip.collision_clip.is_none(){return Ok(None)}
        let stage=&mut session.stage;
        let intact=stage.uc1_temple_cart_push.as_ref().context("original positioned cart")?.cart.0;
        // The two separately authored on-crush flags only act on the
        // resolved active incarnations, not any visible cart in this zone.
        stage.stop_animation(CART,0,0.);
        stage.set_visible(CART,false);
        stage.ground.enable_body(intact,false);
        stage.set_visible(CRUSH,true);
        stage.ground.enable_body(actor.0,true);
        ensure!(stage.animate(CRUSH,sid("crush"),&crate::ss::Animate{
            producer:Some(rows[1]),rate:Some(1.),blend_in:Some(0.),..Default::default()
        }),"stock crushed cart retired before admit");
        stage.log(format!("UC1 Temple cart: original separate crush flag rows {:08x}/{:08x} admitted",rows[0],rows[1]));
        Ok(Some(Crushing{actor,started:stage.now,terminal:false}))
    }
}

impl Crushing {
    pub(super) fn poll(&mut self,stage:&mut Stage)->bool{
        if stage.binding_generation(CRUSH)!=self.actor.1
            || !stage.visible.contains(&CRUSH)
            || stage.entities.get(&CRUSH).is_none_or(|v|v.as_slice()!=[self.actor.0]){return false}
        if !self.terminal && crate::uc1_encounter::igc_wait_elapsed(self.started,stage.now,4.13)
            && let (Some(cart),Some(matrix))=(stage.uc1_temple_carts.get(&CRUSH),stage.poses.get(&CRUSH))
            && stage.animations.get(&CRUSH).is_some_and(|a|a.clip==sid("crush")&&!a.failed
                && a.source.is_some() && a.duration.is_some())
        {
            // The stock state changes collision at its own elapsed time
            // before the last skin key. Both col_end pieces are unjointed.
            stage.ground.add_art_collision(self.actor.0,&cart.terminal,matrix.to_cols_array(),true);
            self.terminal=true;
            stage.log("UC1 Temple cart: two original col_end bodies enabled; emitted cart-crushed".into());
        }
        self.terminal
    }
}
