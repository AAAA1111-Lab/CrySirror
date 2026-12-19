use super::*;

const SHEET: [u32; 2] = [1180, 920];

fn source(track: u8, state: u32) -> [u32; 2] {
    let index = u32::from(track - 1);
    [768 * (index % 2), 64 * ((index / 2) * 4 + state)]
}

impl View {
    pub(super) fn music(&mut self, play: &Play) {
        let music = play.music;
        self.pic(20, FULL, "silky/layer/MUSIC_BG.AKB");
        let state = |id: u32, enabled: bool| {
            if !enabled {
                3
            } else {
                u32::from(music.hover == Some(id))
            }
        };
        for row in 0..8 {
            let track = music.first + row as u8 + 1;
            let status = if music.playing == Some(track) {
                2
            } else {
                state(row, play.progress.music_unlocked(track))
            };
            self.atlas(
                30 + row,
                "MUSICLIST_P",
                [1536, 3072],
                [291, 114 + 64 * row, 768, 64],
                source(track, status),
            );
        }
        let sheet = "MUSIC_P";
        self.atlas(40, sheet, SHEET, [1074, 116, 28, 516], [1118, 0]);
        self.atlas(
            41,
            sheet,
            SHEET,
            [1063, 76, 49, 44],
            [679, 44 * state(0x100, music.first != 0)],
        );
        self.atlas(
            42,
            sheet,
            SHEET,
            [1063, 629, 49, 44],
            [728, 44 * state(0x101, music.first != 16)],
        );
        self.atlas(
            43,
            sheet,
            SHEET,
            [1063, 120 + 446 * u32::from(music.first) / 16, 49, 63],
            [630, 63 * state(0x102, true)],
        );
        self.atlas(
            44,
            sheet,
            SHEET,
            [38, 121, 210, 164],
            [0, 164 * state(0xa00, true)],
        );
        self.atlas(
            45,
            sheet,
            SHEET,
            [8, 300, 210, 164],
            [210, 164 * state(0xa01, true)],
        );
        self.atlas(46, sheet, SHEET, [38, 479, 210, 164], [420, 328]);
        self.atlas(
            47,
            sheet,
            SHEET,
            [1191, 651, 78, 57],
            [820, 60 + 57 * state(0x300, true)],
        );
        self.atlas(
            48,
            sheet,
            SHEET,
            [1203, 9, 71, 64],
            [1047, 64 * state(0x400, true)],
        );
        self.atlas(49, sheet, SHEET, [664, 690, 513, 30], [0, 656]);
        self.atlas(50, sheet, SHEET, [736, 642, 270, 30], [777, 0]);
        if play.settings.audible[1] {
            let offset = (183 * u32::from(play.settings.volume[1]) + 50) / 100;
            self.atlas(51, sheet, SHEET, [736, 642, 81 + offset, 30], [777, 30]);
            self.atlas(
                52,
                sheet,
                SHEET,
                [796 + offset, 637, 43, 40],
                [777, 60 + 40 * state(0x200, true)],
            );
        }
        if let Some(hover) = music.confirmation {
            self.panel(2000, FULL, [0, 0, 0, 127]);
            self.confirmation(2, hover);
        }
        if !play.note.is_empty() {
            self.text(53, [664, 690, 513, 30], 16, WHITE, &play.note);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twenty_four_music_rows_have_separate_locked_hover_and_playing_cells() {
        let mut cells = std::collections::BTreeSet::new();
        for track in 1..=24 {
            for state in 0..4 {
                let [x, y] = source(track, state);
                assert!(x + 768 <= 1536 && y + 64 <= 3072);
                assert!(cells.insert((x, y)));
            }
        }
        assert_eq!(source(24, 3), [768, 3008]);
    }
}
