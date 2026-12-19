// SPDX-License-Identifier: MPL-2.0
//! BCAS25009 script-facing primary joypad. Read the original profile,
//! never map a command name to a button by its label. This first slice
//! admits digital buttons and face pressure, authored AND/OR groups, and
//! scalar stick activity. Directional, feedback and alternate-profile
//! behavior remains separate.
use crate::{dc::{sid, Dc}, pad};

/// Opening London/Airport and the installed ordinary SP scripts pass 2.
pub(super) const PRIMARY: u32 = 2;

#[derive(Default)]
pub(super) struct Filter {
    list: [u32; 10],
    count: usize,
    allow: bool,
}
impl Filter {
    pub(super) fn set(&mut self, allow: bool, list: &[u32]) {
        // 982B3C caps the declared list at ten. 876448 replaces it,
        // independently of the timed exclusions at owner +352.
        self.count = list.len().min(self.list.len());
        self.allow = allow;
        self.list[..self.count].copy_from_slice(&list[..self.count]);
    }
    pub(super) fn excludes_every_command(&self) -> bool {
        // The original allow-only query in 8744E0 has no admitted ID
        // in this mode. A nonempty allowlist still resolves per action.
        self.allow && self.count == 0
    }

    pub(super) fn blocks(&self, command: u32) -> bool {
        // 8744e0 compares exact action identity before physical lookup;
        // two commands bound to one physical button are still distinct.
        self.list[..self.count].contains(&command) != self.allow
    }
}

