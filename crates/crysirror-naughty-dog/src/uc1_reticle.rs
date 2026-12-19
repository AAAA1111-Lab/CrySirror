// SPDX-License-Identifier: MPL-2.0
//! BCUS98103 c2a90: HUD reticle DC records and the ordinary, unrotated
//! dot/base submit recipe. The request owner is not the ammunition bit.
use crate::dc::{Dc, sid};
use anyhow::{Context, Result, ensure};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
pub(crate) struct Reticles {
    dots: [String; 2],
    dot_size: [f32; 2],
    shadow: [f32; 4],
    rows: HashMap<u32, Reticle>,
}
#[derive(Clone, Debug)]
struct Reticle {
    base: [String; 2],
    normal: [f32; 4],
    size: [f32; 2],
    faded_base: bool,
    // Separate four-direction line paths, not the main reticle image.
    lines: [String; 2],
}
/// Bounded, already-admitted native bit-2 presentation. Not a selected
/// item, not an ammo HUD bit, and consumed once per UI frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Frame {
    pub(crate) player_birth: u64,
    pub(crate) weapon: u32,
    pub(crate) center: [f32; 2],
    pub(crate) alpha: f32,
    pub(crate) base_alpha: f32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Quad<'a> {
    pub material: &'a str,
    pub rect: [f32; 4],
    pub tint: [f32; 4],
}

impl Reticles {
    pub(crate) fn read(dc: &Dc) -> Result<Self> {
        ensure!(dc.uc1, "retail UC1 reticle schema");
        let &hud = dc
            .symbols
            .get(&sid("*hud-settings*"))
            .context("original UC1 HUD settings")?;
        let mem = &dc.mem;
        let root = mem.u32(hud + 0x24)?;
        ensure!(mem.type_of(root)? == 0x9f97_d25b, "UC1 HudReticle class");
        let name = |at| -> Result<String> {
            let p = mem.u32(at)?;
            if p == 0 {
                Ok(String::new())
            } else {
                mem.cstr(p)
            }
        };
        let rgba = |at| -> Result<[f32; 4]> {
            let [r, g, b, a] = [0, 4, 8, 12].map(|o| mem.f32(at + o));
            let color = [r?, g?, b?, a?];
            ensure!(
                color.into_iter().all(|v| v.is_finite() && v >= 0.),
                "invalid UC1 reticle color"
            );
            Ok(color)
        };
        let extent = |at| -> Result<[f32; 2]> {
            let size = [mem.f32(at)?, mem.f32(at + 4)?];
            ensure!(
                size.into_iter().all(|s| s.is_finite() && s > 0.),
                "invalid UC1 reticle size"
            );
            Ok(size)
        };
        let dots = [name(root + 4)?, name(root)?];
        ensure!(
            dots.iter().all(|p| !p.is_empty()),
            "missing original UC1 dot pair"
        );
        let mut rows = HashMap::new();
        let mut seen = HashSet::new();
        let mut at = mem.u32(root + 0x20)?;
        while at != 0 {
            ensure!(
                seen.len() < 128 && seen.insert(at),
                "cycle in UC1 HudReticle"
            );
            ensure!(mem.type_of(at)? == 0x1561_6355, "UC1 HudReticle row class");
            let id = mem.u32(at + 4)?;
            ensure!(
                sid(&mem.cstr(mem.u32(at)?)?) == id,
                "UC1 reticle name/identity"
            );
            let row = Reticle {
                base: [name(at + 0xc)?, name(at + 8)?],
                normal: rgba(at + 0x20)?,
                size: extent(at + 0x40)?,
                faded_base: mem.bytes(at + 0x6c, 1)?[0] != 0,
                lines: [name(at + 0x50)?, name(at + 0x4c)?],
            };
            rows.entry(id).or_insert(row);
            at = mem.u32(at + 0x70)?;
        }
        Ok(Self {
            dots,
            dot_size: extent(root + 8)?,
            shadow: rgba(hud)?,
            rows,
        })
    }

