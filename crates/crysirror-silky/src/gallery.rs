//! CGMode and CGView for the verified Kimaten executable.
use anyhow::{Context, Result, ensure};
use crysirror_core::{
    path::{Mount, VfsPath},
    service::{ClientStorage, buttons},
};
use crysirror_resource::{pe::PeData, read_all};
use std::{collections::BTreeMap, ops::Range};

use crate::profile::Area;

pub const PER_PAGE: usize = 12;
const IMAGES: usize = 261;
const FLAGS: usize = IMAGES.div_ceil(8);
const SEEN_DIRECTORY: &str = "silky-kimaten-cg-seen-v1";
const ALL_FILE: &str = "silky-kimaten-cg-release-v1";

pub struct Group {
    pub sheet: String,
    pub range: Range<usize>,
}

pub struct Catalogue {
    pub groups: Vec<Group>,
    pub images: Vec<String>,
    overview_captions: BTreeMap<u32, String>,
}

impl Catalogue {
    pub fn load(pe: &PeData<'_>) -> Result<Self> {
        fn word(b: &[u8]) -> u32 {
            u32::from_le_bytes(b[..4].try_into().unwrap())
        }
        fn image(pe: &PeData<'_>, va: u32) -> Result<String> {
            let raw = pe.va_slice(u64::from(va), 32)?;
            let end = raw
                .iter()
                .position(|v| *v == 0)
                .context("unterminated Silky CG filename")?;
            let name = std::str::from_utf8(&raw[..end])?.to_ascii_uppercase();
            ensure!(
                name.strip_suffix(".AKB")
                    .is_some_and(|stem| !stem.is_empty()
                        && stem.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')),
                "invalid Silky CG image name"
            );
            Ok(format!("silky/layer/{name}"))
        }
        let mut images = Vec::with_capacity(IMAGES);
        for row in pe.rva_slice(0x169fd0, (IMAGES + 1) * 36)?.chunks_exact(36) {
            if word(row) == u32::MAX {
                break;
            }
            ensure!(
                word(row) as usize == images.len() && row[8..].iter().all(|v| *v == 0),
                "unreviewed Silky CG variant"
            );
            images.push(image(pe, word(&row[4..]))?);
        }
        ensure!(images.len() == IMAGES, "Silky CG variant count");
        let mut groups = Vec::new();
        let mut end = 0;
        for row in pe.rva_slice(0x169dc0, 33 * 16)?.chunks_exact(16) {
            if word(row) == u32::MAX {
                break;
            }
            let start = word(row) as usize;
            let count = word(&row[4..]) as usize;
            ensure!(
                start == end && count > 0 && count <= IMAGES - start,
                "invalid Silky CG group range"
            );
            end = start + count;
            groups.push(Group {
                range: start..end,
                sheet: image(pe, word(&row[8..]))?,
            });
        }
        ensure!(
            groups.len() == 32 && end == images.len(),
            "incomplete Silky CG index"
        );
        let overview_captions = Self::load_overview_captions(pe, groups.len())?;
        Ok(Self { groups, images, overview_captions })
    }

    fn load_overview_captions(pe: &PeData<'_>, groups: usize) -> Result<BTreeMap<u32, String>> {
        // CP932 strings used by the verified CGMode information bar (RVA 0x53121).
        let label = |rva| -> Result<String> {
            let raw = pe.rva_slice(rva, 96)?;
            let end = raw.iter().position(|&b| b == 0).context("unterminated CGMode caption")?;
            encoding_rs::SHIFT_JIS.decode_without_bom_handling_and_without_replacement(&raw[..end])
                .map(|s| s.into_owned()).context("invalid CGMode caption")
        };
        let group_format = label(0x138ea8)?;
        let page_format = label(0x138ee8)?;
        ensure!(group_format.contains("%02d") && page_format.contains("%d"), "unexpected CGMode caption format");
        let mut captions = BTreeMap::new();
        for index in 0..groups {
            captions.insert(index as u32, group_format.replace("%02d", &format!("{index:02}")));
        }
        // The displayed page argument is the low byte of the control ID.
        for page in 0..groups.div_ceil(PER_PAGE) as u32 {
            captions.insert(512 + page, page_format.replace("%d", &page.to_string()));
        }
        for (control, rva) in [
            (PREV, 0x138ebc), (NEXT, 0x138ed0), (BACK, 0x137a00),
            (UNLOCK, 0x138efc), (2561, 0x138f20), (2562, 0x138f3c),
        ] {
            captions.insert(control, label(rva)?);
        }
        Ok(captions)
    }

    pub fn overview_caption(&self, page: usize, control: u32, seen: &Seen) -> Option<&str> {
        let key = if control < PER_PAGE as u32 {
            let index = page * PER_PAGE + control as usize;
            let group = self.groups.get(index)?;
            if !group.range.clone().any(|i| seen.has(i)) {
                return None;
            }
            index as u32
        } else {
            control
        };
        self.overview_captions.get(&key).map(String::as_str)
    }
}

#[derive(Clone)]
pub struct Seen([u8; FLAGS]);
impl Default for Seen {
    fn default() -> Self {
        Self([0; FLAGS])
    }
}
impl Seen {
    pub fn load(storage: &dyn ClientStorage) -> Result<Self> {
        if storage.metadata(Mount::Save, ALL_FILE)?.is_some() {
            let marker = VfsPath::new(Mount::Save, ALL_FILE)?;
            ensure!(
                read_all(storage.open_read(&marker)?.as_ref(), 1)? == [1],
                "invalid Silky gallery release marker"
            );
            return Ok(Self([255; FLAGS]));
        }
        let mut seen = Self::default();
        if storage.metadata(Mount::Save, "FLAG000")?.is_some() {
            let flag = VfsPath::new(Mount::Save, "FLAG000")?;
            seen = Self::from_native(&read_all(storage.open_read(&flag)?.as_ref(), 14848)?)?;
        }
        if storage.metadata(Mount::Save, SEEN_DIRECTORY)?.is_some() {
            for entry in storage.list(Mount::Save, SEEN_DIRECTORY)? {
                if let Ok(index) = entry.parse::<usize>() && index < IMAGES {
                    seen.mark(index);
                }
            }
        }
        Ok(seen)
    }
    pub(crate) fn store(storage: &dyn ClientStorage, index: usize) -> Result<()> {
        ensure!(index < IMAGES, "gallery index out of bounds");
        let marker = VfsPath::new(Mount::Save, &format!("{SEEN_DIRECTORY}/{index}"))?;
        storage.write_atomic(&marker, &[1])?;
        Ok(())
    }

