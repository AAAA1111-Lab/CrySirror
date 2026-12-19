// SPDX-License-Identifier: MPL-2.0
//! A PS3 pad driven from the keyboard, for this title only. The layout is
//! RPCS3's default keyboard pad (`keyboard_pad_handler::init_config`):
//! start Enter, select Space, square Z, cross X, circle C, triangle V,
//! d-pad on the arrows, R1 E, R2 T, R3 G, L1 Q, L2 R, L3 F, the left stick
//! on W/A/S/D and the right stick on Home (up) / End (down) / Delete (left)
//! / Page Down (right). The host's key mask has no X or G, so cross is on
//! Space, select moves to Tab and R3 is on B.
//!
//! Action bits below are adapter-internal physical buttons. Script input has
//! a separate ABI; never use these internal numeric masks as script values.
use crysirror_core::service::{InputFrame, InputSourcesFrame, ControllerAxis as Axis, ControllerButton as Button, buttons as b};

pub const UP: u32 = 0x1;
pub const LEFT: u32 = 0x2;
pub const RIGHT: u32 = 0x4;
pub const DOWN: u32 = 0x8;
pub const L2: u32 = 0x10;
pub const R2: u32 = 0x20;
pub const CROSS: u32 = 0x40;
pub const L1: u32 = 0x80;
pub const R1: u32 = 0x100;
pub const SQUARE: u32 = 0x200;
pub const TRIANGLE: u32 = 0x400;
pub const CIRCLE: u32 = 0x800;
pub const R3: u32 = 0x1000;
pub const START: u32 = 0x2000;
pub const SELECT: u32 = 0x4000;
pub const L3: u32 = 0x8000;

// Shared by retail 137B28 (physical to script) and 14685C (script to physical).
const SCRIPT_PRIORITY: [u32; 16] = [
    TRIANGLE, CIRCLE, CROSS, SQUARE, L1, L2, L3, R1,
    R2, R3, START, SELECT, LEFT, RIGHT, UP, DOWN,
];
pub(crate) fn physical_for_script_mask(mask: u32) -> Option<u32> {
    SCRIPT_PRIORITY.get(mask.trailing_zeros() as usize).copied()
}

/// BCAS20097 5B6750..5B693C: the restriction opcode has its own bit
/// order, distinct from pad-get-info. 10..13 are the D-pad; 14/15 feed
/// independent analogue-axis clears in 93448, not a global disable.
/// Bit 5 also excludes the retail pressure-derived bit 20, not exposed
/// as an independent button by this adapter.
const NO_LEFT_STICK:u32=1<<30;
const NO_RIGHT_STICK:u32=1<<31;
pub(crate) fn explicit_restrictions(script:u32)->u32 {
    let fields=[TRIANGLE,CIRCLE,CROSS,SQUARE,L1,L2,L3,R1,R2,R3,UP,DOWN,LEFT,RIGHT,
        NO_LEFT_STICK,NO_RIGHT_STICK];
    fields.iter().enumerate().fold(0,|mask,(bit,&field)| if script & (1<<bit)!=0 {mask|field} else {mask})
}

/// BCAS20097 sub_5B4538 → sub_92750 (player slot) → sub_93720.
/// Presets do not share the explicit opcode's button numbering. In
/// particular, preset 3 retains retail 0x3050, converted via 137B28.
/// Presets 0/5 disable/restore the owner itself in Stage.
pub(crate) fn preset_restrictions(preset: u32) -> u32 {
    let digital = SCRIPT_PRIORITY.into_iter().fold(0, |mask, button| mask | button);
    match preset {
        1 => NO_LEFT_STICK,
        2 => NO_LEFT_STICK | digital,
        3 => NO_LEFT_STICK | (digital & !(TRIANGLE | SQUARE | START | SELECT)),
        4 => digital,
        _ => 0,
    }
}

