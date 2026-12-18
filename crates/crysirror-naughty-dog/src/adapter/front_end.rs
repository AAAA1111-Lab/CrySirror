// SPDX-License-Identifier: MPL-2.0
//! Monolithic kind-44 front-end widget in the UC3 menu module.
//! The player can only start the offline single-player campaign. Keep the
//! other modes visible and focusable, without treating them as New Game.
use super::{
    ClientId, HostServices, MAIN, Mount, Result, SCREEN, UI_LAYER, VfsPath, json, read_all,
};
use crate::{menu::Page, pad};
use serde_json::Value;

const ROOT: &str = "PAGE_ROOT_MAIN";
const CHOOSER: &str = "PAGE_ROOTPROFILE";
const MODES: [&str; 3] = ["sp", "mp", "coop"];

pub(super) fn chooser(page: &Page) -> bool {
    page.name == CHOOSER
        && page
            .buttons
            .iter()
            .any(|b| b.kind == 44 && b.name == "FRONT_END")
}

/// One rising edge can perform at most one stack operation. In particular
/// the START which opens the widget must not also confirm its first panel.
pub(super) fn route(
    pages: &[Page],
    stack: &mut Vec<usize>,
    selected: &mut usize,
    profile: bool,
    pad: &pad::Pad,
) -> bool {
    let Some(page) = stack.last().and_then(|&i| pages.get(i)) else {
        return false;
    };
    if page.name == ROOT
        && pad.hit(pad::START | pad::CROSS)
        && page
            .buttons
            .iter()
            .any(|b| b.kind == 2 && b.name == "BUTTON_TITLE_START")
        && let Some(i) = pages.iter().position(chooser)
    {
        stack.push(i);
        *selected = 0;
        return true;
    }
    if !chooser(page) {
        return false;
    }
    if pad.hit(pad::CIRCLE) {
        if stack.len() > 1 {
            stack.pop();
        }
        *selected = 0;
    } else if pad.hit(pad::LEFT | pad::UP) {
        *selected = (*selected + MODES.len() - 1) % MODES.len();
    } else if pad.hit(pad::RIGHT | pad::DOWN) {
        *selected = (*selected + 1) % MODES.len();
    } else if *selected == 0 && pad.hit(pad::CROSS | pad::START) {
        let target = if profile {
            "PAGE_PROFILE"
        } else {
            "PAGE_NEWPROFILE"
        };
        if let Some(i) = pages.iter().position(|p| p.name == target) {
            stack.push(i);
            *selected = 0;
        }
    }
    true
}

#[derive(Default)]
pub(super) struct Panels {
    // The FE constructor (0x221228 onward) loads three color pages
    // followed by their monochrome partners, independently of menu.pak.
    assets: [[Option<VfsPath>; 2]; 3],
}

fn file(mode: &str, color: bool) -> String {
    format!(
        "vtex1/frontend/{mode}-{}.dds",
        if color { "color" } else { "bw" }
    )
}

fn decode(bytes: &[u8]) -> Result<crysirror_image::ImageSurface> {
    let mut image = crysirror_image::decode_standard(bytes)?;
    image.flip_rows()?;
    Ok(image)
}

impl Panels {
    pub(super) fn load(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        mut warn: impl FnMut(String),
    ) {
        for (mode, name) in MODES.iter().enumerate() {
            for color in [false, true] {
                let relative = file(name, color);
                let mut upload = || -> Result<VfsPath> {
                    let path = VfsPath::new(Mount::Asset, &format!("{MAIN}/{relative}"))?;
                    let source = host.storage(client)?.open_asset(&path)?;
                    let image = decode(&read_all(source.as_ref(), 4 << 20)?)?;
                    let slot = 0x4e44_4c10 + (mode * 2 + color as usize) as u32;
                    Ok(host.upload_rgba(client, slot, image.width, image.height, &image.rgba)?)
                };
                match upload() {
                    Ok(p) => self.assets[mode][color as usize] = Some(p),
                    Err(e) => warn(format!("front end {relative}: {e:#}")),
                }
            }
        }
    }

