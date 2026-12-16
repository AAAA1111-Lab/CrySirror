// SPDX-License-Identifier: MPL-2.0
//! Birth ranges, radial emission, start delay, velocity and speed limits
//! (the capabilities Unity ParticleSystem import maps onto).
use crysirror_vfx::*;
use glam::{Mat4, Vec3};

fn input(emitter: EmitterSpec) -> SystemInstance {
    SystemInstance {
        key: 9,
        client: 1,
        transform: Mat4::IDENTITY.to_cols_array_2d(),
        spec: SystemSpec { emitters: vec![emitter], fixed_step_hz: 10, ..Default::default() },
    }
}

fn base() -> EmitterSpec {
    EmitterSpec {
        id: "unity".into(),
        capacity: 256,
        spawn: SpawnSpec { rate: 10.0.into(), duration: 10., ..Default::default() },
        initialize: InitSpec { lifetime: [10.; 2], speed: [0.; 2], spread_degrees: 0., ..Default::default() },
        ..Default::default()
    }
}

#[test]
fn start_delay_holds_rate_and_time_zero_bursts() {
    let mut e = base();
    e.spawn.delay = 1.;
    e.spawn.bursts = vec![Burst { time: 0., count: 5 }];
    let mut world = CpuWorld::default();
    let held = world.advance(&[input(e.clone())], 900).unwrap();
    assert!(held.emitters[0].particles.is_empty());
    let after = world.advance(&[input(e)], 600).unwrap();
    // 5 burst particles at the end of the delay plus ~0.5 s of rate.
    let n = after.emitters[0].particles.len();
    assert!((9..=11).contains(&n), "{n} particles");
}

#[test]
fn birth_ranges_stay_within_their_bounds_and_vary() {
    let mut e = base();
    e.initialize.color = [1., 0., 0., 1.];
    e.initialize.color_max = Some([0., 0., 1., 1.]);
    e.initialize.size = [1., 1.];
    e.initialize.size_max = Some([3., 3.]);
    let mut world = CpuWorld::default();
    let f = world.advance(&[input(e)], 3000).unwrap();
    let p = &f.emitters[0].particles;
    assert!(p.len() > 10);
    assert!(p.iter().all(|p| (1.0..=3.0).contains(&p.size[0]) && (p.color[0] + p.color[2] - 1.).abs() < 1e-4));
    assert!(p.iter().any(|p| p.size[0] < 1.5) && p.iter().any(|p| p.size[0] > 2.5));
}

#[test]
fn radial_sphere_emission_points_away_from_the_centre() {
    let mut e = base();
    e.initialize.shape = SpawnShape::Sphere { radius: 1., surface: true };
    e.initialize.speed = [2.; 2];
    e.initialize.radial = true;
    let mut world = CpuWorld::default();
    let f = world.advance(&[input(e)], 1000).unwrap();
    for p in f.emitters[0].particles.iter() {
        let (x, v) = (Vec3::from_array(p.position), Vec3::from_array(p.velocity));
        assert!(x.normalize().dot(v.normalize()) > 0.999, "{x} {v}");
    }
}

#[test]
fn velocity_displaces_without_changing_velocity_and_limit_clamps_speed() {
    let mut e = base();
    e.initialize.speed = [10.; 2];
    e.update = vec![Module::Velocity { value: [1., 0., 0.].into() }, Module::LimitSpeed { max: 2.0.into(), dampen: 1. }];
    let mut world = CpuWorld::default();
    let f = world.advance(&[input(e)], 1000).unwrap();
    let p = &f.emitters[0].particles;
    assert!(!p.is_empty());
    for p in p.iter() {
        let v = Vec3::from_array(p.velocity);
        assert!((v.length() - 2.).abs() < 1e-4 && v.x.abs() < 1e-4, "{v}");
    }
    assert!(p.iter().any(|p| p.position[0] > 0.5));
}

fn lifetime_x(space: SimulationSpace, first: MotionTrack) -> MotionField {
    MotionField {
        space,
        axes: [first, MotionTrack::Constant(0.), MotionTrack::Constant(0.)]
            .map(|first| MotionRange { first, second: None }),
        basis: glam::Mat3::IDENTITY.to_cols_array_2d(),
        randomize_each_tick: false,
    }
}