/// CellPad DIGITAL1/2 converted by UC1 cdce8..cdfc0 using the retail
/// byte selectors at 100a28e0 and masks at 100a28d0. The host Pad uses
/// a separate order. Keep native simultaneous bits for OldPlayer input.
const UC1_PHYSICAL: [u32; 16] = [
    UP, DOWN, LEFT, RIGHT, TRIANGLE, CROSS, SQUARE, CIRCLE,
    L1, L2, R1, R2, START, SELECT, L3, R3,
];
pub(crate) fn uc1_native_buttons(bits: u32) -> u32 {
    UC1_PHYSICAL.iter().enumerate().fold(0, |mask, (index, &button)| {
        mask | if bits & button != 0 { 1 << index } else { 0 }
    })
}

/// UC1 195d90..195dcc -> cf828 and UC2 145a98..145acc -> ad2bc
/// both use inner 0.5 and outer 1. The script dead zone is radial,
/// and full diagonals clamp to unit length.
pub(crate) fn retail_script_stick(stick: [f32; 2]) -> [f32; 2] {
    radial_stick(stick, 0.5)
}

pub(crate) fn radial_stick([x, y]: [f32; 2], inner: f32) -> [f32; 2] {
    if !x.is_finite() || !y.is_finite() { return [0.; 2]; }
    let length = x.mul_add(x, y * y).sqrt();
    if length <= inner || !length.is_finite() { return [0.; 2]; }
    let scale = ((length - inner) / (1. - inner)).min(1.);
    let inverse = length.recip();
    [(x * inverse) * scale, (y * inverse) * scale]
}

/// BCAS25009 ordinary default controller +80/+84 stores 0.3/1.0.
/// 875C64 first admits only a length strictly beyond max(0.1, inner),
/// then normalizes and scales with the 0..1 clamped radial interval.
/// This is not the raw stick sampled by mode-1 script commands.
pub(crate) fn uc3_default_physical_stick(stick:[f32;2])->[f32;2] {
    radial_stick(stick, f32::from_bits(0x3e99_999a))
}

#[test]
fn uc3_default_physical_radial_is_not_uc12_script_radial() {
    let read=uc3_default_physical_stick;
    assert_eq!(read([0.3,0.]),[0.,0.]);
    assert_eq!(read([0.,-0.2]),[0.,0.]);
    assert!((read([0.5,0.])[0]-2./7.).abs()<1e-6);
    assert_eq!(retail_script_stick([0.5,0.]),[0.,0.]);
    assert_eq!(read([0.,-1.]),[0.,-1.]);
    assert_eq!(read([f32::NAN,0.]),[0.,0.]);
    let diagonal=glam::Vec2::from_array(read([1.,1.]));
    assert!(diagonal.abs_diff_eq(glam::Vec2::splat(std::f32::consts::FRAC_1_SQRT_2),1e-6));
}

/// Retail UC3's generated physical buttons (bits 16..21).
/// CellPad's additional face-pressure bits are independent of the
/// ordinary digital Square/Cross bits. 874F54/874F60 load byte indices
/// 14/15; 8751F4/8751FC scale by 1/255; 876C94 sets bits 20/21 only
/// above the original normalized 0.1 threshold.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Uc3PadExtras {
    words: [u32; 3],
}

impl Uc3PadExtras {
    pub(crate) const SQUARE: u32 = 0x10_0000;
    pub(crate) const CROSS: u32 = 0x20_0000;

    pub(crate) fn sample(&mut self, aggregate: &InputFrame, sources: Option<&InputSourcesFrame>, left: [f32;2]) {
        let raw = sources.filter(|s| s.controller_backend);
        let keys = raw.map_or(aggregate, |s| &s.keyboard_pointer).buttons_down;
        let controller = raw.and_then(|s| s.controllers.iter().min_by_key(|p| p.id));
        let pressure = |key, button: Button| {
            if keys & key != 0 { return true; }
            let v = controller.map_or(0., |device| device.buttons[button as usize]);
            if !v.is_finite() { return false; }
            (v.clamp(0.,1.)*255.).round() * f32::from_bits(0x3b80_8081) > 0.1
        };
        // 876C20–876C90 compare the *left* axes directly against
        // the original strict +/-0.5. Native raw Y points down.
        let [x,y] = left;
        let held = (if pressure(b::KEY_Z,Button::West) { Self::SQUARE } else { 0 })
            | (if pressure(b::SPACE,Button::South) { Self::CROSS } else { 0 })
            | (u32::from(y > 0.5) << 16) | (u32::from(y < -0.5) << 17)
            | (u32::from(x < -0.5) << 18) | (u32::from(x > 0.5) << 19);
        let before = self.words[2];
        self.words = [held & !before, before & !held, held];
    }

