// SPDX-License-Identifier: MPL-2.0
//! Front-end menu pages of `dc1.psarc/menu.bin`.
//!
//! `*menu-pages*` is `{count, page array}`; a page is 0x44 bytes: name
//! (string pointer, StringId), a main title pair at +0x08 and a secondary
//! page label pair at +0x10, flags at +0x1c and its button list at +0x20
//! (count, array). A button is 0x48 bytes: name at +0, type +8, action +0xc,
//! text key at +0x14 (pointer, `StringId`) and a visibility condition at
//! +0x1c and argument +0x20. The provider can supply a dynamic string
//! even if the serialized text pointer is null. Separators are records
//! in the list but not buttons for the cursor to visit.
//!
//! UC3 pages are 0x4c bytes: a further string pair at +0x10 moves the
//! label, flags, button list and provider of UC2's +0x10.. by 8. Buttons
//! keep the UC2 layout. The UC3 flag bits are not mapped (the root page
//! holds 0x50802001 where UC2 holds 0x5001).
use crate::dc::{Dc, sid};
use anyhow::{Context, Result, ensure};

#[cfg(feature = "runtime")]
pub mod new_game;

#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    pub name: String,
    pub text: String,
    pub kind: u32,
    pub condition: u32,
    pub argument: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub name: String,
    pub flags: u32,
    /// Only a plain (provider zero) page's established primary key.
    pub heading: Option<u32>,
    /// Page's second text channel (the legal copy on the root page).
    pub title: Option<String>,
    pub buttons: Vec<Button>,
}

/// Every page of `menu.bin`.
pub fn pages(bytes: &[u8]) -> Result<Vec<Page>> {
    let mut dc = Dc::default();
    let module = dc.load(sid("menu"), bytes)?.clone();
    let (stride, shift) = if dc.uc3 { (0x4c, 8) } else { (0x44, 0) };
    let root = module.entries.iter().find(|(n, _)| *n == sid("*menu-pages*")).map(|(_, a)| *a).context("menu.bin without *menu-pages*")?;
    let m = &dc.mem;
    let text = |at: u32| -> Option<String> { m.u32(at).ok().filter(|p| *p != 0).and_then(|p| m.cstr(p).ok()) };
    let count = m.u32(root)?;
    ensure!(count <= 1024, "menu page count");
    let array = m.u32(root + 4)?;
    let mut out = Vec::with_capacity(count as usize);
    for i in 0..count {
        let page = array + stride * i;
        let mut buttons = Vec::new();
        let list = m.u32(page + 0x20 + shift)?;
        if list != 0 {
            let n = m.u32(list)?;
            ensure!(n <= 256, "menu button count");
            let at = m.u32(list + 4)?;
            for b in 0..n {
                let button = at + 0x48 * b;
                buttons.push(Button {
                    name: text(button).unwrap_or_default(),
                    text: text(button + 0x14).unwrap_or_default(),
                    kind: m.u32(button + 8)?,
                    condition: m.u32(button + 0x1c)?,
                    argument: m.u32(button + 0x20)?,
                });
            }
        }
        // 435120 copies page+0x0c and page+0x14 to plain provider +4
        // and +8. 417F10 reads the former via 3FE77C, not the second
        // string pointer the host historically called the page title.
        let heading = if m.u32(page + 0x28 + shift)? == 0 {
            Some(m.u32(page + 0x0c)?).filter(|key| *key != 0)
        } else { None };
        out.push(Page { name: text(page).unwrap_or_default(), flags: m.u32(page + 0x1c + shift)?,
            heading, title: text(page + 0x10 + shift), buttons });
    }
    Ok(out)
}