#[test]
fn editing_lifetime_motion_keeps_live_particles_and_rotates_only_local_axes() {
    let mut e = base();
    let mut world = CpuWorld::default();
    let run = |w: &mut CpuWorld, emitter: &EmitterSpec| {
        let mut system = input(emitter.clone());
        system.transform = Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2).to_cols_array_2d();
        w.advance(&[system], 200).unwrap()
    };
    let before = run(&mut world, &e);
    let p = &before.emitters[0].particles[0];
    let mut field = lifetime_x(SimulationSpace::Local, MotionTrack::Constant(4.));
    e.update = vec![Module::VelocityOverLife { field: field.clone().into() }];
    let after = run(&mut world, &e);
    let q = after.emitters[0].particles.iter().find(|q| q.id == p.id).unwrap();
    assert!((q.age-p.age-0.2_f32).abs()<1e-5);
    assert!((q.position[1]-p.position[1]-0.8_f32).abs()<1e-5);
    assert_eq!(q.velocity,[0.;3]);
    field.space=SimulationSpace::World;
    e.update=vec![Module::AccelerationOverLife {field:field.into()}];
    let frame=run(&mut world,&e);
    let r=frame.emitters[0].particles.iter().find(|r| r.id==p.id).unwrap();
    assert!((r.velocity[0] - 0.8).abs()<1e-5);
    assert!((r.position[0] - q.position[0] - 0.12).abs()<1e-5);
    assert!((r.position[1] - q.position[1]).abs()<1e-5);
}

#[test]
fn motion_keys_preserve_steps_weighted_handles_and_randomization_policy() {
    let key=|time,value| MotionKey {time,value,incoming:Some(0.),outgoing:Some(0.),in_weight:1./3.,out_weight:1./3.};
    let mut k=[key(0.,0.),key(1.,1.)];
    k[0].outgoing=None;
    assert_eq!(MotionTrack::Keys(k.to_vec()).sample(0.99),0.);
    assert_eq!(MotionTrack::Keys(k.to_vec()).sample(1.),1.);
    k[0].outgoing=Some(2.);
    k[0].out_weight=0.5;
    k[1].in_weight=0.25;
    // At Bezier u=1/2 the time control points are 0, .5, .75, 1
    // and the value control points are 0, 1, 1, 1.
    assert!((MotionTrack::Keys(k.to_vec()).sample(0.59375)-0.875).abs()<1e-5);
    let mut field=lifetime_x(SimulationSpace::Local,MotionTrack::Constant(0.));
    field.axes[0].second=Some(MotionTrack::Constant(1.));
    assert_eq!(field.sample(0.,3,7,0.),field.sample(1.,3,7,4.));
    field.randomize_each_tick=true;
    assert_ne!(field.sample(0.,3,7,0.),field.sample(0.,3,7,4.));
    let mut e=base();
    e.update=vec![Module::VelocityOverLife {field:field.clone().into()}];
    e.target=SimulationTarget::Gpu;
    assert!(e.compile(&Default::default()).is_err());
    e.target=SimulationTarget::Cpu;
    field.basis[1][0]=f32::NAN;
    e.update=vec![Module::VelocityOverLife {field:field.into()}];
    assert!(e.compile(&Default::default()).is_err());
}

#[test]
fn size_curve_retains_birth_dimensions_across_zero_and_parameter_changes() {
    let mut e = base();
    e.initialize.size_parameter = Some("size".into());
    let key = |time, value| MotionKey {
        time, value, incoming: None, outgoing: None, in_weight: 0., out_weight: 0.
    };
    let track = MotionTrack::Keys(vec![key(0., 0.), key(0.025, 2.)]);
    e.update = vec![Module::ScaleBirthSizeOverLife {
        x: MotionRange { first: track, second: None }.into(), y: None,
    }];
    let mut instance = input(e);
    let mut world = CpuWorld::default();
    instance.spec.parameters.insert("size".into(),ParameterValue::Vector([3.,4.,0.]));
    let first = world.advance(&[instance.clone()], 200).unwrap();
    let first_particle = &first.emitters[0].particles[0];
    assert_eq!(first_particle.size, [0.,0.]);
    instance.spec.parameters.insert("size".into(),ParameterValue::Vector([8.,9.,0.]));
    let next = world.advance(&[instance],400).unwrap();
    let particles = &next.emitters[0].particles;
    assert_eq!(particles.iter().find(|p| p.id==first_particle.id).unwrap().size,[6.,8.]);
    assert!(particles.iter().any(|p| p.id!=first_particle.id && p.size==[16.,18.]));
}

