// SPDX-License-Identifier: MPL-2.0
//! BCUS98103 ordinary HUD ammo recipe: original DC list, NativeQuad 0xbf100
//! submit order/rectangle parameters, and ProcessWeapon's three count lanes.
//! The live adapter supplies the draw owner. The font face is loaded from
//! the original UC1 page; the special weapon-specific comparison is separate.
use crate::dc::{Dc, sid};
use anyhow::{Context, Result, ensure};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
pub(crate) struct Profile {
    overlays: [String; 4], // background, weapon, round, round shadow
    bg: [f32; 4],
    gun: [f32; 4],
    start: [f32; 2],
    normal: [f32; 3],
    chamber: [f32; 4],
    background_color: [f32; 4],
    gun_color: [f32; 4],
    loaded_color: [f32; 4],
    shadow: [f32; 4],
    empty_alpha: f32,
    pub(crate) number: NumberStyle,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct NumberStyle {
    pub origin: [f32; 2],
    pub scale: f32,
    pub tint: [u8; 4],
}
#[derive(Debug, PartialEq)]
pub(crate) struct Quad<'a> {
    pub material: &'a str,
    pub rect: [f32; 4],
    pub color: [f32; 4],
}

pub(crate) fn profiles(dc: &Dc) -> Result<HashMap<u32, Profile>> {
    ensure!(
        dc.uc1,
        "stock retail UC1 HUD binding is not the sequel layout"
    );
    let &hud = dc
        .symbols
        .get(&sid("*hud-settings*"))
        .context("retail UC1 HUD settings")?;
    let m = &dc.mem;
    let ammo = m.u32(hud + 0x20)?;
    ensure!(
        m.u32(ammo - 4)? == 0x1ba1_28bf,
        "original UC1 HUD ammo class"
    );
    let f = |p| m.f32(p);
    let color = |p: u32| -> [Result<f32>; 4] { [0, 4, 8, 12].map(|o| f(p + o)) };
    let [x, y, shift_y, bullet_delta, common_gun_x, bullet_x, empty] =
        [0, 4, 8, 12, 0x34, 0x38, 0x40].map(|i| f(ammo + i));
    let (x, y, shift_y, bullet_delta, common_gun_x, bullet_x, empty) = (
        x?,
        y?,
        shift_y?,
        bullet_delta?,
        common_gun_x?,
        bullet_x?,
        empty?,
    );
    // c2308..c2394 (origin and uniform scale); c2a64 selects the
    // ordinary number color, converted by the native fctiwz path.
    let [r, g, b, a] = color(ammo + 0x1c);
    let raw_tint = [r?, g?, b?, a?];
    let number = NumberStyle {
        origin: [x + f(ammo + 0x2c)?, (y + shift_y) + (f(ammo + 0x14)? + f(ammo + 0x30)?)],
        scale: f(ammo + 0x18)?,
        tint: raw_tint.map(|v| (v.clamp(0., 1.) * 255.) as u8),
    };
    ensure!(
        number.origin.into_iter().chain(raw_tint).all(f32::is_finite)
            && number.scale.is_finite() && number.scale > 0.,
        "nonfinite UC1 HUD ammo number style"
    );
    let [r, g, b, a] = color(hud);
    let shadow = [r?, g?, b?, a?];
    let mut out = HashMap::new();
    let mut seen = HashSet::new();
    let mut at = m.u32(ammo + 0x44)?;
    while at != 0 {
        // BCUS98103 c2170..c21a0 selects the first +04 weapon
        // identity, following the ORIGINAL 0xa0 link (UC2 is 0xc0).
        ensure!(
            seen.len() < 128 && seen.insert(at),
            "cycle in UC1 HUD ammo table"
        );
        ensure!(m.u32(at - 4)? == 0x67a1_1929, "UC1 HUD ammo entry class");
        let weapon = m.u32(at + 4)?;
        ensure!(
            sid(&m.cstr(m.u32(at)?)?) == weapon,
            "UC1 HUD ammo name/identity"
        );
        let paths = [8, 0x2c, 0x34, 0x38].map(|o| {
            m.u32(at + o)
                .and_then(|p| if p == 0 { Ok(String::new()) } else { m.cstr(p) })
        });
        let [bg, gun, round, bullet_shadow] = paths;
        let overlays = [bg?, gun?, round?, bullet_shadow?];
        // We only model the common four-material magazine layout. Empty
        // material pairs are legitimate for a different non-magazine UI.
        if overlays.iter().all(|p| !p.is_empty()) {
            let f = |o| m.f32(at + o);
            let [r, g, b, a] = color(at + 0x1c);
            let background_color = [r?, g?, b?, a?];
            let [r, g, b, a] = color(at + 0x4c);
            let gun_color = [r?, g?, b?, a?];
            let [r, g, b, a] = color(at + 0x6c);
            let loaded_color = [r?, g?, b?, a?];
            let profile = Profile {
                overlays,
                bg: [x + f(0x14)?, y + shift_y + f(0x18)?, f(0x0c)?, f(0x10)?],
                gun: [
                    x + common_gun_x + f(0x64)?,
                    y + shift_y + f(0x68)?,
                    f(0x5c)?,
                    f(0x60)?,
                ],
                start: [x + bullet_x, y + bullet_delta + m.f32(ammo + 0x3c)?],
                normal: [f(0x7c)?, f(0x80)?, f(0x84)?],
                chamber: [f(0x88)?, f(0x8c)?, f(0x90)?, f(0x94)?],
                background_color,
                gun_color,
                loaded_color,
                shadow,
                empty_alpha: empty,
                number,
            };
            ensure!(profile.valid(), "nonfinite UC1 HUD ammo placement");
            out.entry(weapon).or_insert(profile);
        }
        at = m.u32(at + 0xa0)?;
    }
    Ok(out)
}

