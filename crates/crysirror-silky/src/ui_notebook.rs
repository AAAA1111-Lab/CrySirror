use super::{FULL, INK, View, WHITE};
use crate::{
    play::Play,
    profile::Title,
    room::notebook::{BODY_WINDOW, FLAGS, Notebook, RECORDING_ROW, VISIBLE_ROWS},
};

fn article_button(row: u32, status: u8, selected: bool, hover: bool) -> [u32; 2] {
    let state = match status {
        0 => 3,
        _ => {
            let base = if matches!(status, 2 | 3) { 4 } else { 0 };
            base + if selected { 2 } else { u32::from(hover) }
        }
    };
    [row % 4 * 302, (row / 4 * 7 + state) * 30]
}

impl View {
    pub(super) fn notebook(&mut self, p: &Play, title: &Title) {
        if p.title_notebook.is_none() && p.room.is_none() {
            return;
        }
        let book = &p.notebook;
        let background = if book.selected == Some(35) {
            "silky/layer/ARCHIVE_BG01.AKB"
        } else {
            "silky/layer/ARCHIVE_BG.AKB"
        };
        self.pic(20, FULL, background);
        for area in &title.room_maps.notebook_controls {
            let id = area.id;
            let hover = book.hover == Some(id);
            if (id as usize) < VISIBLE_ROWS {
                let row = book.first + id as usize;
                if row >= FLAGS.len() {
                    continue;
                }
                let status = match &p.title_notebook {
                    // Only status 3 carries the update badge in title mode.
                    Some(vars) => match Notebook::status(vars, row) {
                        2 => 1,
                        other => other,
                    },
                    None => p.room.as_ref().map_or(0, |room| room.entry_status(row)),
                };
                let selected = book.selected == Some(row);
                self.atlas(
                    30 + id,
                    "ARCHIVE_P",
                    [1208, 1890],
                    area.rect,
                    article_button(row as u32, status, selected, hover),
                );
                continue;
            }
            let src = match id {
                0x300 | 0x301 => {
                    let disabled = if id == 0x300 {
                        book.first == 0
                    } else {
                        book.first + VISIBLE_ROWS >= FLAGS.len()
                    };
                    let state = if disabled { 3 } else { u32::from(hover) };
                    [(id - 0x300) * 302, 152 + state * 30]
                }
                0x100 | 0x101 => {
                    let max = book
                        .body()
                        .map_or(0, |(_, h)| h.saturating_sub(BODY_WINDOW));
                    let disabled = if id == 0x100 {
                        book.scroll == 0
                    } else {
                        book.scroll >= max
                    };
                    [
                        604 + (id - 0x100) * 49,
                        152 + 44 * if disabled { 3 } else { u32::from(hover) },
                    ]
                }
                0x200 => [312, 38 * u32::from(hover)],
                0x400 if book.selected == Some(RECORDING_ROW) => {
                    let state = if book.recording.is_some() && !hover {
                        2
                    } else {
                        u32::from(hover)
                    };
                    [0, 272 + state * 156]
                }
                0xf00..=0xf05 => {
                    let state = if id == 0xf05 {
                        2
                    } else if p.room_panel(id).is_none() {
                        3
                    } else {
                        u32::from(hover)
                    };
                    [(id - 0xf00) * 52, state * 38]
                }
                _ => continue,
            };
            self.atlas(100 + id, "ARCHIVE00_P", [1480, 920], area.rect, src);
        }
        if let Some(y) = book.thumb_y() {
            let state = u32::from(book.hover == Some(0x102));
            self.atlas(
                410,
                "ARCHIVE00_P",
                [1480, 920],
                [1211, y, 49, crate::room::notebook::THUMB_HEIGHT],
                [702, 152 + state * crate::room::notebook::THUMB_HEIGHT],
            );
        }
        if let Some(row) = book.selected
            && let Some((asset_height, _)) = book.body()
        {
            let index = row as u32;
            self.atlas(
                60,
                "ARCHIVE_T",
                [2200, 925],
                [492, 35, 707, 77],
                [707 * (index / 12), 77 * (index % 12)],
            );
            let asset = format!("ARCHIVE_W{:02}", index + 1);
            for (strip, (source, offset, height)) in book.body_strips().enumerate() {
                self.atlas(
                    61 + strip as u32,
                    &asset,
                    [808, asset_height],
                    [385, 130 + offset, 808, height],
                    [0, source],
                );
            }
            if let Some((source, offset, height)) = book.update_marker() {
                self.atlas(
                    63,
                    "ARCHIVE00_P",
                    [1480, 920],
                    [385, 130 + offset, 46, height],
                    [364, 76 + source],
                );
            }
        }
        self.atlas(
            70,
            "ARCHIVE00_P",
            [1480, 920],
            [560, 681, 640, 34],
            [382, 0],
        );
    }

    pub(super) fn notices(&mut self, p: &Play) {
        // In the native presenter the most recently presented line is at the top.
        for (i, notice) in p.room_notices.iter().rev().take(10).enumerate() {
            let id = 500 + 70 * i as u32;
            let y = 32 + 50 * i as u32;
            let width = 68 + 20 * notice.columns;
            let x = 1280 - width;
            // Group 44 uses the message atlas' notification cap and repeated body.
            self.atlas(id, "MESSAGE_P", [1480, 920], [x, y, 44, 48], [90, 680]);
            for j in 0..=notice.columns {
                self.atlas(
                    id + 1 + j,
                    "MESSAGE_P",
                    [1480, 920],
                    [x + 44 + j * 20, y, 24, 48],
                    [134, 680],
                );
            }
            let chars = notice.text.chars().count().min(notice.columns as usize) as u32;
            let tx = x + 44 + 20 * (notice.columns - chars);
            self.text(id + 64, [tx + 1, y + 15, width, 32], 20, INK, &notice.text);
            self.text(id + 65, [tx, y + 14, width, 32], 20, WHITE, &notice.text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::article_button;

    #[test]
    fn article_buttons_follow_four_columns_and_seven_states() {
        assert_eq!(article_button(1, 2, false, false), [302, 120]);
        assert_eq!(article_button(4, 1, false, true), [0, 240]);
        assert_eq!(article_button(30, 1, true, true), [604, 1530]);
        assert_eq!(article_button(34, 0, false, true), [604, 1770]);
        assert_eq!(article_button(35, 3, false, true), [906, 1830]);
    }
}