#[test]
fn lifetime_tint_uses_each_birth_color_and_recovers_after_disabling() {
    let mut emitter = base();
    emitter.initialize.color_parameter = Some("tint".into());
    let scale = [0.25, 1., 0.75, 0.5];
    emitter.update = vec![Module::TintOverLife {
        first: ColorCurve::linear(scale, scale).into(), second: None, random_time: false,
    }];
    let mut instance = input(emitter);
    let mut world = CpuWorld::default();
    let first = [1., 0., 0.5, 0.75];
    let second = [0., 1., 0., 0.25];
    instance.spec.parameters.insert("tint".into(), ParameterValue::Color(first));
    let initial = world.advance(&[instance.clone()], 200).unwrap();
    let birth_id = initial.emitters[0].particles[0].id;
    instance.spec.parameters.insert("tint".into(), ParameterValue::Color(second));
    let aged = world.advance(&[instance.clone()], 400).unwrap();
    let old = aged.emitters[0].particles.iter().find(|p| p.id == birth_id).unwrap();
    assert_eq!(old.color, [0.25, 0., 0.375, 0.375]);
    assert!(aged.emitters[0].particles.iter().any(|p| p.color == [0., 1., 0., 0.125]));
    instance.spec.emitters[0].update.clear();
    let restored = world.advance(&[instance], 100).unwrap();
    assert_eq!(restored.emitters[0].particles.iter().find(|p| p.id == birth_id).unwrap().color, first);
    assert!(restored.emitters[0].particles.iter().any(|p| p.color == second));
}

#[test]
fn lifetime_tint_random_modes_keep_the_same_choice_per_particle() {
    for random_time in [false, true] {
        let mut emitter = base();
        let red = [1.,0.,0.,1.];
        let blue = [0.,0.,1.,1.];
        let (first, second) = if random_time {
            (ColorCurve::linear(red,blue), None)
        } else {
            (ColorCurve::linear(red,red),Some(ColorCurve::linear(blue,blue).into()))
        };
        emitter.update = vec![Module::TintOverLife { first:first.into(), second, random_time }];
        let compiled=emitter.compile(&Default::default()).unwrap().specialize().unwrap();
        let mut colors = Vec::new();
        for id in [9,13,27] {
            let transform=Mat4::IDENTITY.to_cols_array_2d();
            let mut p=spawn_particle(&compiled,id,transform).unwrap();
            update_particle(&mut p,&compiled,transform,0.1,0.).unwrap();
            let color=p.color;
            update_particle(&mut p,&compiled,transform,0.1,0.1).unwrap();
            assert_eq!(p.color,color);
            assert!(color[0]>0. && color[0]<1. && (color[0]+color[2]-1.).abs()<1e-5);
            colors.push(color);
        }
        assert_ne!(colors[0],colors[1]);
    }
}

fn constant(x:f32)->MotionRange {
    MotionRange{first:MotionTrack::Constant(x),second:None}
}