    fn from_native(bytes: &[u8]) -> Result<Self> {
        ensure!(
            bytes.len() == 14848 && bytes.starts_with(b"flagini.mes\0"),
            "unrecognized Kimaten FLAG000"
        );
        Ok(Self(bytes[0x1090..0x1090 + FLAGS].try_into()?))
    }
    pub fn release(storage: &dyn ClientStorage) -> Result<Self> {
        storage.write_atomic(&VfsPath::new(Mount::Save, ALL_FILE)?, &[1])?;
        Ok(Self([255; FLAGS]))
    }
    pub fn has(&self, i: usize) -> bool {
        i < IMAGES && self.0[i / 8] & (1 << (i % 8)) != 0
    }
    pub fn mark(&mut self, i: usize) {
        self.0[i / 8] |= 1 << (i % 8);
    }
    pub fn count(&self, range: Range<usize>) -> usize {
        range.filter(|i| self.has(*i)).count()
    }
    pub fn completion_percent(&self) -> usize {
        let seen = self.count(0..IMAGES);
        match seen {
            0 => 0,
            IMAGES => 100,
            _ => ((seen as f32 / IMAGES as f32 * 100.) as usize).max(1),
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq, Clone, Copy, serde::Serialize)]
pub enum Stage {
    #[default]
    Index,
    Variants {
        group: usize,
        page: usize,
    },
    Image {
        group: usize,
        image: usize,
    },
}

#[derive(Default)]
pub struct Gallery {
    pub page: usize,
    pub stage: Stage,
    pub seen: Seen,
    pub hover: Option<u32>,
    last_pointer: Option<[i32; 2]>,
    cursor: [i32; 2],
}

pub const PREV: u32 = 256;
pub const NEXT: u32 = 257;
pub const BACK: u32 = 768;
pub const UNLOCK: u32 = 1024;

pub fn variant_cells(group: &Group, page: usize) -> impl Iterator<Item = (usize, Area)> {
    let start = group.range.start + page * PER_PAGE;
    let count = group.range.end.saturating_sub(start).min(PER_PAGE);
    let left = (1280 - count.min(4) as u32 * 239) / 2 + 4;
    let top = (690 - count.div_ceil(4) as u32 * 139) / 2 + 16;
    (0..count).map(move |i| {
        (
            start + i,
            Area {
                id: i as u32,
                rect: [
                    left + (i % 4) as u32 * 239,
                    top + (i / 4) as u32 * 139,
                    234,
                    134,
                ],
            },
        )
    })
}
pub const VARIANT_NAV: [Area; 3] = [
    Area {
        id: PREV,
        rect: [535, 671, 54, 40],
    },
    Area {
        id: NEXT,
        rect: [695, 671, 54, 40],
    },
    Area {
        id: BACK,
        rect: [1191, 655, 78, 57],
    },
];
impl Gallery {
    pub fn open(seen: Seen) -> Self {
        Self {
            seen,
            ..Self::default()
        }
    }