    /// Host layout in the existing 1280x720 UI space. The original pages
    /// are 512x256. Keep their aspect ratio, including at the focused size.
    pub(super) fn draw(
        &self,
        out: &mut [Value],
        selected: usize,
        label: impl Fn(u32, [i32; 4], usize, [u8; 4]) -> Value,
    ) {
        let step = SCREEN[0] as i32 / 3;
        for (i, assets) in self.assets.iter().enumerate() {
            let active = i == selected;
            let w = if active { 416 } else { 376 };
            let center = step * i as i32 + step / 2;
            let id = UI_LAYER + 2 + i as u32;
            if let Some(path) = assets[active as usize]
                .as_ref()
                .or(assets[(!active) as usize].as_ref())
            {
                out[2 + i] = json!({"op":"put","layer":{"id":id,"rect":[center-w/2,350-w/4,w,w/2],"paint":{"kind":"image","asset":path.relative()}}});
            }
            let color = match (active, i == 0) {
                (true, true) => [255, 255, 255, 255],
                (false, true) => [213, 213, 213, 255],
                (true, false) => [180, 180, 180, 255],
                (false, false) => [126, 126, 126, 255],
            };
            out[5 + i] = label(id + 3, [center - step / 2, 470, step, 56], i, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu::Button;
    fn page(name: &str, button: &str, kind: u32) -> Page {
        Page {
            name: name.into(),
            flags: 0,
            heading: None,
            title: None,
            buttons: vec![Button {
                name: button.into(),
                kind,
                text: String::new(),
                condition: 0,
                argument: 0,
            }],
        }
    }
    fn exercise(pages: &[Page]) {
        let root = pages.iter().position(|p| p.name == ROOT).unwrap();
        let mut stack = vec![root];
        let mut sel = 0;
        let press = |stack: &mut Vec<usize>, sel: &mut usize, profile, pressed| {
            route(
                pages,
                stack,
                sel,
                profile,
                &pad::Pad {
                    pressed,
                    ..Default::default()
                },
            )
        };
        assert!(press(&mut stack, &mut sel, false, pad::START));
        assert_eq!(stack.len(), 2);
        assert!(chooser(&pages[stack[1]]));
        press(&mut stack, &mut sel, false, pad::RIGHT);
        press(&mut stack, &mut sel, false, 0);
        press(&mut stack, &mut sel, false, pad::CROSS);
        assert_eq!((stack.len(), sel), (2, 1));
        press(&mut stack, &mut sel, false, pad::CIRCLE | pad::CROSS);
        assert_eq!(stack, vec![root]);
        for profile in [false, true] {
            press(&mut stack, &mut sel, profile, pad::CROSS);
            press(&mut stack, &mut sel, profile, pad::CROSS);
            assert_eq!(
                pages[stack[2]].name,
                if profile {
                    "PAGE_PROFILE"
                } else {
                    "PAGE_NEWPROFILE"
                }
            );
            stack.truncate(1);
        }
    }
    #[test]
    fn uc3_mode_selection_edges_and_legacy_fallback() {
        let pages = [
            page(ROOT, "BUTTON_TITLE_START", 2),
            page(CHOOSER, "FRONT_END", 44),
            page("PAGE_NEWPROFILE", "", 1),
            page("PAGE_PROFILE", "", 1),
        ];
        exercise(&pages);
        let mut stack = vec![0];
        let mut sel = 0;
        assert!(!route(
            &pages[..1],
            &mut stack,
            &mut sel,
            false,
            &pad::Pad {
                pressed: pad::START,
                ..Default::default()
            }
        ));
        assert_eq!(stack, vec![0]);
    }
    #[test]
    #[cfg(feature = "runtime")]
    #[ignore = "read-only menu module and installed panel textures"]
    fn uc3_disc_front_end() -> Result<()> {
        let base = std::path::PathBuf::from(std::env::var("ND_UC3_MAIN")?);
        let archive = crate::adapter::tests::installed_archive_at(&base, "uc3-menu", "bin.psarc")?;
        let pages = crate::menu::pages(&crate::game::ModuleSource::read(&archive, "menu")?)?;
        exercise(&pages);
        use crate::adapter::{MenuAction, MenuCheckpoint, menu_rows_for};
        let rows = |name: &str, ck| {
            menu_rows_for(pages.iter().find(|p| p.name == name).unwrap(), ck, true)
                .map(|row| row.action)
                .collect::<Vec<_>>()
        };
        assert!(matches!(
            rows("PAGE_NEWPROFILE", None).as_slice(),
            [MenuAction::Page("PAGE_NEWGAME")]
        ));
        let checkpoint = Some(MenuCheckpoint {
            entry: false,
            task: (1, 2),
        });
        assert!(matches!(
            rows("PAGE_PROFILE", checkpoint).first(),
            Some(MenuAction::Continue)
        ));
        assert!(matches!(
            rows("PAGE_NEWGAME", None).as_slice(),
            [
                MenuAction::NewGame(0),
                MenuAction::NewGame(1),
                MenuAction::NewGame(2),
                MenuAction::NewGame(3),
                MenuAction::None
            ]
        ));

        let mut panels = Panels::default();
        for (i, mode) in MODES.iter().enumerate() {
            let mut pair = vec![];
            for color in [false, true] {
                let name = file(mode, color);
                let surface = decode(&std::fs::read(base.join(&name))?)?;
                assert_eq!((surface.width, surface.height), (512, 256));
                assert!(surface.rgba.chunks_exact(4).any(|p| p[3] != 0));
                pair.push(surface.rgba);
                panels.assets[i][color as usize] = Some(VfsPath::new(Mount::Asset, &name)?);
            }
            assert!(pair[0] != pair[1]);
        }
        for selected in 0..3 {
            let mut commands = vec![Value::Null; 12];
            panels.draw(&mut commands, selected, |_, _, _, _| Value::Null);
            for (i, mode) in MODES.iter().enumerate() {
                assert_eq!(
                    commands[2 + i]["layer"]["paint"]["asset"],
                    file(mode, i == selected)
                );
            }
        }
        Ok(())
    }
}