#[test]
fn distance_uses_path_length_and_inherits_birth_velocity() {
    let mut e=base();
    e.spawn.rate=0.0.into();
    e.motion=Some(Box::new(EmitterMotion{
        per_unit:Some(constant(2.)),initial:Some(constant(0.5)),current:None
    }));
    let mut w=CpuWorld::default();
    let mut s=input(e);
    let mut step=|x,ms| {
        s.transform=Mat4::from_translation(Vec3::X*x).to_cols_array_2d();
        w.advance(&[s.clone()],ms).unwrap().emitters[0].particles.clone()
    };
    assert!(step(9.,100).is_empty());
    assert!(step(9.25,100).is_empty());
    let p=step(9.5,100);
    assert_eq!(p.len(),1);
    assert!((p[0].velocity[0]-1.25).abs()<1e-4);
    let p=step(9.5,100);
    assert!((p[0].velocity[0]-1.25).abs()<1e-4);
    assert_eq!(step(10.,50).len(),1);
    assert_eq!(step(9.5,50).len(),3);
}

#[test]
fn current_velocity_stops_when_emitter_stops_and_local_ignores_inheritance() {
    for (space,x) in [(SimulationSpace::World,0.5),(SimulationSpace::Local,0.)] {
        let mut e=base();
        e.space=space;
        e.motion=Some(Box::new(EmitterMotion{current:Some(constant(0.5)),..Default::default()}));
        let mut w=CpuWorld::default();
        let mut s=input(e);
        w.advance(&[s.clone()],100).unwrap();
        s.transform=Mat4::from_translation(Vec3::X).to_cols_array_2d();
        for _ in 0..2 {
            let snap=w.advance(&[s.clone()],100).unwrap();
            let p=&snap.emitters[0].particles[0];
            assert!((p.position[0]-x).abs()<1e-5,"{p:?}");
        }
    }
}

#[test]
fn sheet_uses_individual_age_start_frame_and_row() {
    let mut sprite=AnimatedSprite{program:None,seed:47,sheet:Some(SpriteSheet{
        phase:MotionRange{first:MotionTrack::Keys([0.,1.].map(|t|MotionKey{
            time:t,value:t,incoming:Some(1.),outgoing:Some(1.),in_weight:1./3.,out_weight:1./3.
        }).to_vec()),second:None},
        start:constant(0.125),cycles:1.,row:None,flip:[1.,0.]
    })};
    let mut p=Particle{id:3,age:0.25,lifetime:1.,color:[1.;4],position:[0.;3],previous_position:[0.;3],velocity:[0.;3],rotation:0.,size:[1.;2],ribbon_id:0};
    let a=sprite.cells(&p,4,2);
    assert_eq!((a.first,a.next,a.flip),(3,4,[true,false]));
    p.lifetime=2.;
    assert_eq!(sprite.cells(&p,4,2).first,2);
    sprite.sheet.as_mut().unwrap().row=Some(1);
    assert_eq!(sprite.cells(&p,4,2).first,5);
}

#[test]
fn live_grid_edits_preserve_existing_particles_and_emission_phase() {
    let mut world = CpuWorld::default();
    let mut input = input(base());
    let initial = world.advance(&[input.clone()], 250).unwrap();
    let old = &initial.emitters[0];
    assert_eq!(old.particles.len(), 2);
    for phase in [Some(0.25), Some(0.75), None] {
        let RenderSpec::Sprite { texture, columns, frames, triplanar_coverage, .. } =
            &mut input.spec.emitters[0].render else { unreachable!() };
        *texture = Some("test.png".into());
        *columns = 4;
        *frames = 4;
        *triplanar_coverage = phase.map(|value| SpriteCoverage::Animated(Box::new(AnimatedSprite {
            seed: 9,
            program: None,
            sheet: Some(SpriteSheet {
                phase: constant(value),
                start: constant(0.),
                cycles: 1.,
                row: None,
                flip: [0.; 2],
            }),
        })));
        let frame = world.advance(&[input.clone()], 0).unwrap();
        let current = &frame.emitters[0];
        assert_eq!(current.key, old.key);
        assert_eq!(current.particles, old.particles);
        assert_eq!(current.render, input.spec.emitters[0].render);
        if let RenderSpec::Sprite { triplanar_coverage: Some(SpriteCoverage::Animated(anim)), .. } = &current.render {
            assert_eq!(anim.cells(&current.particles[0], 4, 1).first, (phase.unwrap() * 4.) as u32);
        }
    }
    let next = world.advance(&[input], 50).unwrap();
    assert_eq!(next.emitters[0].particles.len(), 3);
}
