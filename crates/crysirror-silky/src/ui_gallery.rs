use super::{FULL, INK, Rect, View};
use crate::{
    gallery::{BACK, Gallery, NEXT, PER_PAGE, PREV, Stage, UNLOCK, VARIANT_NAV, variant_cells},
    play::Play,
    profile::Title,
};
use serde_json::json;

impl View {
    fn cg_button(&mut self, id: u32, rect: Rect, source: [u32; 2]) {
        self.atlas(id, "CGMODE_P", [1280, 920], rect, source);
    }
    fn cg_tile(&mut self, id: u32, rect: Rect, sheet: &str, height: u32, index: usize) {
        let [x, y, _, _] = rect;
        let u = (index % 4) as f32 / 4.;
        let v = ((index / 4) * 128) as f32 / height as f32;
        self.layer(
            id,
            [x + 3, y + 3, 228, 128],
            json!({"kind":"image","asset":sheet}),
            Some([u, v, u + 0.25, v + 128. / height as f32]),
        );
    }
    fn cg_frame(&mut self, id: u32, rect: Rect, open: bool, hover: bool) {
        self.cg_button(
            id,
            rect,
            [
                630,
                if !open {
                    402
                } else if hover {
                    134
                } else {
                    0
                },
            ],
        );
    }
    fn cg_arrow(
        &mut self,
        id: u32,
        rect: Rect,
        key: u32,
        page: usize,
        pages: usize,
        hover: Option<u32>,
    ) {
        let left = key == PREV;
        let row = if left && page == 0 || !left && page + 1 == pages {
            3
        } else {
            u32::from(hover == Some(key))
        };
        self.cg_button(id, rect, [if left { 864 } else { 918 }, row * 40]);
    }
    fn cg_index(&mut self, g: &Gallery, title: &Title) {
        let cat = &title.gallery;
        // CGView retains the selected overview frame beneath its dark overlay.
        let selection = match g.stage {
            Stage::Index => g.hover,
            Stage::Variants { group, .. } => Some((group % PER_PAGE) as u32),
            Stage::Image { .. } => None,
        };
        self.pic(20, FULL, "silky/layer/CGMODE_BG.AKB");
        self.cg_button(21, [38, 121, 210, 164], [0, 328]);
        let overview = format!("silky/layer/CGMODE_THM{:02}.AKB", g.page);
        for a in &title.gallery_controls {
            let id = 30 + (a.id & 255) * 7;
            let hover = selection == Some(a.id);
            let [x, y, _, _] = a.rect;
            match a.id {
                0..=11 => {
                    let cell = a.id as usize;
                    let Some(group) = cat.groups.get(g.page * PER_PAGE + cell) else {
                        continue;
                    };
                    let open = group.range.clone().find(|i| g.seen.has(*i));
                    self.cg_frame(id, a.rect, open.is_some(), hover);
                    if let Some(first) = open {
                        if first == group.range.start {
                            self.cg_tile(id + 1, a.rect, &overview, 384, cell);
                        } else {
                            self.cg_tile(
                                id + 1,
                                a.rect,
                                &group.sheet,
                                group.range.len().div_ceil(4) as u32 * 128,
                                first - group.range.start,
                            );
                        }
                        if group.range.len() > 1 {
                            let total = group.range.len();
                            self.cg_fraction(
                                id + 2,
                                g.seen.count(group.range.clone()),
                                total,
                                [
                                    [x + 158, y + 95],
                                    [x + 173, y + 99],
                                    [x + 184 + if total >= 10 { 14 } else { 0 }, y + 107],
                                ],
                            );
                        }
                    }
                }
                PREV | NEXT => self.cg_arrow(
                    130 + a.id - PREV,
                    a.rect,
                    a.id,
                    g.page,
                    cat.groups.len().div_ceil(PER_PAGE),
                    selection,
                ),
                512..=514 => {
                    let n = a.id - 512;
                    self.cg_button(
                        135 + n,
                        a.rect,
                        [
                            972 + n * 74,
                            40 * if n as usize == g.page {
                                2
                            } else {
                                u32::from(hover)
                            },
                        ],
                    );
                }
                BACK => self.cg_button(139, a.rect, [630, 536 + 57 * u32::from(hover)]),
                UNLOCK => self.cg_button(140, a.rect, [708, 536 + 64 * u32::from(hover)]),
                2561 | 2562 => self.cg_button(
                    141 + a.id - 2561, a.rect, [210 * (a.id - 2560), 164 * u32::from(hover)],
                ),
                _ => {}
            }
        }
        let digits = g.seen.completion_percent().to_string();
        for (i, c) in digits.bytes().rev().enumerate() {
            self.cg_button(
                120 + i as u32,
                [1126 - 43 * i as u32, 97, 43, 48],
                [43 * u32::from(c - b'0'), 686],
            );
        }
        self.cg_button(124, [1169, 97, 43, 48], [430, 686]);
        self.cg_button(125, [664, 690, 513, 30], [0, 656]);
        if let Some(control) = selection
            && let Some(caption) = cat.overview_caption(g.page, control, &g.seen)
        {
            self.cg_caption(caption);
        }
    }

