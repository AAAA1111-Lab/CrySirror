//! Kimaten investigation notebook. The scenario owns acquisition and read flags.
use super::Room;
use crate::mes::machine::Variables;
use anyhow::{Result, ensure};

// Display order in the native notebook at 0x535eb0. The last fourteen flag
// numbers do not follow the order of the article images.
pub(crate) const FLAGS: [usize; 36] = [
    900, 901, 902, 903, 904, 905, 906, 907, 908, 909, 910, 911, 912, 913, 914, 915, 916, 917, 918,
    919, 920, 921, 922, 924, 925, 929, 926, 936, 930, 927, 935, 934, 931, 933, 932, 928,
];
const ASSET_HEIGHTS: [u32; 36] = [
    991, 705, 549, 705, 548, 911, 1984, 2195, 1983, 2139, 1405, 235, 472, 365, 836, 209, 262, 391,
    130, 340, 497, 104, 2011, 105, 77, 458, 261, 51, 160, 496, 77, 287, 156, 131, 2034, 131,
];
pub(crate) const VISIBLE_ROWS: usize = 14;
pub(crate) const RECORDING_ROW: usize = 28;
const LAST_PAGE: usize = (FLAGS.len() - 1) / VISIBLE_ROWS * VISIBLE_ROWS;
pub(crate) const BODY_WINDOW: u32 = 523;
pub(crate) const TRACK_TOP: u32 = 119;
pub(crate) const THUMB_HEIGHT: u32 = 51;
const THUMB_TRAVEL: u32 = 508 - THUMB_HEIGHT;

#[derive(Default)]
struct Article {
    height: u32,
    split: u32,
    omitted: u32,
    marker: Option<u32>,
}

impl Article {
    fn from_flags(row: usize, vars: &Variables) -> Result<Self> {
        let cuts: &[u32] = match row {
            0 => &[276, 638],
            1 => &[640],
            3 => &[482],
            4 => &[220],
            5 => &[221, 506, 740],
            6 => &[456, 716, 1292, 1396, 1864],
            7 => &[462, 904, 1140, 1298, 1534, 2105],
            8 => &[352, 950, 1210, 1344, 1866],
            9 => &[250, 666, 926, 1680, 2022],
            10 => &[1052],
            12 => &[145],
            14 => &[245, 740],
            17 => &[117],
            20 => &[170, 352],
            _ => &[],
        };
        let stage = if cuts.is_empty() {
            0
        } else {
            usize::from(vars.byte(940 + row))
        };
        ensure!(
            stage <= cuts.len(),
            "invalid notebook stage {stage} for row {}",
            row + 1
        );
        let bottom = cuts.get(stage).copied().unwrap_or(ASSET_HEIGHTS[row]);
        let (split, omitted) = match row {
            5 if vars.byte(985) == 0 => (221, 285),
            6 if vars.byte(986) == 0 => (1292, 104),
            8 if vars.byte(988) == 0 => (1210, 134),
            20 if vars.byte(1000) == 0 => (170, 182),
            _ => (bottom, 0),
        };
        let compact = |source: u32| source.min(split) + source.saturating_sub(split + omitted);
        let height = compact(bottom);
        let marker = stage
            .checked_sub(1)
            .map(|previous| compact(cuts[previous]) + 16)
            .filter(|&start| start < height);
        Ok(Self {
            height,
            split,
            omitted,
            marker,
        })
    }
}

pub(crate) struct Notice {
    pub(crate) text: String,
    pub(crate) columns: u32,
    pub(crate) until: u64,
}

pub(crate) fn present_notices(lines: &[String], now: u64) -> Vec<Notice> {
    // The native presenter measures the longest CP932 string in a batch.
    let columns = lines
        .iter()
        .map(|line| encoding_rs::SHIFT_JIS.encode(line).0.len() / 2)
        .max()
        .unwrap_or(0)
        .min(60) as u32;
    lines
        .iter()
        .map(|text| Notice {
            text: text.clone(),
            columns,
            until: now.saturating_add(4000),
        })
        .collect()
}

#[derive(Default)]
pub(crate) struct Notebook {
    article: Article,
    pub(crate) recording: Option<usize>,
    pub(crate) first: usize,
    pub(crate) selected: Option<usize>,
    pub(crate) scroll: u32,
    pub(crate) hover: Option<u32>,
}

impl Room {
    pub(crate) fn notebook_acquired(&self) -> bool {
        self.vm.vars.byte(899) != 0
    }

    pub(crate) fn entry_status(&self, row: usize) -> u8 {
        Notebook::status(&self.vm.vars, row)
    }
}

impl Notebook {
    pub(crate) fn status(vars: &Variables, row: usize) -> u8 {
        FLAGS.get(row).map_or(0, |&flag| vars.byte(flag))
    }

    pub(crate) fn select(&mut self, room: &mut Room, visible_row: usize) -> Result<()> {
        if !room.notebook_acquired() {
            return Ok(());
        }
        self.select_visible(&mut room.vm.vars, visible_row)
    }