    pub(crate) fn words(self) -> [u32; 3] { self.words }
}

/// Host key → pad button.
pub const KEYS: [(u64, u32); 16] = [
    (b::ENTER, START),
    (b::TAB, SELECT),
    (b::KEY_Z, SQUARE),
    (b::SPACE, CROSS),
    (b::KEY_C, CIRCLE),
    (b::KEY_V, TRIANGLE),
    (b::LEFT, LEFT),
    (b::DOWN, DOWN),
    (b::RIGHT, RIGHT),
    (b::UP, UP),
    (b::KEY_E, R1),
    (b::KEY_T, R2),
    (b::KEY_B, R3),
    (b::KEY_Q, L1),
    (b::KEY_R, L2),
    (b::KEY_F, L3),
];

/// Pad state for one frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pad {
    pub held: u32,
    pub pressed: u32,
    pub released: u32,
    /// Sticks: x right, y up, each −1..1.
    pub left: [f32; 2],
    pub right: [f32; 2],
}

impl Pad {
    /// Keyboard aliases are edge-only UI actions. Never turn the controller's
    /// aggregate Enter/Escape navigation events into a second physical input.
    pub(crate) fn menu_input(mut self, aggregate: &InputFrame, sources: Option<&InputSourcesFrame>, open: bool) -> Self {
        let keys = sources.filter(|s| s.controller_backend)
            .map_or(aggregate, |s| &s.keyboard_pointer).buttons_pressed;
        if keys & b::ESCAPE != 0 {
            self.pressed = if open { CIRCLE } else { START };
        } else if open && keys & b::ENTER != 0 {
            self.pressed = (self.pressed & !START) | CROSS;
        }
        self
    }