/// 874220 falls back to this profile, then 994a90 searches its sorted IDs.
fn profile_row(dc: &Dc, command: u32) -> Option<(u32, impl Fn(u32) -> Option<u32> + '_)> {
    let m = dc.module(sid("joypad"))?;
    let read = move |address: u32| {
        let end = address.checked_sub(m.base)?.checked_add(4)?;
        (end <= m.len).then(|| dc.mem.u32(address).ok()).flatten()
    };
    let &(name, wrapper) = m.entries.iter().find(|(name, _)| *name == sid("*joypad-default*"))?;
    if dc.symbols.get(&name) != Some(&wrapper) || read(wrapper.checked_sub(4)?)? != 0xcb2e_8080 { return None; }
    let table = read(wrapper)?;
    if read(table.checked_sub(4)?)? != 0x1609_4dd2 { return None; }
    let count = read(table)?;
    if count != 132 || command == 0 { return None; }
    let keys = read(table + 4)?;
    let values = read(table + 8)?;
    let (mut lo, mut hi) = (0, count);
    let row = loop {
        if lo >= hi { return None; }
        let mid = lo + (hi - lo) / 2;
        match read(keys.checked_add(4 * mid)?)?.cmp(&command) {
            std::cmp::Ordering::Less => lo = mid + 1,
            std::cmp::Ordering::Greater => hi = mid,
            std::cmp::Ordering::Equal => break read(values.checked_add(4 * mid)?)?,
        }
    };
    read(row)?;
    Some((row, read))
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Button {
    mask: u32,
    mode: u32,
    window: f32,
}

fn digital_group(dc: &Dc, command: u32) -> Option<([Button; 2], usize, bool)> {
    let (row, read) = profile_row(dc, command)?;
    let buttons = read(row)?;
    let all = match read(row+4)? { 0 => false, 1 => true, _ => return None };
    if read(row + 8)? != 0 || read(row + 12)? != u32::MAX
        || [20, 24, 36].into_iter().any(|i| read(row + i) != Some(0)) { return None; }
    if read(buttons.checked_sub(4)?)? != 0x8564_5135 { return None; }
    let count = read(buttons)? as usize;
    let records = read(buttons + 4)?;
    let mut result = [Button {mask:0,mode:0,window:0.}; 2];
    if count == 0 || count > result.len() { return None; }
    // Validate every member before evaluating the authored group.
    for (i, member) in result[..count].iter_mut().enumerate() {
        let record = records.checked_add(12*i as u32)?;
        let (mask, mode, window) = (read(record)?, read(record + 4)?, f32::from_bits(read(record + 8)?));
        let pressure = matches!(mask, pad::Uc3PadExtras::SQUARE | pad::Uc3PadExtras::CROSS);
        if !mask.is_power_of_two() || (mask > 0xffff && !pressure) || !matches!(mode, 1 | 2 | 4)
            || !window.is_finite() || window < 0. || ((mode == 4 || pressure) && window != 0.) {
            return None;
        }
        *member = Button {mask,mode,window};
    }
    Some((result,count,all))
}

#[cfg(test)]
fn digital_binding(dc: &Dc, command: u32) -> Option<(u32, u32, f32)> {
    let (members, count, _) = digital_group(dc,command)?;
    (count==1).then(|| (members[0].mask,members[0].mode,members[0].window))
}

fn stick_binding(dc: &Dc, command: u32) -> Option<(usize, f32)> {
    let (row, read) = profile_row(dc, command)?;
    if [0, 4, 8, 20, 24, 36].into_iter().any(|i| read(row + i) != Some(0)) { return None; }
    let side = read(row+12)? as usize;
    let minimum = f32::from_bits(read(row+16)?);
    (side <= 1 && minimum.is_finite() && minimum > 0. && minimum <= 1.).then_some((side, minimum))
}

pub(super) fn active(dc: &Dc, command: u32, world: &dyn super::World) -> bool {
    if let Some((side, minimum)) = stick_binding(dc, command) {
        // 8767FC–87685C reads the selected port's stick (875C64,
        // inner 0.2 outer 1) and compares squared output strength
        // against the profile's authored threshold, including equality.
        let input = world.uc3_joypad_pad();
        let [x,y] = pad::radial_stick([input.left,input.right][side], 0.2);
        return x.mul_add(x, y*y) >= minimum*minimum;
    }
    digital(dc,command,world)
}

/// 98E9D4 is a raw analogue-direction query, not ordinary command
/// activity: 874220 selects the row's stick but never calls 8744E0 or
/// checks the scalar action threshold. 875C64 applies radial .2..1.
/// 7FC75C supplies the live camera; 7FAB10->7043D4->A24078 builds its
/// +Z from target-eye. The host stick already has positive Y upwards.
pub(super) fn pressed_towards(dc: &Dc, command: u32, target: [f32; 3], world: &dyn super::World) -> bool {
    use glam::{Vec2, Vec3};
    let Some((side, _)) = stick_binding(dc, command) else { return false; };
    let Some((player, _)) = world.locator(sid("player")) else { return false; };
    let Some(camera) = world.camera_forward() else { return false; };
    if !target.into_iter().chain(player).chain(camera).all(f32::is_finite) { return false; }

    let raw = world.uc3_joypad_pad();
    let [x, y] = pad::radial_stick([raw.left, raw.right][side], 0.2);
    if x == 0. && y == 0. { return false; }
    // 98EBCC/D2E518: atan2(-rawY,-rawX). 98EBF8 adds the camera
    // azimuth and 98EC04 subtracts the original pi/2. 98EC14/38
    // return cos/sin. Keep the native angular definition even if the
    // projected camera is vertical, so atan2 still determines yaw.
    let heading = y.atan2(-x) - std::f32::consts::FRAC_PI_2 + camera[2].atan2(camera[0]);
    let (sin, cos) = heading.sin_cos();
    let delta = Vec3::from(target) - Vec3::from(player); // 98ECF4
    let ground = Vec2::new(delta.x, delta.z);
    // 98ED44 uses TOC vector 0DA24260 on the squared length.
    // The degenerate direction at 98ED20/60 is native world +Z.
    let length2 = ground.length_squared();
    let toward = if length2 > f32::from_bits(0x0da2_4260) {
        ground / length2.sqrt()
    } else { Vec2::Y };
    toward.dot(Vec2::new(cos,sin)) > f32::from_bits(0x3f33_3333)
}

/// 982A8C (rising) / 9829DC (held) read the physical aggregate
/// without testing the current list of allowed abstract commands.
pub(super) fn any_button(world: &dyn super::World, held: bool) -> bool {
    let raw = world.uc3_joypad_pad();
    let generated = world.uc3_joypad_extra_buttons();
    (if held { raw.held | generated[2] } else { raw.pressed | generated[0] }) != 0
}

fn digital(dc: &Dc, command: u32, world: &dyn super::World) -> bool {
    let Some((members,count,all)) = digital_group(dc,command) else { return false; };
    let input = world.uc3_joypad_pad();
    // 874840 reads +9c held, +94 rising, +98 falling for modes 1/2/4.
    // UC3 874e70–874ed4 uses the same 16 DIGITAL1/2 selectors as UC1.
    let generated = world.uc3_joypad_extra_buttons();
    let pressed = pad::uc1_native_buttons(input.pressed) | generated[0];
    let released = pad::uc1_native_buttons(input.released) | generated[1];
    let held = pad::uc1_native_buttons(input.held) | generated[2];
    // 876d48 stores only rising timestamps, zeroed at 874794.
    let seconds = |time: f64| ((time * 300.).round() as f32) * f32::from_bits(0x3b5a_740e);
    let age = |mask| seconds(world.now()) - seconds(world.uc3_joypad_press_at(mask).unwrap_or(0.));
    let test = |r: &Button| match r.mode {
        1 => held & r.mask != 0 && (r.window == 0. || age(r.mask) >= r.window),
        2 => pressed & r.mask != 0 || (r.window > 0. && age(r.mask) <= r.window),
        4 => released & r.mask != 0,
        _ => false,
    };
    // 874AE4 returns immediately on a successful OR limb; 874AF8
    // does the converse for a failed AND limb. Neither merges bit fields.
    if all { members[..count].iter().all(test) } else { members[..count].iter().any(test) }
}

#[cfg(all(test, feature = "runtime"))]
mod tests {
    use super::*;
    use crate::{game::ModuleSource, script::Outcome, ss::{Runtime, World}};
    use anyhow::{Context, Result};

    struct DirectionFixture {
        player: [f32; 3],
        forward: [f32; 3],
        rail: [f32; 3],
    }
    const TEST_SPLINE: u32 = sid("test-squeeze-guide");
    const TEST_SPAWNER: u32 = sid("test-squeeze-trigger");
    #[derive(Default)]
    struct LocalPad(pad::Pad, f64, Option<f64>, pad::Uc3PadExtras, Option<DirectionFixture>);
    impl World for LocalPad {
        fn uc3_joypad_pad(&self) -> pad::Pad { self.0 }
        fn uc3_joypad_extra_buttons(&self) -> [u32;3] { self.3.words() }
        fn uc3_joypad_press_at(&self, mask: u32) -> Option<f64> {
            if mask == 0x80 { self.2 } else { None }
        }
        fn now(&self) -> f64 { self.1 }
        fn print(&mut self, _: &str) {}
        fn level_spawned(&self, _: u32) -> bool { false }
        fn object_spawned(&self, _: u32) -> bool { false }
        fn spawn(&mut self, _: u32) -> bool { false }
        fn kill(&mut self, _: u32) -> bool { false }
        fn locator(&self, who: u32) -> Option<([f32; 3], [f32; 4])> {
            (who == sid("player")).then_some((self.4.as_ref()?.player, glam::Quat::IDENTITY.to_array()))
        }
        fn camera_forward(&self) -> Option<[f32; 3]> { Some(self.4.as_ref()?.forward) }
        fn property(&self, who: u32, key: u32) -> Option<crate::ss::Property> {
            (who == TEST_SPAWNER && key == sid("spline")).then_some(crate::ss::Property::Sid(TEST_SPLINE))
        }
        fn spline_at(&self, spline: u32, t: f32) -> Option<([f32; 3], [f32; 3])> {
            let f = self.4.as_ref()?;
            (spline == TEST_SPLINE).then(|| ((glam::Vec3::from(f.player) + t*glam::Vec3::from(f.rail)).to_array(), f.rail))
        }
        fn spline_distance(&self, spline: u32, position: [f32; 3]) -> Option<f32> {
            let f = self.4.as_ref()?;
            (spline == TEST_SPLINE).then(|| (glam::Vec3::from(position)-glam::Vec3::from(f.player)).dot(glam::Vec3::from(f.rail)))
        }
        fn fade(&mut self, _: [f32; 3], _: f32, _: f32) {}
        fn camera(&mut self, _: u32, _: f32) {}
        fn player_controls(&mut self, _: bool) { panic!("UC3 deprecated restriction delegated") }
        fn sticks(&self, _: u32) -> [f32; 4] { [0.; 4] }
    }

    #[test]
    #[ignore = "requires mounted UC3 bin.psarc"]
    fn uc3_retail_airport_gate_uses_authorized_fresh_interact() -> Result<()> {
        let base = std::path::PathBuf::from(std::env::var("ND_UC3_MAIN")?);
        let archive = crate::adapter::tests::installed_archive_at(&base, "uc3-script-joypad", "bin.psarc")?;
        let mut dc = Dc::default();
        dc.load(sid("joypad"), &ModuleSource::read(&archive, "joypad")?)?;
        assert!(dc.uc3);
        let name = sid("ss-open-a1-gate");
        let module = dc.load(name, &ModuleSource::read(&archive, "ss-open-a1-gate")?)?.clone();
        let expression = module.base + 0x294;
        let (statics, code) = crate::script::lambda_code(&dc, expression)?;
        assert_eq!(&code[..8], &[0x15000000,0x0c010200,0x3f020100,0x0c030000,
            0x43180100,0x43190200,0x431a0300,0x1c000003]);
        assert_eq!([dc.mem.u32(statics)?,dc.mem.u32(statics+4)?,dc.mem.u32(statics+8)?,dc.mem.u32(statics+12)?],
            [sid("joypad-command-active?"),sid("interact"),sid("go"),0x0c1b_54fd]);
        assert_eq!(digital_binding(&dc, sid("interact")), Some((0x10, 2, 0.)));
        assert_eq!(digital_binding(&dc, 0x187b_b094), Some((0x40, 2, 0.)));
        assert_eq!(digital_binding(&dc, 0x77f3_6448), Some((0x80, 2, 0.3)));

        let mut rt = Runtime::new(dc);
        let mut world = LocalPad::default();
        let owner = rt.spawn(name, name, None)?;
        let active = |rt: &mut Runtime, world: &mut LocalPad, slot, command| {
            rt.call_for_test(world, "joypad-command-active?", &[slot, command, 0])
        };
        world.0 = pad::Pad {held: pad::TRIANGLE, ..Default::default()};
        assert_eq!(rt.run_owned_lambda_for_test(&mut world, owner, expression)?, Outcome::Returned(0));

        // R5=0 processes the abstract restriction for physical
        // skills; the Airport script's direct R5=1 observation does not.
        world.0 = pad::Pad {pressed: pad::TRIANGLE | pad::SQUARE, ..Default::default()};
        rt.call_for_test(&mut world, "joypad-disable-commands", &[PRIMARY, sid("interact")])?;
        assert!(rt.uc3_joypad_command_blocked(sid("interact")));
        assert!(!rt.uc3_joypad_command_blocked(0x187b_b094));
        assert_eq!(active(&mut rt, &mut world, 1, sid("interact"))?,0);
        assert_eq!(active(&mut rt, &mut world, PRIMARY, sid("interact"))?,1);
        assert_eq!(active(&mut rt, &mut world, PRIMARY, 0x187b_b094)?,1);
        world.0.pressed = pad::SQUARE;
        assert_eq!(rt.run_owned_lambda_for_test(&mut world, owner, expression)?, Outcome::Returned(0));
        rt.call_for_test(&mut world, "joypad-disable-all-commands-except", &[PRIMARY])?;
        assert!(rt.uc3_joypad_command_blocked(0x187b_b094));
        assert!(rt.uc3_joypad_command_blocked(sid("interact")));
        assert_eq!(active(&mut rt, &mut world, PRIMARY, 0x187b_b094)?,1);
        assert_eq!(rt.call_for_test(&mut world, "player-disable-controls", &[4])?,0);
        assert_eq!(rt.call_for_test(&mut world, "player-disable-controls-explicit", &[0x4808])?,0);
        world.0.pressed = pad::TRIANGLE;
        assert_eq!(rt.run_owned_lambda_for_test(&mut world, owner, expression)?, Outcome::Aborted,
            "stock direct query still accepts fresh Triangle with the ordinary skill blocked");
        assert_eq!(rt.inner.procs.get(owner).context("original gate owner")?.pending_go,Some(0x0c1b_54fd));
        assert!(rt.inner.errors.is_empty(), "{:?}", rt.inner.errors);
        Ok(())
    }

    #[test]
    #[ignore = "requires mounted UC3 bin.psarc"]
    fn uc3_retail_airport_truck_checks_the_original_move_command() -> Result<()> {
        let base = std::path::PathBuf::from(std::env::var("ND_UC3_MAIN")?);
        let archive = crate::adapter::tests::installed_archive_at(&base, "uc3-truck-move", "bin.psarc")?;
        let mut dc = Dc::default();
        dc.load(sid("joypad"), &ModuleSource::read(&archive, "joypad")?)?;
        let truck = dc.load(sid("ss-push-truck"), &ModuleSource::read(&archive, "ss-push-truck")?)?.clone();
        const MOVE: u32 = sid("move");
        let lambda = truck.base+0xe24;
        let (statics, code) = crate::script::lambda_code(&dc, lambda)?;
        assert_eq!(&code[..8], &[0x15000000,0x0c010200,0x3f020100,0x0c030000,
            0x43180100,0x43190200,0x431a0300,0x1c000003]);
        assert_eq!([dc.mem.u32(statics)?,dc.mem.u32(statics+4)?], [sid("joypad-command-active?"),MOVE]);
        assert_eq!(stick_binding(&dc,MOVE),Some((0,0.1)));
        assert_eq!(stick_binding(&dc,sid("camera")),Some((1,0.1)));
        let mut rt = Runtime::new(dc);
        let mut world = LocalPad::default();
        world.0.right = [0.,1.];
        for (left, active) in [([0.,0.],0),([0.,0.27],0),([0.,0.29],1),([0.25,0.25],1),([-1.,0.],1)] {
            world.0.left = left;
            assert_eq!(rt.run_lambda(&mut world, lambda, &[])?,active);
        }
        assert!(!rt.uc3_joypad_command_blocked(MOVE));
        rt.call_for_test(&mut world, "joypad-disable-commands", &[PRIMARY,MOVE])?;
        assert!(rt.uc3_joypad_command_blocked(MOVE));
        assert!(!rt.uc3_joypad_command_blocked(sid("camera")));
        assert_eq!(rt.run_lambda(&mut world, lambda, &[])?,1, "script reads the physical stick despite the skill filter");
        world.0.left = [0.;2];
        assert_eq!(rt.run_lambda(&mut world, lambda, &[])?,0, "no input still means no command");
        world.0.left = [-1.,0.];
        rt.call_for_test(&mut world, "joypad-disable-all-commands-except", &[PRIMARY,MOVE])?;
        assert_eq!(rt.run_lambda(&mut world, lambda, &[])?,1);
        assert!(rt.uc3_joypad_command_blocked(sid("camera")));
        assert!(!Runtime::new(Dc::default()).uc3_joypad_command_blocked(MOVE));
        Ok(())
    }

    #[test]
    #[ignore = "requires mounted UC3 bin.psarc"]
    fn uc3_retail_yemen_journal_only_bypasses_its_separate_action_gate() -> Result<()> {
        let base = std::path::PathBuf::from(std::env::var("ND_UC3_MAIN")?);
        let archive = crate::adapter::tests::installed_archive_at(&base,"uc3-yemen-journal-input","bin.psarc")?;
        let mut dc = Dc::default();
        dc.load(sid("joypad"),&ModuleSource::read(&archive,"joypad")?)?;
        let yemen = dc.load(sid("ss-yemen-temple"),&ModuleSource::read(&archive,"ss-yemen-temple")?)?.base;
        let name = "joypad-command-active-noblock?";
        const SQUARE:u32 = 0xbee3_a376;
        let (statics,code) = crate::script::lambda_code(&dc,yemen+0x1d260)?;
        let at = (0x1f9e4-0x1f268)/4;
        assert_eq!(&code[at..at+8],&[0x15002600,0x0c010200,0x3f022700,0x0c030000,
            0x43180100,0x43190200,0x431a0300,0x1c000003]);
        assert_eq!([dc.mem.u32(statics+0x26*4)?,dc.mem.u32(statics+0x27*4)?], [sid(name),SQUARE]);
        assert_eq!(digital_binding(&dc,SQUARE),Some((0x40,2,0.)));

        let mut rt = Runtime::new(dc);
        let mut w = LocalPad::default();
        w.0 = pad::Pad{pressed:pad::SQUARE,held:pad::SQUARE,..Default::default()};
        let query = |r:&mut Runtime,w:&mut LocalPad,name:&str| r.call_for_test(w,name,&[PRIMARY,SQUARE,0]);
        let regular = "joypad-command-active?";
        assert_eq!([query(&mut rt,&mut w,regular)?,query(&mut rt,&mut w,name)?],[1,1]);
        rt.inner.game.journal_open = true;
        assert_eq!([query(&mut rt,&mut w,regular)?,query(&mut rt,&mut w,name)?],[0,1]);
        rt.call_for_test(&mut w,"joypad-disable-commands",&[PRIMARY,SQUARE])?;
        assert!(rt.uc3_joypad_command_blocked(SQUARE));
        assert_eq!([query(&mut rt,&mut w,regular)?,query(&mut rt,&mut w,name)?],[0,1]);
        w.0.pressed=0;
        assert_eq!(query(&mut rt,&mut w,name)?,0,"journal doesn't turn held into newly pressed");
        w.0.pressed=pad::SQUARE;
        rt.inner.game.journal_open = false;
        assert_eq!([query(&mut rt,&mut w,regular)?,query(&mut rt,&mut w,name)?],[1,1]);
        Ok(())
    }

    #[test]
    #[ignore = "requires mounted UC3 bin.psarc"]
    fn uc3_retail_desert_camera_exits_on_raw_primary_pad_activity() -> Result<()> {
        use crysirror_core::service::InputFrame;
        let base = std::path::PathBuf::from(std::env::var("ND_UC3_MAIN")?);
        let archive = crate::adapter::tests::installed_archive_at(&base,"uc3-any-button-screen","bin.psarc")?;
        let mut dc = Dc::default();
        dc.load(sid("joypad"), &ModuleSource::read(&archive,"joypad")?)?;
        let name = sid("ss-desert-village-intro-start-cam");
        let address = dc.load(name,&ModuleSource::read(&archive,"ss-desert-village-intro-start-cam")?)?.base + 0x550;
        let (statics, code) = crate::script::lambda_code(&dc,address)?;
        assert_eq!(&code[..5], &[0x15000000,0x0c010200,0x43180100,0x1c000001,0x2e160000]);
        assert_eq!(dc.mem.u32(statics)?,sid("joypad-any-button-pressed?"));
        assert_eq!(dc.mem.u32(statics+16)?,sid("go"));
        let next = dc.mem.u32(statics+20)?;
        assert_eq!(next,0xbe5e_ca19);

        let mut rt = Runtime::new(dc);
        let owner = rt.spawn(name,name,None)?;
        let mut w = LocalPad::default();
        let check = |rt:&mut Runtime, w:&mut LocalPad, n, port|
            rt.call_for_test(w,n,&[port]);
        let pressed = "joypad-any-button-pressed?";
        let held = "joypad-any-button-held?";
        // The stock lambda separately ORs raw rising input, CAMERA
        // activity and MOVE activity. None reads the skill allow-list.
        assert_eq!([rt.dc.mem.u32(statics+4)?,rt.dc.mem.u32(statics+8)?,rt.dc.mem.u32(statics+12)?],
            [sid("joypad-command-active?"),sid("camera"),sid("move")]);
        rt.call_for_test(&mut w,"joypad-disable-all-commands-except",&[PRIMARY])?;
        assert!(rt.uc3_joypad_command_blocked(sid("move")));
        assert!(rt.uc3_joypad_command_blocked(sid("camera")));
        assert_eq!(rt.run_owned_lambda_for_test(&mut w,owner,address)?,Outcome::Returned(0));
        for pad in [pad::Pad {right:[1.,0.],..Default::default()},
                    pad::Pad {left:[0.5,0.5],..Default::default()}] {
            w.0 = pad;
            w.3.sample(&InputFrame::default(),None,w.0.left);
            assert_eq!(check(&mut rt,&mut w,pressed,PRIMARY)?,0);
            assert_eq!(rt.run_owned_lambda_for_test(&mut w,owner,address)?,Outcome::Aborted);
            assert_eq!(rt.inner.procs[owner].pending_go,Some(next));
            rt.inner.procs[owner].pending_go=None;
        }
        // Keep only the generated directional edge in this fixture
        // to exercise the raw arm without the scalar-stick alternatives.
        w.0 = pad::Pad::default();
        w.3.sample(&InputFrame::default(),None,[0.5001,0.5001]);
        assert_eq!(w.3.words(),[0x09_0000,0,0x09_0000]);
        assert_eq!(check(&mut rt,&mut w,pressed,1)?,0);
        assert_eq!(check(&mut rt,&mut w,held,PRIMARY)?,1);
        assert_eq!(rt.run_owned_lambda_for_test(&mut w,owner,address)?,Outcome::Aborted);
        assert_eq!(rt.inner.procs[owner].pending_go,Some(next));

        w.3.sample(&InputFrame::default(),None,[0.5001,0.5001]);
        assert_eq!(check(&mut rt,&mut w,pressed,PRIMARY)?,0);
        assert_eq!(check(&mut rt,&mut w,held,PRIMARY)?,1);
        w.3.sample(&InputFrame::default(),None,[-0.51,-0.51]);
        assert_eq!(w.3.words(),[0x06_0000,0x09_0000,0x06_0000]);
        w.3.sample(&InputFrame::default(),None,[0.,0.]);
        assert_eq!(check(&mut rt,&mut w,held,PRIMARY)?,0);
        w.0 = pad::Pad {pressed:pad::L3,held:pad::L3,..Default::default()};
        assert_eq!(check(&mut rt,&mut w,pressed,PRIMARY)?,1);
        assert_eq!(check(&mut rt,&mut w,held,PRIMARY)?,1);
        Ok(())
    }

    #[test]
    #[ignore = "requires mounted UC3 bin.psarc"]
    fn uc3_retail_squeeze_uses_camera_direction_to_the_authored_spline_locator() -> Result<()> {
        let base = std::path::PathBuf::from(std::env::var("ND_UC3_MAIN")?);
        let archive = crate::adapter::tests::installed_archive_at(&base, "uc3-direction-towards", "bin.psarc")?;
        let mut dc = Dc::default();
        dc.load(sid("joypad"), &ModuleSource::read(&archive,"joypad")?)?;
        let mount = |dc:&mut Dc, name:&str| -> Result<u32> {
            Ok(dc.load(sid(name),&ModuleSource::read(&archive,name)?)?.base)
        };
        let squeeze = mount(&mut dc,"ss-analog-squeeze")? + 0x17c;
        let jeep = mount(&mut dc,"ss-drake-jeep-climb")? + 0xe34;
        let toward = sid("joypad-stick-pressed-towards?");
        let move_command = sid("move");
        let (statics, code) = crate::script::lambda_code(&dc,squeeze)?;
        assert_eq!(&code[..6], &[0x15000000,0x0c010200,0x3f020100,0x15030200,0x15040300,0x3f050400]);
        assert_eq!([dc.mem.u32(statics)?,dc.mem.u32(statics+4)?,dc.mem.u32(statics+8)?],
            [toward,move_command,sid("spline-locator-at-distance")]);
        let (statics, code) = crate::script::lambda_code(&dc,jeep)?;
        assert_eq!(&code[37..40], &[0x15000c00,0x0c010200,0x3f020d00]);
        assert_eq!([dc.mem.u32(statics+48)?,dc.mem.u32(statics+52)?], [toward,move_command]);

        let mut rt = Runtime::new(dc);
        let owner = rt.spawn(TEST_SPAWNER,sid("ss-analog-squeeze"),Some(TEST_SPAWNER))?;
        let jeep_owner = rt.spawn(sid("test-jeep"),sid("ss-drake-jeep-climb"),Some(TEST_SPAWNER))?;
        let mut w = LocalPad::default();
        w.4 = Some(DirectionFixture {player:[4.,7.,2.], forward:[0.,0.,1.], rail:[0.,0.,1.]});
        let sample = |rt:&mut Runtime, w:&mut LocalPad| rt.run_owned_lambda_for_test(w,owner,squeeze);
        w.0.right = [0.,1.];
        for (left, accepted) in [([0.,0.],0),([0.,0.2],0),([0.,0.21],1),([0.,-1.],0),
            ([0.8,0.6],0),([0.6,0.8],1),([1.,0.],0)] {
            w.0.left = left;
            assert_eq!(sample(&mut rt,&mut w)?,Outcome::Returned(accepted),"{left:?}");
            assert_eq!(rt.run_owned_lambda_for_test(&mut w,jeep_owner,jeep)?,Outcome::Returned(accepted),"Jeep {left:?}");
        }
        // A different live camera changes the directional result for
        // the same world-space spline and the same player.
        w.4.as_mut().unwrap().forward = [1.,0.,0.];
        w.0.left = [1.,0.];
        assert_eq!(sample(&mut rt,&mut w)?,Outcome::Returned(1));
        w.0.left = [-1.,0.];
        assert_eq!(sample(&mut rt,&mut w)?,Outcome::Returned(0));

        // Direct script activity and direction both bypass the
        // ordinary skill's list. Only the angle query checks heading.
        w.0.left = [1.,0.];
        rt.call_for_test(&mut w,"joypad-disable-commands",&[PRIMARY,move_command])?;
        assert!(rt.uc3_joypad_command_blocked(move_command));
        assert_eq!(rt.call_for_test(&mut w,"joypad-command-active?",&[PRIMARY,move_command,0])?,1);
        assert_eq!(sample(&mut rt,&mut w)?,Outcome::Returned(1));
        assert!(rt.inner.errors.is_empty(), "{:?}", rt.inner.errors);

        let target = super::super::rail_natives::alloc_frame(&mut rt.dc,[4.,9.,2.],glam::Quat::IDENTITY.to_array())?;
        assert_eq!(rt.call_for_test(&mut w,"joypad-stick-pressed-towards?",&[PRIMARY,move_command,target])?,1,
            "native degenerate horizontal target uses +Z, not camera yaw or player facing");
        assert_eq!(rt.call_for_test(&mut w,"joypad-stick-pressed-towards?",&[1,move_command,target])?,0);
        assert_eq!(rt.call_for_test(&mut w,"joypad-stick-pressed-towards?",&[PRIMARY,move_command,0])?,0);
        w.4 = None;
        assert_eq!(rt.call_for_test(&mut w,"joypad-stick-pressed-towards?",&[PRIMARY,move_command,target])?,0);
        Ok(())
    }

    #[test]
    #[ignore = "requires mounted UC3 bin.psarc"]
    fn uc3_retail_pressure_actions_are_not_the_ordinary_square_binding() -> Result<()> {
        use crysirror_core::service::{ControllerButton,ControllerInputSample,InputFrame,InputSourcesFrame};
        let base = std::path::PathBuf::from(std::env::var("ND_UC3_MAIN")?);
        let archive = crate::adapter::tests::installed_archive_at(&base, "uc3-joypad-pressure", "bin.psarc")?;
        let mut dc = Dc::default();
        dc.load(sid("joypad"), &ModuleSource::read(&archive, "joypad")?)?;
        let source = ModuleSource::read(&archive, "ss-syria-under-torch-control-1")?;
        let actions = [0x099d_02d3u32,0x45ab_ce38,0x8d54_3103,0xd11e_5c06,0xdeb2_bfab,0x862f_ff31];
        for (i,action) in actions.iter().enumerate() {
            let mode = [4,1,2,2,1,4][i];
            assert_eq!(digital_binding(&dc,*action), Some((pad::Uc3PadExtras::SQUARE, mode, 0.)));
        }
        assert!(source.chunks_exact(4).any(|w| w == actions[1].to_be_bytes()),
            "installed Syria script references the original pressure command");
        let mut rt = Runtime::new(dc);
        let mut world = LocalPad::default();
        let mut input=InputSourcesFrame {controller_backend:true,controllers:vec![ControllerInputSample::default()],..Default::default()};
        let aggregate=InputFrame::default();
        for (pressure, expected) in [(25.,[0,0,0]),(26.,[0,1,1]),(26.,[0,1,0]),(0.,[1,0,0])] {
            input.controllers[0].buttons[ControllerButton::West as usize]=pressure/255.;
            world.0=pad::Pad::read_sources(&world.0,&aggregate,Some(&input));
            world.3.sample(&aggregate,Some(&input),[0.;2]);
            for (action, accepted) in actions[..3].iter().zip(expected) {
                assert_eq!(rt.call_for_test(&mut world,"joypad-command-active?", &[PRIMARY,*action,0])?,accepted);
            }
            assert_eq!(rt.call_for_test(&mut world,"joypad-command-active?", &[PRIMARY,sid("melee-attack"),0])?,0);
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires mounted UC3 bin.psarc"]
    fn uc3_retail_profile_chords_keep_held_edges_and_physical_ports_distinct() -> Result<()> {
        let base = std::path::PathBuf::from(std::env::var("ND_UC3_MAIN")?);
        let archive = crate::adapter::tests::installed_archive_at(&base, "uc3-joypad-chords", "bin.psarc")?;
        let mut dc = Dc::default();
        dc.load(sid("joypad"), &ModuleSource::read(&archive, "joypad")?)?;
        let mover = dc.load(sid("ss-object-mover"), &ModuleSource::read(&archive, "ss-object-mover")?)?.clone();
        let (statics, code) = crate::script::lambda_code(&dc, mover.base+0x464)?;
        const CHORD:u32 = 0x5282_654e;
        assert_eq!(&code[..8], &[0x15000000,0x0c010200,0x3f020100,0x0c03ffff,
            0x43180100,0x43190200,0x431a0300,0x1c000003]);
        assert_eq!([dc.mem.u32(statics)?,dc.mem.u32(statics+4)?], [sid("joypad-command-active?"),CHORD]);
        assert_eq!(digital_group(&dc, CHORD), Some(([
            Button{mask:0x4000,mode:2,window:0.}, Button{mask:0x8000,mode:1,window:0.}
        ],2,true)));
        let mut rt = Runtime::new(dc);
        let mut world = LocalPad::default();
        let query = |r: &mut Runtime, w: &mut LocalPad, command| {
            r.call_for_test(w,"joypad-command-active?", &[PRIMARY,command,u32::MAX])
        };
        for (pressed,held,accepted) in [(pad::L3,0,0),(0,pad::L3|pad::R3,0),(pad::R3,pad::L3,0),(pad::L3,pad::R3,1)] {
            world.0 = pad::Pad {pressed,held,..Default::default()};
            assert_eq!(query(&mut rt,&mut world,CHORD)?,accepted);
        }
        let horizontal = 0x65bf_51c6;
        for (pressed,accepted) in [(pad::LEFT,1),(pad::RIGHT,1),(pad::UP,0),(0,0)] {
            world.0 = pad::Pad {pressed,held:pad::LEFT,..Default::default()};
            assert_eq!(query(&mut rt,&mut world,horizontal)?,accepted);
        }
        const HOLD_CIRCLE:u32 = 0x776b_0f5b;
        world.0 = pad::Pad {held:pad::CIRCLE,..Default::default()};
        world.2 = Some(2.);
        world.1 = 2.19;
        assert_eq!(query(&mut rt,&mut world,HOLD_CIRCLE)?,0);
        world.1 = 2.21;
        assert_eq!(query(&mut rt,&mut world,HOLD_CIRCLE)?,1);
        world.0 = pad::Pad::default();
        assert_eq!(query(&mut rt,&mut world,HOLD_CIRCLE)?,0);
        Ok(())
    }

    #[test]
    #[ignore = "requires mounted UC3 bin.psarc"]
    fn uc3_retail_london_command_preserves_original_buffer_window() -> Result<()> {
        let base = std::path::PathBuf::from(std::env::var("ND_UC3_MAIN")?);
        let archive = crate::adapter::tests::installed_archive_at(&base, "uc3-script-joypad-buffer", "bin.psarc")?;
        let mut dc = Dc::default();
        dc.load(sid("joypad"), &ModuleSource::read(&archive, "joypad")?)?;
        let london = dc.load(sid("ss-london"), &ModuleSource::read(&archive, "ss-london")?)?.clone();
        const CIRCLE: u32 = 0x77f3_6448;
        // The actual London tutorial callback 1655C checks this command
        // before taking its follow-up state; the timeout is asset data.
        let (statics, code) = crate::script::lambda_code(&dc, london.base+0x1655c)?;
        assert_eq!(&code[..8], &[0x15000000,0x0c010200,0x3f020100,0x0c030000,
            0x43180100,0x43190200,0x431a0300,0x1c000003]);
        assert_eq!([dc.mem.u32(statics)?,dc.mem.u32(statics+4)?], [sid("joypad-command-active?"),CIRCLE]);
        let mut rt = Runtime::new(dc);
        let mut world = LocalPad::default();
        let query = |r: &mut Runtime, w: &mut LocalPad| r.call_for_test(w,"joypad-command-active?", &[PRIMARY, CIRCLE, 0]);
        world.1 = 2.;
        assert_eq!(query(&mut rt, &mut world)?, 0, "ordinary controller has no new action");
        world.0 = pad::Pad {pressed:pad::CIRCLE, held:pad::CIRCLE,..Default::default()};
        world.2 = Some(2.);
        assert_eq!(query(&mut rt, &mut world)?, 1);
        world.0 = pad::Pad::default();
        world.1 = 2.29;
        assert_eq!(query(&mut rt, &mut world)?, 1, "actual brief post-release buffering");
        world.1 = 2.31;
        assert_eq!(query(&mut rt, &mut world)?, 0, "held state alone cannot renew old rising-edge receipt");
        Ok(())
    }
}