    // Title progress supplies a private copy of the +1000 bank at the
    // scenario indices. Reading an article must not edit the current save.
    pub(crate) fn select_title(&mut self, vars: &mut Variables, visible_row: usize) -> Result<()> {
        let previous = self.selected;
        self.select_visible(vars, visible_row)?;
        if let Some(row) = self.selected
            && previous != self.selected
        {
            // Title-only read marker at 0x4823cd, in the same +1000 bank.
            vars.set_byte(FLAGS[row] + 120, 1);
        }
        Ok(())
    }

    fn select_visible(&mut self, vars: &mut Variables, visible_row: usize) -> Result<()> {
        if visible_row >= VISIBLE_ROWS || self.selected == Some(self.first + visible_row) {
            return Ok(());
        }
        self.select_row(vars, self.first + visible_row)
    }

    fn select_row(&mut self, vars: &mut Variables, row: usize) -> Result<()> {
        let Some(&flag) = FLAGS.get(row) else {
            return Ok(());
        };
        if vars.byte(flag) == 0 {
            return Ok(());
        }
        self.article = Article::from_flags(row, vars)?;
        if self.selected != Some(row) {
            self.scroll = 0;
        }
        self.selected = Some(row);
        self.scroll = self.scroll.min(self.scroll_limit());
        vars.set_byte(flag, 1);
        if row == 30 && vars.byte(940) != 2 {
            vars.set_byte(900, 3);
            vars.set_byte(940, 2);
        }
        Ok(())
    }

    pub(crate) fn body(&self) -> Option<(u32, u32)> {
        Some((ASSET_HEIGHTS[self.selected?], self.article.height))
    }

    pub(crate) fn body_strips(&self) -> impl Iterator<Item = (u32, u32, u32)> {
        let bottom = self.article.height.min(self.scroll + BODY_WINDOW);
        let split = self.article.split.clamp(self.scroll, bottom);
        [
            (self.scroll, 0, split - self.scroll),
            (
                split + self.article.omitted,
                split - self.scroll,
                bottom - split,
            ),
        ]
        .into_iter()
        .filter(|&(_, _, height)| height != 0)
    }

    pub(crate) fn update_marker(&self) -> Option<(u32, u32, u32)> {
        let marker = self.article.marker?;
        let top = marker.max(self.scroll);
        let bottom = (marker + 46)
            .min(self.article.height)
            .min(self.scroll + BODY_WINDOW);
        (top < bottom).then(|| (top - marker, top - self.scroll, bottom - top))
    }

    pub(crate) fn list_scroll(&mut self, down: bool) {
        // Native 0x480e60 indexes 14 * page + button, including a partial
        // last page. Page changes preserve the selected article and scroll.
        self.first = if down {
            (self.first + VISIBLE_ROWS).min(LAST_PAGE)
        } else {
            self.first.saturating_sub(VISIBLE_ROWS)
        };
    }

    fn scroll_limit(&self) -> u32 {
        self.body()
            .map_or(0, |(_, height)| height.saturating_sub(BODY_WINDOW))
    }

    pub(crate) fn thumb_y(&self) -> Option<u32> {
        let limit = self.scroll_limit();
        (limit > 0).then(|| TRACK_TOP + (self.scroll * THUMB_TRAVEL + limit / 2) / limit)
    }

    pub(crate) fn track_scroll(&mut self, y: i32) {
        let y = y
            .saturating_sub((TRACK_TOP + THUMB_HEIGHT / 2) as i32)
            .clamp(0, THUMB_TRAVEL as i32) as u32;
        self.scroll = (y * self.scroll_limit() + THUMB_TRAVEL / 2) / THUMB_TRAVEL;
    }