    /// The pad for `input`, with releases against the previous frame.
    pub fn read(previous: &Pad, input: &InputFrame) -> Pad {
        let bits = |mask: u64| KEYS.iter().filter(|(k, _)| mask & k != 0).fold(0, |acc, (_, v)| acc | v);
        let key = |m: u64| f32::from(u8::from(input.buttons_down & m != 0));
        let held = bits(input.buttons_down);
        Pad {
            held,
            pressed: bits(input.buttons_pressed),
            released: previous.held & !held,
            left: [key(b::KEY_D) - key(b::KEY_A), key(b::KEY_W) - key(b::KEY_S)],
            right: [key(b::PAGE_DOWN) - key(b::DELETE), key(b::HOME) - key(b::END)],
        }
    }
    /// The desktop frontend already samples the physical devices before it
    /// maps South to Enter for UI navigation. Do not reverse those navigation
    /// keys: Enter would become START instead of the retail CROSS button, and
    /// navigation has no analogue-stick values at all. Single-player port is
    /// the first connected pad; never synthesize an action from another pad.
    pub fn read_sources(previous:&Pad, aggregate:&InputFrame, sources:Option<&InputSourcesFrame>)->Pad {
        let Some(raw)=sources.filter(|s| s.controller_backend) else{return Self::read(previous,aggregate)};
        let mut pad=Self::read(previous,&raw.keyboard_pointer);
        let Some(device)=raw.controllers.iter().min_by_key(|p|p.id) else{return pad};
        let mut physical=0;
        for (button,bit) in [(Button::South,CROSS),(Button::East,CIRCLE),(Button::West,SQUARE),(Button::North,TRIANGLE),
            (Button::LeftShoulder,L1),(Button::RightShoulder,R1),(Button::LeftTrigger,L2),(Button::RightTrigger,R2),
            (Button::LeftStick,L3),(Button::RightStick,R3),(Button::Select,SELECT),(Button::Start,START),
            (Button::DpadLeft,LEFT),(Button::DpadRight,RIGHT),(Button::DpadUp,UP),(Button::DpadDown,DOWN)] {
            if device.buttons[button as usize]>=0.5 { physical|=bit; }
        }
        for (axis,neg,pos) in [(Axis::DpadX,LEFT,RIGHT),(Axis::DpadY,DOWN,UP)] {
            let f=device.axes[axis as usize];if f>0.5{physical|=pos}else if f < -0.5{physical|=neg}
        }
        for (axis,bit) in [(Axis::LeftTrigger,L2),(Axis::RightTrigger,R2)]{
            if device.axes[axis as usize]>=0.5 {physical|=bit}
        }
        pad.held|=physical;
        pad.pressed|=physical & !previous.held;
        pad.released=previous.held & !pad.held;
        // InputSources axes and the game's pad are both right/up positive.
        // Do not quantise the stick to navigation keys or scale to unit length.
        let choose=|keys:[f32;2],x:Axis,y:Axis| if keys!=[0.,0.] {keys} else {[device.axes[x as usize],device.axes[y as usize]]};
        pad.left=choose(pad.left,Axis::LeftX,Axis::LeftY);
        pad.right=choose(pad.right,Axis::RightX,Axis::RightY);
        pad
    }
    /// BCAS20097: AE318 reads CellPad DIGITAL1/2 via the 16 retail
    /// bytes at E12F50. These produce Naughty Dog's physical bits, not the
    /// standard CellPad packing. AFCD8 writes +94 rising, +98 falling,
    /// +9C held. 1459E8 passes those three fields through 137B28, which
    /// returns *one* script bit in this fixed action priority per field.
    /// Keep simultaneous buttons available to direct gameplay controls.
    pub(crate) fn script_button_words(&self) -> [u32; 3] {
        [self.pressed, self.released, self.held].map(|bits| {
            SCRIPT_PRIORITY.iter().position(|&button| bits & button != 0)
                .map_or(0, |i| 1u32 << i)
        })
    }

    pub(crate) fn filtered(self, enabled: bool, blocked_buttons: u32) -> Self {
        if !enabled {
            return Self::default();
        }
        Self {
            held: self.held & !blocked_buttons,
            pressed: self.pressed & !blocked_buttons,
            released: self.released & !blocked_buttons,
            left: if blocked_buttons & NO_LEFT_STICK!=0 {[0.;2]}else{self.left},
            right: if blocked_buttons & NO_RIGHT_STICK!=0 {[0.;2]}else{self.right},
        }
    }

    /// UC1 OldPlayer's zero-argument disable-all-controls fills both
    /// retail control slots with 01 01 01 01. The active filters clear the
    /// analogue input and all action bits except 0x2000 (Start).
    pub(crate) fn uc1_cinematic(self) -> Self {
        Self {
            held: self.held & START,
            pressed: self.pressed & START,
            released: self.released & START,
            left: [0.; 2],
            right: [0.; 2],
        }
    }