    fn cg_caption(&mut self, caption: &str) {
        let mut x = 0;
        let glyphs: Vec<_> = caption
            .chars()
            .map(|character| {
                let width = if character.is_ascii() { 8 } else { 16 };
                let glyph = json!({"character":character, "baseline":[x,17], "cell_width":width});
                x += width;
                glyph
            })
            .collect();
        self.layer(
            126, [782, 696, 400, 24],
            json!({"kind":"glyph_run", "font":"default", "size":14,
                "color":[255,255,255,255], "outline":{"kernel":"disk","radius":2,"color":[0,0,0,255]},
                "glyphs":glyphs}),
            None,
        );
    }
    /// The grid and the footer share glyphs but position their fractions differently.
    fn cg_fraction(&mut self, id: u32, current: usize, total: usize, anchors: [[u32; 2]; 3]) {
        let [[x, y], [sx, sy], [tx, ty]] = anchors;
        if current >= 10 {
            self.cg_button(id, [x - 17, y, 17, 26], [17 * (current / 10) as u32, 734]);
        }
        self.cg_button(id + 1, [x, y, 17, 26], [17 * (current % 10) as u32, 734]);
        self.cg_button(id + 2, [sx, sy, 17, 26], [170, 734]);
        if total >= 10 {
            self.cg_button(
                id + 3,
                [tx - 14, ty, 14, 20],
                [187 + 14 * (total / 10) as u32, 734],
            );
        }
        self.cg_button(
            id + 4,
            [tx, ty, 14, 20],
            [187 + 14 * (total % 10) as u32, 734],
        );
    }
    fn cg_sheet_backdrop(&mut self, id: u32, rect: Rect, paint: serde_json::Value) {
        let op = self.layer(id, rect, paint, None);
        op["layer"]["blend"] = json!({"stored_byte":{"mode":"opaque_scalar256"}});
        op["layer"]["opacity"] = json!(203);
    }

    fn cg_variant_footer(&mut self, page: usize, pages: usize, hover: Option<u32>) {
        // The native sheet blends the black-backed footer over the selected
        // index in one pass. Its transparent texels darken the underlying grid.
        let size = [1280, 65];
        let local = [0, 0, size[0], size[1]];
        let layers = [
            json!({"id":0, "rect":local, "paint":{"kind":"solid","color":[0,0,0,255]}}),
            json!({"id":1, "parent":0, "rect":local, "order":[1,0],
                "paint":{"kind":"image","asset":"silky/layer/CGMODE_P.AKB"},
                "uv":[0.,855.0 / 920.0,1.,1.]}),
        ];
        self.cg_sheet_backdrop(201, [0, 655, 1280, 65],
            json!({"kind":"snapshot","size":size,"layers":layers}));
        if pages > 1 {
            for a in &VARIANT_NAV[..2] {
                let [x, _, w, h] = a.rect;
                // The native footer paints at y=663 but tests pointer hits at y=671.
                self.cg_arrow(250 + a.id - PREV, [x, 663, w, h], a.id, page, pages, hover);
            }
            self.cg_fraction(252, page + 1, pages, [[626, 667], [639, 673], [666, 679]]);
        }
        self.cg_button(
            257,
            VARIANT_NAV[2].rect,
            [630, 536 + 57 * u32::from(hover == Some(BACK))],
        );
    }
    pub(super) fn gallery(&mut self, p: &Play, title: &Title) {
        let g = &p.gallery;
        if let Stage::Image { image, .. } = g.stage {
            self.pic(20, FULL, &title.gallery.images[image]);
            return;
        }
        self.cg_index(g, title);
        if let Stage::Variants { group, page } = g.stage {
            let group = &title.gallery.groups[group];
            self.cg_sheet_backdrop(200, [0, 0, 1280, 655],
                json!({"kind":"solid","color":[0,0,0,255]}));
            self.cg_variant_footer(page, group.range.len().div_ceil(PER_PAGE), g.hover);
            for (image, a) in variant_cells(group, page) {
                let id = 210 + 3 * a.id;
                let open = g.seen.has(image);
                self.cg_frame(id, a.rect, open, g.hover == Some(a.id));
                if open {
                    self.cg_tile(
                        id + 1,
                        a.rect,
                        &group.sheet,
                        group.range.len().div_ceil(4) as u32 * 128,
                        image - group.range.start,
                    );
                }
            }
        }
        if !p.note.is_empty() {
            self.text(260, [285, 684, 800, 36], 18, INK, &p.note);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overview_caption_keeps_halfwidth_digits_and_shows_through_the_sheet() {
        let mut view = View(Default::default());
        view.cg_caption("CG10を表示します");
        view.cg_variant_footer(0, 1, None);
        let caption = &view.0[&126]["layer"]["paint"];
        assert_eq!(caption["color"], json!([255, 255, 255, 255]));
        assert_eq!(caption["outline"]["color"], json!([0, 0, 0, 255]));
        let glyphs = caption["glyphs"].as_array().unwrap();
        assert_eq!(glyphs[2]["character"], "1");
        assert_eq!(glyphs[3]["baseline"][0], 24);
        assert_eq!(glyphs[5]["baseline"][0], 48);
        let sheet = &view.0[&201]["layer"];
        assert_eq!(sheet["opacity"], 203);
        assert_eq!(sheet["blend"], json!({"stored_byte":{"mode":"opaque_scalar256"}}));
        assert_eq!(sheet["paint"]["layers"][1]["parent"], 0);
    }

    #[test]
    fn difference_footer_uses_native_digit_cells_and_alignment() {
        let mut view = View(Default::default());
        view.cg_variant_footer(2, 4, None);
        for (id, rect, src_x) in [
            (253, [626, 667, 17, 26], 51),
            (254, [639, 673, 17, 26], 170),
            (256, [666, 679, 14, 20], 243),
        ] {
            let layer = &view.0[&id]["layer"];
            assert_eq!(layer["rect"], json!(rect));
            assert_eq!(layer["paint"]["asset"], "silky/layer/CGMODE_P.AKB");
            assert_eq!(layer["uv"][0], json!(src_x as f32 / 1280.));
            assert_eq!(layer["uv"][1], json!(734.0_f32 / 920.));
        }
        let mut single = View(Default::default());
        single.cg_variant_footer(0, 1, None);
        assert_eq!(single.0.keys().copied().collect::<Vec<_>>(), [201, 257]);
    }
}