    /// Native keyboard selection moves the pointer to the centre of an area.
    /// Keep that position in game coordinates until a real pointer input takes over.
    pub fn point(&mut self, position: [i32; 2], clicked: bool, cat: &Catalogue, controls: &[Area]) {
        if clicked || self.last_pointer != Some(position) {
            self.cursor = position;
            self.last_pointer = Some(position);
        }
        self.hover = self.hit(cat, controls, self.cursor[0], self.cursor[1]);
    }

    pub fn navigate(&mut self, key: u64, cat: &Catalogue, controls: &[Area]) {
        let (count, index, paged) = match self.stage {
            Stage::Index => (
                cat.groups.len().saturating_sub(self.page * PER_PAGE),
                true,
                true,
            ),
            Stage::Variants { group, page } => {
                let len = cat.groups[group].range.len();
                (len.saturating_sub(page * PER_PAGE), false, len > PER_PAGE)
            }
            Stage::Image { .. } => return,
        };
        let count = count.min(PER_PAGE) as u32;
        let id = match (self.hover, key) {
            (None, _) if count > 0 => 0,
            (Some(n @ 0..12), buttons::RIGHT) if n % 4 < 3 && n + 1 < count => n + 1,
            (Some(n @ 0..12), buttons::LEFT) if n % 4 > 0 => n - 1,
            (Some(n @ 0..12), buttons::DOWN) if n + 4 < count => n + 4,
            (Some(n @ 4..12), buttons::UP) => n - 4,
            (Some(0..4), buttons::UP) if index => UNLOCK,
            (Some(UNLOCK), buttons::DOWN) => 3,
            (Some(0 | 4 | 8), buttons::LEFT) if index => 2561,
            (Some(2561), buttons::DOWN) if index => 2562,
            (Some(2562), buttons::UP) if index => 2561,
            (Some(2561 | 2562), buttons::RIGHT) if index => 0,
            (Some(n @ 8..12), buttons::DOWN) if index => [PREV, 512, 514, BACK][(n - 8) as usize],
            (Some(PREV | 512), buttons::UP) if index && count > 9 => 9,
            (Some(NEXT | 513 | 514), buttons::UP) if index && count > 10 => 10,
            (Some(BACK), buttons::UP) if index && count > 11 => 11,
            (Some(PREV), buttons::LEFT) if index => 2562,
            (Some(PREV), buttons::RIGHT) if index => 512,
            (Some(512), buttons::LEFT) if index => PREV,
            (Some(514), buttons::RIGHT) if index => NEXT,
            (Some(n @ 512..=513), buttons::RIGHT) if index => n + 1,
            (Some(n @ 513..=514), buttons::LEFT) if index => n - 1,
            (Some(NEXT), buttons::LEFT) if index => 514,
            (Some(0..12), buttons::DOWN) if !index => {
                if paged {
                    PREV
                } else {
                    BACK
                }
            }
            (Some(PREV | NEXT | BACK), buttons::UP) if !index && count > 0 => count - 1,
            (Some(PREV), buttons::RIGHT) if !index => NEXT,
            (Some(NEXT), buttons::LEFT) if !index => PREV,
            (Some(NEXT), buttons::RIGHT) => BACK,
            (Some(BACK), buttons::LEFT) if paged => NEXT,
            _ => return,
        };
        let rect = match self.stage {
            Stage::Index => controls.iter().find(|a| a.id == id).map(|a| a.rect),
            Stage::Variants { group, page } => variant_cells(&cat.groups[group], page)
                .map(|(_, a)| a)
                .chain(VARIANT_NAV.into_iter().filter(|a| a.id == BACK || paged))
                .find(|a| a.id == id)
                .map(|a| a.rect),
            Stage::Image { .. } => None,
        };
        if let Some([x, y, w, h]) = rect {
            self.cursor = [(x + w / 2) as i32, (y + h / 2) as i32];
            self.hover = Some(id);
        }
    }
    pub fn hit(&self, catalogue: &Catalogue, controls: &[Area], x: i32, y: i32) -> Option<u32> {
        match self.stage {
            Stage::Index => controls.iter().find(|a| a.hit(x, y)).map(|a| a.id),
            Stage::Variants { group, page } => {
                let g = &catalogue.groups[group];
                variant_cells(g, page)
                    .map(|(_, a)| a)
                    .chain(
                        VARIANT_NAV
                            .into_iter()
                            .filter(|a| a.id == BACK || g.range.len() > PER_PAGE),
                    )
                    .find(|a| a.hit(x, y))
                    .map(|a| a.id)
            }
            Stage::Image { .. } => None,
        }
    }
    /// Returns true when backing out to the bonus menu.
    pub fn back(&mut self, cat: &Catalogue) -> bool {
        self.hover = None;
        self.stage = match self.stage {
            Stage::Index => return true,
            Stage::Variants { .. } => Stage::Index,
            Stage::Image { group, image } => Stage::Variants {
                group,
                page: (image - cat.groups[group].range.start) / PER_PAGE,
            },
        };
        false
    }
    pub fn browse_image(&mut self, pressed: u64, cat: &Catalogue) -> bool {
        let forward = buttons::ENTER | buttons::SPACE | buttons::MOUSE_LEFT
            | buttons::RIGHT | buttons::WHEEL_DOWN;
        let backward = buttons::LEFT | buttons::WHEEL_UP;
        let direction = if pressed & forward != 0 {
            NEXT
        } else if pressed & backward != 0 {
            PREV
        } else {
            return false;
        };
        self.select(direction, cat);
        true
    }
    pub fn select(&mut self, id: u32, cat: &Catalogue) {
        match self.stage {
            Stage::Index => match id {
                PREV => self.page = self.page.saturating_sub(1),
                NEXT => self.page = (self.page + 1).min(cat.groups.len().div_ceil(PER_PAGE) - 1),
                512..=514 => self.page = (id - 512) as usize,
                0..=11 => {
                    let group = self.page * PER_PAGE + id as usize;
                    if cat
                        .groups
                        .get(group)
                        .is_some_and(|g| self.seen.count(g.range.clone()) > 0)
                    {
                        self.stage = Stage::Variants { group, page: 0 };
                    }
                }
                _ => {}
            },
            Stage::Variants { group, page } => {
                let range = &cat.groups[group].range;
                let image = range.start + page * PER_PAGE + id as usize;
                match id {
                    PREV => {
                        self.stage = Stage::Variants {
                            group,
                            page: page.saturating_sub(1),
                        }
                    }
                    NEXT => {
                        self.stage = Stage::Variants {
                            group,
                            page: (page + 1).min(range.len().div_ceil(PER_PAGE) - 1),
                        }
                    }
                    0..=11 if range.contains(&image) && self.seen.has(image) => {
                        self.stage = Stage::Image { group, image }
                    }
                    _ => {}
                }
            }
            Stage::Image { group, image } => {
                let next = if id == PREV {
                    (0..image).rev().find(|&i| self.seen.has(i))
                } else {
                    (image + 1..cat.images.len()).find(|&i| self.seen.has(i))
                };
                if let Some(next) = next {
                    let group = cat.groups.partition_point(|g| g.range.end <= next);
                    self.page = group / PER_PAGE;
                    self.stage = Stage::Image { group, image: next };
                } else {
                    self.stage = Stage::Variants {
                        group,
                        page: (image - cat.groups[group].range.start) / PER_PAGE,
                    };
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn completion_shows_nonzero_progress_from_the_first_unlocked_variant() {
        let mut seen = Seen::default();
        for (count, percent) in [
            (0, 0),
            (1, 1),
            (2, 1),
            (5, 1),
            (6, 2),
            (260, 99),
            (261, 100),
        ] {
            for i in 0..count {
                seen.mark(i);
            }
            assert_eq!(seen.completion_percent(), percent, "unlocked {count}");
        }
    }
    fn catalogue() -> Catalogue {
        Catalogue {
            groups: [0..2, 2..39, 39..40]
                .into_iter()
                .map(|range| Group {
                    sheet: String::new(),
                    range,
                })
                .collect(),
            images: vec![String::new(); 40],
            overview_captions: BTreeMap::new(),
        }
    }
    #[test]
    fn flags_and_native_variant_order_survive_gaps() {
        let cat = catalogue();
        let mut bytes = vec![0; 14848];
        bytes[..12].copy_from_slice(b"flagini.mes\0");
        bytes[0x1090] = 2;
        bytes[0x1094] = 1 << 6;
        let mut g = Gallery {
            seen: Seen::from_native(&bytes).unwrap(),
            ..Default::default()
        };
        assert_eq!(g.seen.count(0..IMAGES), 2);
        g.select(2, &cat);
        assert_eq!(g.stage, Stage::Index);
        g.select(0, &cat);
        g.select(0, &cat);
        assert_eq!(g.stage, Stage::Variants { group: 0, page: 0 });
        g.select(1, &cat);
        assert_eq!(g.stage, Stage::Image { group: 0, image: 1 });
        g.select(0, &cat);
        assert_eq!(
            g.stage,
            Stage::Image {
                group: 1,
                image: 38
            }
        );
        g.select(0, &cat);
        assert_eq!(g.stage, Stage::Variants { group: 1, page: 3 });
        g.select(0, &cat);
        g.select(PREV, &cat);
        assert_eq!(g.stage, Stage::Image { group: 0, image: 1 });
        g.select(PREV, &cat);
        assert_eq!(g.stage, Stage::Variants { group: 0, page: 0 });
        g.select(1, &cat);
        g.select(NEXT, &cat);
        g.select(NEXT, &cat);
        assert_eq!(g.hit(&cat, &[], 640, 360), Some(0));
        assert_eq!(g.hit(&cat, &[], 390, 360), None);
        assert_eq!(g.hit(&cat, &[], 720, 685), Some(NEXT));
        g.select(PREV, &cat);
        assert_eq!(g.stage, Stage::Variants { group: 1, page: 2 });
        assert!(!g.back(&cat));
        assert!(g.back(&cat));
        assert!(Seen::from_native(&bytes[..14847]).is_err());
        bytes[0] = 0;
        assert!(Seen::from_native(&bytes).is_err());
    }

    #[test]
    fn overview_hints_follow_focus_on_paged_cells_and_buttons() {
        let mut cat = catalogue();
        cat.groups = (0..13).map(|i| Group { range: i..i + 1, sheet: String::new() }).collect();
        cat.overview_captions = BTreeMap::from([
            (0, "first".into()), (12, "last".into()), (PREV, "previous".into()),
            (512, "page zero".into()), (BACK, "back".into()),
        ]);
        let mut seen = Seen::default();
        assert_eq!(cat.overview_caption(0, 0, &seen), None);
        seen.mark(0);
        seen.mark(12);
        assert_eq!(cat.overview_caption(0, 0, &seen), Some("first"));
        assert_eq!(cat.overview_caption(1, 0, &seen), Some("last"));
        assert_eq!(cat.overview_caption(1, 1, &seen), None);
        assert_eq!(cat.overview_caption(0, PREV, &seen), Some("previous"));
        assert_eq!(cat.overview_caption(1, 512, &seen), Some("page zero"));
        assert_eq!(cat.overview_caption(1, BACK, &seen), Some("back"));
    }
    #[test]
    fn collection_shortcuts_belong_only_to_the_index() {
        let cat = catalogue();
        let mut g = Gallery::default();
        let areas = [
            Area { id: 0, rect: [276, 164, 234, 134] },
            Area { id: 2561, rect: [8, 300, 210, 164] },
            Area { id: 2562, rect: [38, 479, 210, 164] },
        ];
        g.point([393, 231], false, &cat, &areas);
        g.navigate(buttons::LEFT, &cat, &areas);
        assert_eq!(g.hover, Some(2561));
        g.navigate(buttons::DOWN, &cat, &areas);
        g.point([393, 231], false, &cat, &areas);
        assert_eq!(g.hover, Some(2562));
        g.select(0, &cat);
        assert_eq!(g.stage, Stage::Index);
        g.seen.mark(0);
        g.select(0, &cat);
        assert!(matches!(g.stage, Stage::Variants { .. }));
        assert_eq!(g.hit(&cat, &areas, 113, 382), None);
        assert!(!g.back(&cat));
        assert_eq!(g.hit(&cat, &areas, 113, 382), Some(2561));
    }

    #[test]
    fn difference_keyboard_focus_survives_idle_and_yields_to_the_pointer() {
        let cat = catalogue();
        let mut g = Gallery {
            stage: Stage::Variants { group: 0, page: 0 },
            ..Default::default()
        };
        g.point([393, 231], false, &cat, &[]);
        assert_eq!(g.hover, None);
        g.navigate(buttons::RIGHT, &cat, &[]);
        assert_eq!(g.hover, Some(0));
        g.navigate(buttons::RIGHT, &cat, &[]);
        g.point([393, 231], false, &cat, &[]);
        assert_eq!(g.hover, Some(1));
        g.navigate(buttons::RIGHT, &cat, &[]);
        assert_eq!(g.hover, Some(1)); // end of this row
        g.navigate(buttons::DOWN, &cat, &[]);
        assert_eq!(g.hover, Some(BACK));
        g.navigate(buttons::UP, &cat, &[]);
        assert_eq!(g.hover, Some(1));
        g.point([520, 355], false, &cat, &[]);
        assert_eq!(g.hover, Some(0));
        g.navigate(buttons::RIGHT, &cat, &[]);
        g.point([520, 355], true, &cat, &[]);
        assert_eq!(g.hover, Some(0));
    }
    #[test]
    fn full_view_wheel_steps_once_across_unlocked_images_and_returns_to_the_sheet() {
        let cat = catalogue();
        let mut g = Gallery::default();
        for image in [0, 1, 38] {
            g.seen.mark(image);
        }
        g.select(0, &cat);
        g.select(0, &cat);
        assert!(!g.browse_image(0, &cat));
        assert!(g.browse_image(buttons::WHEEL_DOWN | buttons::RIGHT, &cat));
        assert_eq!(g.stage, Stage::Image { group: 0, image: 1 });
        g.browse_image(buttons::WHEEL_DOWN, &cat);
        assert_eq!(g.stage, Stage::Image { group: 1, image: 38 });
        g.browse_image(buttons::WHEEL_UP, &cat);
        assert_eq!(g.stage, Stage::Image { group: 0, image: 1 });
        g.browse_image(buttons::WHEEL_UP, &cat);
        assert_eq!(g.stage, Stage::Image { group: 0, image: 0 });
        g.browse_image(buttons::WHEEL_UP, &cat);
        assert_eq!(g.stage, Stage::Variants { group: 0, page: 0 });
        g.select(1, &cat);
        g.browse_image(buttons::WHEEL_DOWN, &cat);
        g.browse_image(buttons::WHEEL_DOWN, &cat);
        assert_eq!(g.stage, Stage::Variants { group: 1, page: 3 });
    }
    #[test]
    fn centered_variant_cells_have_native_spacing() {
        let cat = catalogue();
        let rects: Vec<_> = variant_cells(&cat.groups[0], 0)
            .map(|(_, a)| a.rect)
            .collect();
        assert_eq!(rects, [[405, 291, 234, 134], [644, 291, 234, 134]]);
        let g = &cat.groups[1];
        assert_eq!(variant_cells(g, 2).count(), 12);
        assert_eq!(
            variant_cells(g, 3).next().unwrap().1.rect,
            [524, 291, 234, 134]
        );
    }
}