impl Profile {
    fn valid(&self) -> bool {
        self.bg[..2]
            .iter()
            .chain(&self.gun[..2])
            .chain(&self.start)
            .chain(&self.background_color)
            .chain(&self.gun_color)
            .chain(&self.loaded_color)
            .chain(&self.shadow)
            .all(|v| v.is_finite())
            && [
                &self.bg[2..],
                &self.gun[2..],
                &self.normal,
                &self.chamber[..3],
            ]
            .into_iter()
            .flatten()
            .all(|&v| v.is_finite() && v >= 0.)
            && self.chamber[3].is_finite()
            && (0. ..=1.).contains(&self.empty_alpha)
    }

    /// ProcessWeapon 2b033c..364 publishes the loaded count, visible
    /// total, and magazine count independently. The ordinary weapon's
    /// comparison uses total < capacity (2b02fc); the low-count
    /// global at c2300 is initialized by bec44..bec78 to opaque red.
    pub(crate) fn pistol_total(&self, loaded: u32, reserve: u32, capacity: u32) -> Option<(u32, NumberStyle)> {
        let total = loaded.checked_add(reserve)?;
        if !(1..=128).contains(&capacity) || loaded > capacity || total > i32::MAX as u32 {
            return None;
        }
        let style=if total < capacity {
            NumberStyle {tint: [255, 0, 0, 255], ..self.number}
        } else {
            self.number
        };
        Some((total, style))
    }

    /// 0xc2204..c22f0 background, 0xc247c..c2564 gun. The count-label
    /// draw is between them. c2584..c294c issues shadow
    /// then the visible round per slot. Empty multiplies only alpha.
    pub(crate) fn quads(&self, loaded: u32, capacity: u32) -> Option<Vec<Quad<'_>>> {
        if !(1..=128).contains(&capacity) || loaded > capacity {
            return None;
        }
        let quad = |material, rect, color| Quad {
            material,
            rect,
            color,
        };
        let mut out = Vec::with_capacity(2 + 2 * capacity as usize);
        out.extend([
            quad(self.overlays[0].as_str(), self.bg, self.background_color),
            quad(&self.overlays[1], self.gun, self.gun_color),
        ]);
        let [mut x, y] = self.start;
        for i in 0..capacity {
            let (w, h, advance, dy) = if i + 1 == loaded {
                let [w, h, s, y] = self.chamber;
                (w, h, s, y)
            } else {
                let [w, h, s] = self.normal;
                (w, h, s, 0.)
            };
            let rect = [x, y + dy, w, h];
            let mut tint = self.loaded_color;
            if i >= loaded {
                tint[3] *= self.empty_alpha;
            }
            out.push(quad(&self.overlays[3], rect, self.shadow));
            out.push(quad(&self.overlays[2], rect, tint));
            x += advance;
        }
        Some(out)
    }
}

