//! Kimaten investigation notebook. The scenario owns acquisition and read flags.
use super::Room;
use anyhow::{Result, ensure};

// Display order in the native notebook at 0x535eb0. The last fourteen flag
// numbers do not follow the order of the article images.
const FLAGS: [usize; 36] = [
    900, 901, 902, 903, 904, 905, 906, 907, 908, 909, 910, 911, 912, 913, 914, 915, 916, 917, 918,
    919, 920, 921, 922, 924, 925, 929, 926, 936, 930, 927, 935, 934, 931, 933, 932, 928,
];
// Native AKB height and initially visible body height at the first acquisition.
const INITIAL_ARTICLES: [(u32, u32); 6] = [
    (991, 276),
    (705, 640),
    (549, 549),
    (705, 482),
    (548, 220),
    (911, 221),
];
pub(crate) const VISIBLE_ROWS: usize = 14;
pub(crate) const BODY_WINDOW: u32 = 523;
pub(crate) const TRACK_TOP: u32 = 119;
pub(crate) const THUMB_HEIGHT: u32 = 51;
const THUMB_TRAVEL: u32 = 508 - THUMB_HEIGHT;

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
        FLAGS.get(row).map_or(0, |&flag| self.vm.vars.byte(flag))
    }
}

impl Notebook {
    pub(crate) fn select(&mut self, room: &mut Room, visible_row: usize) -> Result<()> {
        if !room.notebook_acquired() || visible_row >= VISIBLE_ROWS {
            return Ok(());
        }
        let row = self.first + visible_row;
        if room.entry_status(row) == 0 {
            return Ok(());
        }
        ensure!(
            row < INITIAL_ARTICLES.len(),
            "unreviewed unlocked notebook article {}",
            row + 1
        );
        // Later chapters can splice additional paragraphs into these six articles.
        ensure!(
            room.vm.vars.byte(940 + row) == 0 && (row != 5 || room.vm.vars.byte(985) == 0),
            "unreviewed expanded notebook article {}",
            row + 1
        );
        if self.selected != Some(row) {
            self.scroll = 0;
        }
        self.selected = Some(row);
        room.vm.vars.set_byte(FLAGS[row], 1);
        Ok(())
    }

    pub(crate) fn body(&self) -> Option<(u32, u32)> {
        INITIAL_ARTICLES.get(self.selected?).copied()
    }

    pub(crate) fn list_scroll(&mut self, down: bool) {
        self.first = if down {
            (self.first + 1).min(FLAGS.len() - VISIBLE_ROWS)
        } else {
            self.first.saturating_sub(1)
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
        let mut book = Notebook {
            selected: Some(1),
            ..Default::default()
        };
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
        book.selected = Some(0);
        book.body_scroll(100);
        assert_eq!(book.scroll, 0);
        assert_eq!(book.thumb_y(), None);
    }
}