    /// Mode 1 (c2c94), standard zero-rotation presentation with its own
    /// bit-2 latch. Only weapons without explicit directional line
    /// materials are admitted by this recipe. Alpha and center are
    /// receipts of the native producer, not inferred from the HUD panel.
    pub(crate) fn normal(
        &self,
        requested: bool,
        weapon: u32,
        center: [f32; 2],
        alpha: f32,
        base_alpha: f32,
    ) -> Option<[Quad<'_>; 4]> {
        let row = self.rows.get(&weapon)?;
        if !requested
            || !center.into_iter().all(f32::is_finite)
            || ![alpha, base_alpha]
                .into_iter()
                .all(|a| (0. ..=1.).contains(&a))
            || row.base.iter().any(String::is_empty)
            || row.lines.iter().any(|p| !p.is_empty())
        {
            return None;
        }
        let rect = |[w, h]: [f32; 2]| [center[0] - w * 0.5, center[1] - h * 0.5, w, h];
        let tint = |rgba: [f32; 4], a| [rgba[0], rgba[1], rgba[2], a];
        let base_alpha = if row.faded_base {
            alpha * base_alpha
        } else {
            alpha
        };
        let dot = rect(self.dot_size);
        let frame = rect(row.size);
        Some([
            Quad {
                material: &self.dots[0],
                rect: dot,
                tint: tint(self.shadow, alpha),
            },
            Quad {
                material: &self.dots[1],
                rect: dot,
                tint: tint(row.normal, alpha),
            },
            Quad {
                material: &row.base[0],
                rect: frame,
                tint: tint(self.shadow, base_alpha),
            },
            Quad {
                material: &row.base[1],
                rect: frame,
                tint: tint(row.normal, base_alpha),
            },
        ])
    }
}

#[test]
#[ignore = "requires the installed BCUS98103 reticle settings and ELF"]
fn uc1_retail_reticle_modes_do_not_alias_the_ammo_request() -> Result<()> {
    let disc =
        std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let mut dc = Dc::default();
    dc.load(
        sid("hud-settings"),
        &std::fs::read(disc.join("dc1/hud-settings.bin"))?,
    )?;
    let reticles = Reticles::read(&dc)?;
    assert_eq!(reticles.rows.len(), 19);
    let center = [640., 360.];
    let pistol = sid("pistol-semi-a");
    assert!(reticles.normal(false, pistol, center, 1., 1.).is_none());
    let quad = reticles.normal(true, pistol, center, 0.8, 0.4).unwrap();
    assert_eq!(quad[0].rect, [636., 356., 8., 8.]);
    assert!(quad[0].material.ends_with("reticle-dot-shadow/Default"));
    assert!(quad[1].material.ends_with("reticle-dot/Default"));
    assert_eq!(quad[2].rect, [624., 344., 32., 32.]);
    assert!(quad[2].material.ends_with("reticle-thick-shadow/Default"));
    assert!(quad[3].material.ends_with("reticle-thick/Default"));
    assert_eq!(quad[0].tint, [0., 0., 0., 0.8]);
    assert_eq!(quad[3].tint, [1., 1., 1., 0.8 * 0.4]);
    let turret = reticles
        .normal(true, sid("turret-a"), center, 0.8, 0.4)
        .unwrap();
    assert_eq!(turret[2].rect, [576., 328., 128., 64.]);
    assert_eq!(
        turret[3].tint,
        [1., 1., 1., 0.8],
        "turret does not use fade byte"
    );
    assert!(
        reticles
            .normal(true, sid("assault-rifle-a"), center, 1., 1.)
            .is_none(),
        "directional line route is separate"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileExt;
        let elf = std::fs::File::open(disc.join("../../EBOOT.elf"))?;
        for (addr, expected) in [
            (0xc2ad0, 0x5400_07bcu32),
            (0xc2c44, 0x80d1_0024),
            (0xc2c60, 0x817f_0070),
            (0xc2c90, 0x392b_0020),
            (0xc2de4, 0x4bff_c31d),
            (0xc2ea4, 0x4bff_c25d),
            (0xc3530, 0x881f_006c),
            (0xc3610, 0x4bff_baf1),
            (0xc36cc, 0x4bff_ba35),
            (0x317018, 0x4bda_5101),
        ] {
            let mut word = [0; 4];
            elf.read_exact_at(&mut word, addr - 0x10000)?;
            assert_eq!(
                u32::from_be_bytes(word),
                expected,
                "reticle path at {addr:#x}"
            );
        }
    }
    Ok(())
}