#[test]
#[ignore = "requires the installed BCUS98103 UI definitions and EBOOT"]
fn uc1_retail_ammo_quads_use_original_count_and_geometry() -> Result<()> {
    let disc =
        std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let mut dc = Dc::default();
    dc.load(
        sid("hud-settings"),
        &std::fs::read(disc.join("dc1/hud-settings.bin"))?,
    )?;
    let all = profiles(&dc)?;
    assert_eq!(all.len(), 17);
    let pistol = all
        .get(&sid("pistol-semi-a"))
        .context("retail first sidearm HUD row")?;
    let q = pistol.quads(3, 8).unwrap();
    assert_eq!(q.len(), 18);
    assert_eq!(q[0].rect, [86., 52., 256., 128.]);
    assert_eq!(q[1].rect, [162., 64., 98., 50.]);
    assert_eq!(q[2].rect, [102., 118., 8., 16.]);
    assert_eq!(q[2].rect, q[3].rect);
    assert_eq!(q[2].color, [0., 0., 0., 0.75]);
    assert!(q[2].material.ends_with("marakov-shadow/Default"));
    assert_eq!(q[6].rect, [114., 115.5, 14., 22.]);
    assert_eq!(q[7].rect, q[6].rect);
    assert_eq!(q[7].color, [0.87, 0.83, 0.71, 1.]);
    assert_eq!(q[8].rect, [124., 118., 8., 16.]);
    assert_eq!(q[9].color, [0.87, 0.83, 0.71, 0.2]);
    assert_eq!(q[16].rect, [148., 118., 8., 16.]);
    assert!(pistol.quads(9, 8).is_none());
    assert!(pistol.quads(0, 0).is_none());
    assert_eq!(pistol.pistol_total(8, 16, 8), Some((24, pistol.number)));
    assert_eq!(pistol.pistol_total(3, 5, 8), Some((8, pistol.number)));
    assert_eq!(pistol.pistol_total(3, 4, 8), Some((7, NumberStyle{tint:[255,0,0,255],..pistol.number})));
    assert_eq!(pistol.pistol_total(3, u32::MAX, 8), None);
    assert_eq!(pistol.number, NumberStyle {
        origin: [102., 74.], scale: 0.75, tint: [221, 211, 181, 255],
    });
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileExt;
        let source = std::fs::File::open(disc.join("../../EBOOT.elf"))?;
        for (address, expected) in [
            (0x2b033c, 0x80ff_0380u32),
            (0x2b0344, 0x811f_0384),
            (0x2b0350, 0x813f_0388),
            (0x2b0364, 0x4be0_bbc5),
            (0xc2188, 0x825f_00a0),
            (0xbec44, 0x3d40_3f80),
            (0xbec48, 0x3900_0000),
            (0xbec6c, 0x914b_000c),
            (0xbec70, 0x910b_0008),
            (0xbec74, 0x914b_0000),
            (0xbec78, 0x910b_0004),
            (0xc239c, 0x8001_01f8),
            (0xc2478, 0x4bff_a101),
            (0xc2498, 0xc009_0034),
            (0xc2a64, 0x3929_001c),
            (0x2b02fc, 0x7f80_d840),
            (0x4762ac, 0x394a_0002),
            (0x4762c4, 0x3908_0002),
            (0x4762c8, 0x38e7_0002),
            (0x6b4bd0, 0x2f9f_0031),
            (0xc2750, 0xc01f_0084),
            (0xc277c, 0xc009_0040),
            (0xc278c, 0xc3ff_0094),
        ] {
            let mut word = [0; 4];
            source.read_exact_at(&mut word, address - 0x10000)?;
            assert_eq!(
                u32::from_be_bytes(word),
                expected,
                "original ammo producer/draw at {address:#x}"
            );
        }
    }
    eprintln!(
        "{} stock magazine profiles, pistol 3/8 yields 18 original quads",
        all.len()
    );
    Ok(())
}