    pub(crate) fn body_scroll(&mut self, offset: u32) {
        self.scroll = offset.min(self.scroll_limit());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn article_scroll_matches_original_button_and_track_positions() {
        let mut book = Notebook::default();
        let mut vars = Variables::default();
        vars.set_byte(901, 2);
        book.select_row(&mut vars, 1).unwrap();
        assert_eq!(book.thumb_y(), Some(119));
        book.body_scroll(10);
        assert_eq!(book.thumb_y(), Some(158));
        book.track_scroll(400);
        assert_eq!(book.scroll, 66);
        book.track_scroll(i32::MAX);
        assert_eq!(book.scroll, 117);
        assert_eq!(book.thumb_y(), Some(576));
        book.track_scroll(i32::MIN);
        assert_eq!(book.scroll, 0);
        vars.set_byte(900, 2);
        book.select_row(&mut vars, 0).unwrap();
        book.body_scroll(100);
        assert_eq!(book.scroll, 0);
        assert_eq!(book.thumb_y(), None);
    }

    #[test]
    fn title_bank_pages_do_not_require_an_active_game_or_expose_unused_rows() {
        let mut book = Notebook::default();
        let mut vars = Variables::default();
        vars.set_byte(932, 2);
        vars.set_byte(928, 2);
        assert_eq!(vars.byte(899), 0);
        book.list_scroll(true);
        assert_eq!(book.first, 14);
        book.select_title(&mut vars, 20).unwrap();
        assert_eq!(book.selected, None);
        book.list_scroll(true);
        book.list_scroll(true);
        assert_eq!(book.first, 28);
        book.select_title(&mut vars, 6).unwrap();
        assert_eq!(book.selected, Some(34));
        assert_eq!(Notebook::status(&vars, 34), 1);
        assert_eq!(vars.byte(1052), 1);
        assert_eq!(vars.byte(1048), 0);
        book.body_scroll(560);
        book.select_title(&mut vars, 8).unwrap();
        assert_eq!(book.selected, Some(34));
        book.list_scroll(false);
        assert_eq!(book.first, 14);
        assert_eq!(book.scroll, 560);
        book.list_scroll(true);
        book.select_title(&mut vars, 7).unwrap();
        assert_eq!(book.selected, Some(35));
        assert_eq!(book.scroll, 0);
        assert_eq!(Notebook::status(&vars, 35), 1);
        assert_eq!(vars.byte(1048), 1);
    }

    #[test]
    fn all_article_rows_fit_their_source_and_read_only_the_selected_entry() {
        let mut book = Notebook::default();
        for (row, flag) in FLAGS.into_iter().enumerate() {
            let mut vars = Variables::default();
            vars.set_byte(flag, 2);
            vars.set_byte(flag + 1000, 2);
            book.select_row(&mut vars, row).unwrap();
            assert_eq!(book.selected, Some(row));
            assert_eq!(vars.byte(flag), 1);
            assert_eq!(vars.byte(flag + 1000), 2);
            assert_eq!(vars.byte(flag + 120), 0);
            let (source, height) = book.body().unwrap();
            assert!((1..=source).contains(&height));
            book.body_scroll(u32::MAX);
            let mut visible = 0;
            for (start, offset, count) in book.body_strips() {
                assert_eq!(visible, offset);
                assert!(start + count <= source);
                visible += count;
            }
            assert_eq!(visible, height.min(BODY_WINDOW));
        }
    }

    #[test]
    fn hidden_paragraphs_compact_before_cropping_and_scroll_across_the_seam() {
        for (row, gate, stage, before, after, total) in [
            (5, 985, 3, 221, 506, 911),
            (6, 986, 5, 1292, 1396, 1984),
            (8, 988, 5, 1210, 1344, 1983),
            (20, 1000, 2, 170, 352, 497),
        ] {
            let mut vars = Variables::default();
            vars.set_byte(FLAGS[row], 2);
            vars.set_byte(940 + row, stage);
            let mut book = Notebook::default();
            book.select_row(&mut vars, row).unwrap();
            let height = total - (after - before);
            assert_eq!(book.body(), Some((total, height)));
            book.body_scroll(before - 10);
            let visible = (height - book.scroll).min(BODY_WINDOW);
            let top = before - book.scroll;
            assert_eq!(
                book.body_strips().collect::<Vec<_>>(),
                [(book.scroll, 0, top), (after, top, visible - top)]
            );
            vars.set_byte(gate, 1);
            book.select_row(&mut vars, row).unwrap();
            assert_eq!(book.body(), Some((total, total)));
            assert_eq!(book.body_strips().count(), 1);
        }
    }

    #[test]
    fn reading_promise_once_reveals_the_last_anne_paragraph_and_clips_the_marker() {
        let mut book = Notebook::default();
        let mut vars = Variables::default();
        vars.set_byte(900, 1);
        vars.set_byte(940, 1);
        book.select_row(&mut vars, 0).unwrap();
        assert_eq!(book.body(), Some((991, 638)));
        book.select_row(&mut vars, 30).unwrap();
        assert_eq!(book.selected, Some(0));
        assert_eq!(vars.byte(940), 1);
        vars.set_byte(935, 2);
        book.select_row(&mut vars, 30).unwrap();
        assert_eq!((vars.byte(935), vars.byte(900), vars.byte(940)), (1, 3, 2));
        book.select_row(&mut vars, 0).unwrap();
        assert_eq!(book.body(), Some((991, 991)));
        assert_eq!(book.update_marker(), None);
        book.body_scroll(140);
        assert_eq!(book.update_marker(), Some((0, 514, 9)));
        book.select_row(&mut vars, 30).unwrap();
        assert_eq!(vars.byte(900), 1);
    }

    #[test]
    fn unavailable_middle_stage_stays_hidden_until_the_extra_evidence_is_found() {
        let mut book = Notebook::default();
        let mut vars = Variables::default();
        vars.set_byte(906, 2);
        vars.set_byte(946, 3);
        book.select_row(&mut vars, 6).unwrap();
        assert_eq!(book.body(), Some((1984, 1292)));
        book.body_scroll(u32::MAX);
        assert_eq!(book.update_marker(), None);
        vars.set_byte(986, 1);
        book.select_row(&mut vars, 6).unwrap();
        assert_eq!(book.body(), Some((1984, 1396)));
        book.body_scroll(u32::MAX);
        assert_eq!(book.update_marker(), Some((0, 435, 46)));
        vars.set_byte(946, 5);
        book.select_row(&mut vars, 6).unwrap();
        book.body_scroll(1400);
        assert_eq!(book.body_strips().collect::<Vec<_>>(), [(1400, 0, 523)]);
    }
}