    pub fn down(&self, button: u32) -> bool {
        self.held & button != 0
    }
    pub fn hit(&self, button: u32) -> bool {
        self.pressed & button != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_read_one_priority_button_per_event_word_not_all_buttons() {
        let p=Pad{held:RIGHT|CROSS,pressed:R1|START,released:0,..Default::default()};
        assert_eq!(p.script_button_words(),[0x80,0,0x4]);
        assert!(p.down(RIGHT) && p.down(CROSS));
    }

    #[test]
    fn museum_observe_is_not_the_triangle_context_action_and_hold_is_not_a_new_press() {
        let mut p = Pad {held: UP, pressed: UP, ..Default::default()};
        assert_eq!(p.script_button_words(), [0x4000, 0, 0x4000]);
        p = Pad {held: TRIANGLE, pressed: TRIANGLE, released: UP, ..Default::default()};
        assert_eq!(p.script_button_words(), [1, 0x4000, 1]);
        p.pressed = 0; p.released = 0;
        assert_eq!(p.script_button_words(), [0, 0, 1]);
    }

    #[test]
    fn physical_pad_preserves_stick_and_jump_without_menu_enter() {
        use crysirror_core::service::ControllerInputSample;
        let mut device=ControllerInputSample::default();
        device.axes[Axis::LeftX as usize]=-0.73;
        device.axes[Axis::RightY as usize]=0.28;
        device.buttons[Button::South as usize]=1.;
        let navigation=InputFrame{buttons_down:b::ENTER,buttons_pressed:b::ENTER,..Default::default()};
        let mut sources=InputSourcesFrame{controller_backend:true,controllers:vec![device],..Default::default()};
        let pad=Pad::read_sources(&Pad::default(),&navigation,Some(&sources));
        assert_eq!((pad.left,pad.right),([-0.73,0.],[0.,0.28]));
        assert_eq!((pad.held,pad.pressed),(CROSS,CROSS)); assert!(!pad.hit(START));
        assert_eq!(Pad::read_sources(&pad,&navigation,Some(&sources)).pressed,0);
        sources.controllers.clear();
        assert_eq!(Pad::read_sources(&pad,&navigation,Some(&sources)).released,CROSS);
        sources.keyboard_pointer=navigation;
        let keyboard=Pad::read_sources(&Pad::default(),&navigation,Some(&sources));assert_eq!(keyboard.pressed,START);
    }
    #[test]
    fn uc3_face_pressure_uses_the_original_byte_threshold_and_primary_port() {
        use crysirror_core::service::ControllerInputSample;
        let primary=ControllerInputSample::default();
        let mut secondary=ControllerInputSample {id:1,..Default::default()};
        secondary.buttons[Button::West as usize]=1.;
        let mut input=InputSourcesFrame {controller_backend:true,controllers:vec![secondary,primary],..Default::default()};
        let mut p=Uc3PadExtras::default();
        let nav=InputFrame {buttons_down:b::ENTER,..Default::default()};
        input.controllers[1].buttons[Button::West as usize]=25./255.;
        p.sample(&nav,Some(&input),[0.;2]);
        assert_eq!(p.words(),[0,0,0]);
        input.controllers[1].buttons[Button::West as usize]=26./255.;
        p.sample(&nav,Some(&input),[0.;2]);
        assert_eq!(p.words(),[Uc3PadExtras::SQUARE,0,Uc3PadExtras::SQUARE]);
        assert!(!Pad::read_sources(&Pad::default(),&nav,Some(&input)).down(SQUARE),
            "weak authored face pressure is not the ordinary digital button");
        input.keyboard_pointer.buttons_down=b::SPACE;
        p.sample(&nav,Some(&input),[0.;2]);
        assert_eq!(p.words(),[Uc3PadExtras::CROSS,0,Uc3PadExtras::CROSS | Uc3PadExtras::SQUARE]);
        input.controllers.clear();
        p.sample(&nav,Some(&input),[0.;2]);
        assert_eq!(p.words(),[0,Uc3PadExtras::SQUARE,Uc3PadExtras::CROSS]);
    }

    #[test]
    fn keys_map_to_distinct_buttons() {
        let all = KEYS.iter().fold(0u32, |acc, (_, v)| {
            assert_eq!(acc & v, 0);
            acc | v
        });
        assert_eq!(all, 0xffff);
        let input = InputFrame { buttons_down: b::SPACE | b::KEY_W | b::HOME, buttons_pressed: b::SPACE, pointer_x: 0, pointer_y: 0 };
        let pad = Pad::read(&Pad { held: SQUARE, ..Default::default() }, &input);
        assert!(pad.hit(CROSS) && pad.down(CROSS));
        assert_eq!(pad.released, SQUARE);
        assert_eq!((pad.left, pad.right), ([0., 1.], [0., 1.]));
    }
}
