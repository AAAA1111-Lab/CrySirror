// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::{dc::Dc,ss::Runtime};
use tests::installed_archive;

#[test]
#[ignore="installed stock SSC camera commands and Stage state only; no level, playback or renderer"]
fn installed_p656_causally_owned_camera_handoff() -> Result<()> {
    let archive=installed_archive("p656-train-cameras","dc1.psarc")?;
    let level=installed_archive("p656-train-camera-level","pak22.psarc")?;
    let mut rows=Vec::new();
    let mut regions=Vec::new();
    for file in ["train-wreck-climb-fg-ingame10.pak","train-wreck-ingame10.pak"] {
        let area=crate::mesh::Loaded::read(level.open(file)?.as_ref(),PACKAGE_LIMIT)?;
        for row in area.directory.items.iter().filter(|i|i.kind=="SPAWNER_GROUP") {
            rows.extend(scene::spawner_records(&area,row.payload_offset as usize)?);
        }
        for row in area.directory.items.iter().filter(|i|i.kind=="REGION_TREE") {
            regions.extend(crate::trigger::regions(&area,row.payload_offset as usize)?);
        }
    }
    let installed=|sid_value|rows.iter().find(|s|sid(&s.name)==sid_value).context(format!("installed spawner {sid_value:08x}"));
    let native=crate::game::ModuleSource::read(&archive,"ss-train-wreck")?;
    let user_funcs=crate::game::ModuleSource::read(&archive,"script-user-funcs")?;
    let funcs=crate::game::ModuleSource::read(&archive,"script-funcs")?;
    let bank=installed_archive("p656-train-camera-animation","actor27.psarc")?;
    let bank=crate::mesh::Loaded::read(bank.open("anim-train-wreck-climb.pak")?.as_ref(),PACKAGE_LIMIT)?;
    let name="shift-01-car-b";
    let (_,offset)=crate::anim::items(&bank).find(|(n,_)|*n==name).context("original waited Car B ANIM")?;
    let data=crate::anim::decode(&bank,offset,name,200)?;
    let clip=Arc::new(CameraClip::read(&bank,offset,data.fps).context("installed camera channels")?);
    assert_eq!((data.frames,data.fps),(68,10.));
    let actor=installed(0x8eb4_f23f)?;
    let director=installed(0x4cb7_839b)?;
    let lens=installed(0xbc7e_8219)?;
    let policy=regions.iter().find(|r|r.id==0x37c0_b355).context("original first-slip policy RegionGroup")?;
    assert_eq!(policy.state_script,Some(0xe100_1d7d));
    let start=|rt:&mut Runtime,s:&SpawnerRecord| {
        let (_,Property::Str(script))=s.properties.iter().find(|(x,_)|*x==crate::game::PROP_STATE_SCRIPT)
            .context("stock standalone state-script")? else { anyhow::bail!("incorrect script type") };
        rt.spawn(sid(&s.name),sid(script),Some(sid(&s.name)))
    };
    assert_eq!([actor.process_type,director.process_type,lens.process_type],[0xc013_a7cd,0xc013_a7cd,0]);

    // Each test enters through the real installed shift/camera/native
    // classes. The paused wait and presented outgoing view are supplied
    // at their module boundaries rather than opening a route.
    for case in ["sender-first","receiver-first","late-unrelated-camera","receiver-replaced-after",
                 "stale-source","stale-task","wrong-requester","same-name-live",
                 "equal-priority","no-paired-send","separate-later-send",
                 "no-fade","no-receiver","wrong-receiver-state","invalid-camera","wrong-view-owner",
                 "fixed","timed-rail","independent-earlier-request","renewed-unpublished-source","retired-prior-pair"] {
        let mut rt=Runtime::new(Dc::default());
        rt.dc.load(sid("script-funcs"),&funcs)?;
        rt.dc.load(sid("script-user-funcs"),&user_funcs)?;
        let m=rt.dc.load(sid("ss-train-wreck"),&native)?.base;
        let mut st=Stage::default();
        for s in [actor,director,lens] { st.install_spawner(s.clone()); }
        st.regions.push((policy.clone(),[None;3]));
        let old=sid(&actor.name);
        let next=sid(&lens.name);
        let policy_id=sid(&policy.name);
        let director_id=sid(&director.name);
        let p=rt.spawn(policy_id,policy.state_script.unwrap(),Some(policy_id))?;
        let order=case!="sender-first";
        let (a,b)=if order {let b=start(&mut rt,director)?;(start(&mut rt,actor)?,b)}
            else { (start(&mut rt,actor)?,start(&mut rt,director)?) };
        rt.isolate_feature_receiver_for_test(b,if case=="wrong-receiver-state"{next}else{0xb2be_f232})?;
        rt.isolate_feature_receiver_for_test(p,0xa9b2_fd36)?;
        st.camera_view=Some((lens.position,[0.,0.,1.],[0.,1.,0.],50.));
        if case=="independent-earlier-request" || case=="retired-prior-pair" {
            // Original earlier director Begin: clear, then two ordinary
            // names, not a fabricated empty predecessor list.
            st.install_spawner(installed(0x9452_2344)?.clone());
            rt.run_owned_lambda_for_test(&mut st,b,m+0x166b8)?;
            rt.run_owned_lambda_for_test(&mut st,b,m+0x166c8)?;
        }
        if case=="equal-priority" {
            // Literal signed-priority control of the same entry native
            // and actor. No effect on the immutable installed asset.
            rt.call_in_process_for_test(&mut st,Some(a),"camera-enable",&[sid("self"),sid("animated"),3f32.to_bits(),12])?;
        } else if case=="wrong-requester" {
            let mut d=actor.clone();d.name="independent-probe-animated-camera".into();
            st.install_spawner(d.clone());
            let q=start(&mut rt,&d)?;
            rt.isolate_feature_receiver_for_test(q,0xb5ef_bdc1)?;
            rt.run_owned_lambda_for_test(&mut st,q,m+0x13bc8)?;
        } else if case=="fixed" {
            rt.call_for_test(&mut st,"camera-enable",&[next,sid("fixed"),0,20])?;
        } else {
            rt.run_owned_lambda_for_test(&mut st,a,m+0x13bc8)?;
        }

        if case=="retired-prior-pair" {
            // B2BEF232 Begin retires those same two known records while
            // sending its ordinary configured RegionGroup message.
            rt.run_owned_lambda_for_test(&mut st,b,m+0x16718)?;
            rt.tick(&mut st)?;
        }
        let car=installed(0x6a05_e564)?;
        let anchor=installed(0x2321_902b)?;
        st.install_spawner(car.clone());
        st.install_spawner(anchor.clone());
        st.entities.insert(0x6a05_e564,vec![1]);
        let genuine_wait = matches!(case,"sender-first"|"receiver-first");
        if genuine_wait {
            rt.isolate_authored_track_count_for_test(a,m+0xe478,3);
            rt.tick(&mut st)?;
            assert!(rt.suspended_animation_track_for_test(a));
        } else {
            let opts = rt.run_owned_lambda_for_test(&mut st,a,m+0x13c78)?;
            assert_eq!(opts,crate::script::Outcome::Suspended);
        }
        let a_ref=st.animations.get_mut(&0x6a05_e564).context("native named Car B was not accepted")?;
        assert_eq!(a_ref.clip,0x204f_d80c);
        assert_eq!(a_ref.options.producer,Some(old));
        let (pos,rot)=a_ref.options.locator.context("actual waited Car B locator")?;
        let matrix=|(t,q)|glam::Mat4::from_rotation_translation(q,t);
        let base=matrix((pos.into(),glam::Quat::from_array(rot)))*
            (matrix(data.align[0])*matrix(data.ap_reference[0])).inverse();
        a_ref.begin_playback(0.,(data.frames-1) as f32/data.fps);
        a_ref.root=Some((data.align.clone(),data.fps,base));
        a_ref.directed_clip=Some(clip.clone());
        st.now=6.684;
        if let Some((sample,owner))=st.scripted_camera_sample() {
            let view=&sample["camera"];
            let eye=view["eye"].as_array().map(|e|[0,1,2].map(|i|e[i].as_f64().unwrap() as f32));
            st.publish_script_camera_view(view,eye,owner);
            if matches!(case,"sender-first"|"receiver-first") {
                assert_eq!(owner,st.script_camera_request);
                assert!(owner.is_some(),"real Car B output did not publish its exact request");
            }
        }
        match case {
            "renewed-unpublished-source"=>{rt.run_owned_lambda_for_test(&mut st,a,m+0x13bc8)?;}

            "wrong-view-owner"=>st.camera_view_request=None,
            "stale-source"=>st.install_spawner(actor.clone()),
            "stale-task"=>rt.bump_camera_task_for_test(),
            // Distinct processes with identical names must not alias.
            "same-name-live"=>{let q=start(&mut rt,actor)?;rt.isolate_feature_receiver_for_test(q,0xb5ef_bdc1)?;}
            "no-receiver"=>{rt.call_in_process_for_test(&mut st,Some(b),"end-script",&[])?;}
            "invalid-camera"=>{st.camera_view=None;}
            "timed-rail"=>{
                // Direct non-SSC rail state holds the same Stage camera
                // slot, not an animated lease. This is a guard, not a
                // claim about the original rail's actual lens sampling.
                World::camera_disable(&mut st,None);
                st.camera_rail=Some(crate::camera_rail::Rail::new(next,vec![],crate::camera_rail::TIMED,1.,10.));
            }
            _=>{}
        }
        st.now=6.7;
        let (ptr,count)=match case {
            "no-paired-send"|"separate-later-send"=>(0xe488,1),
            "no-fade"=>(0xe480,1),
            _=>(0xe480,2),
        };
        if !genuine_wait { rt.isolate_authored_track_count_for_test(a,m+ptr,count); }
        rt.tick(&mut st)?;
        if genuine_wait { assert!(!rt.suspended_animation_track_for_test(a)); }
        let valid=matches!(case,"sender-first"|"receiver-first"|"late-unrelated-camera"|"receiver-replaced-after"|"retired-prior-pair");
        if valid {
            let tr=st.camera_transition.context("atomic transition on original release tick")?;
            assert_eq!(st.camera,Some(next),"{case}");
            assert_eq!(st.directed_camera,None);
            assert!(st.camera_semi.is_some());
            assert_eq!(tr.weight(6.7),0.);
            assert!((tr.weight(9.7)-0.9564851).abs()<1e-6,"{case} {:?}",tr.weight(9.7));
            assert_eq!(tr.weight(10.7),1.);
            // Side-effect timing is not pulled forward when the
            // receiver was already stepped prior to the directed send.
            assert_eq!(rt.state_name(b),Some(if order {0xb2be_f232}else{next}));
            assert_eq!(rt.state_name(p),Some(0xa9b2_fd36));
            if case=="late-unrelated-camera" {
                World::camera(&mut st,policy_id,1.25);
            } else if case=="receiver-replaced-after" {
                st.install_spawner(director.clone());
                World::camera(&mut st,policy_id,1.25);
            }
            st.now=6.716;
            rt.tick(&mut st)?;
            if matches!(case,"late-unrelated-camera"|"receiver-replaced-after") {
                assert_eq!(st.camera,Some(policy_id),"{case} replays an already applied old effect");
                if case=="receiver-replaced-after" { assert_eq!(rt.state_name(b),Some(0xb2be_f232)); }
            } else {
                assert!((st.camera_transition.unwrap().weight(9.7)-tr.weight(9.7)).abs()<1e-6);
                assert_eq!(st.camera,Some(next));
                assert_eq!(rt.state_name(b),Some(next));
                assert_eq!(rt.inner.procs[b].vars.get(&0x96d4_a963),Some(&next));
            }
        } else {
            match case {
                "wrong-requester" => assert_ne!(st.camera,Some(next)),
                "no-fade" => assert_eq!(st.directed_camera,Some(old)),
                "fixed" => assert_eq!(st.camera,Some(next)),
                "timed-rail" => assert!(st.camera_rail.is_some()),
                _=> assert_ne!(st.camera,Some(next),"{case} was incorrectly admitted"),
            }
            if case=="separate-later-send" {
                st.now+=0.016;
                rt.call_in_process_for_test(&mut st,Some(a),"send-event",&[next,director_id])?;
                rt.tick(&mut st)?;
                assert_eq!(st.camera,Some(next));
                assert_eq!(st.camera_transition.unwrap().weight(st.now+3.),1.);
            }
        }
        assert!(rt.inner.errors.is_empty() && rt.inner.missing.is_empty(),"{case}: {:?}",rt.inner.errors);
        println!("p656 {case}: accepted={valid}, live={:?}",st.camera);
    }
    Ok(())
}
