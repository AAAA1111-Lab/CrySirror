use super::*;
impl Button {
    pub(super) fn help(self) -> &'static str {
        match self {
            Self::Save => "セーブ画面を表示します",
            Self::Load => "ロード画面を表示します",
            Self::QuickSave => "クイックセーブ",
            Self::QuickLoad => "クイックロード",
            Self::Voice => "音声を繰り返します",
            Self::Jump => "未読・場面の切替まで進めます",
            Self::Log => "メッセージ履歴",
            Self::Auto => "文章自動再生",
            Self::Read => "既読スキップ",
            Self::All => "全スキップ",
            Self::Settings => "環境設定",
            Self::Notebook => "捜査手帳",
            Self::Fold => "メニューの表示切替",
        }
    }
}
impl View {
    pub(super) fn settings(&mut self, p: &Play, title: &Title) {
        let sound = p.sound_tab;
        let s = &p.settings;
        let (bg, atlas, areas) = if sound {
            ("SOUND_BG", "SOUND_P", &title.sound_controls)
        } else {
            ("CONFIG_BG", "CONFIG_P", &title.system_controls)
        };
        self.pic(20, FULL, &format!("silky/layer/{bg}.AKB"));
        let size = [1480, 920];
        for (n, a) in areas.iter().enumerate() {
            let id = 100 + n as u32 * 3;
            let [x, y, w, h] = a.rect;
            let group = a.id >> 8;
            let i = (a.id & 255) as usize;
            if group == 15 {
                // Atlas order after reset is title, return, exit; AREA orders return before title.
                let src = [0, 52, 104, 156, 208, 260, 312, 416, 364, 468][i];
                let active = p.settings_footer_enabled(i);
                self.atlas(
                    id,
                    atlas,
                    size,
                    a.rect,
                    [
                        src,
                        if !active {
                            114
                        } else if (sound && i == 1) || (!sound && i == 0) {
                            38
                        } else {
                            0
                        },
                    ],
                );
                continue;
            }
            if sound {
                if group <= 3 && i == 0 || group == 4 || group == 7 {
                    let enabled = match group {
                        4 => s.audible[4 + i],
                        7 => s.stop_voice,
                        _ => s.audible[group as usize],
                    };
                    self.atlas(
                        id,
                        atlas,
                        size,
                        a.rect,
                        if group == 4 {
                            [159, if enabled { 152 } else { 242 }]
                        } else {
                            [105, if enabled { 152 } else { 290 }]
                        },
                    );
                } else if group <= 3 && i == 1 || group == 5 {
                    let vol = if group == 5 {
                        s.volume[4 + i]
                    } else {
                        s.volume[group as usize]
                    };
                    let knob = if group == 5 { [64, 152] } else { [0, 152] };
                    let margin = if group == 5 { 8 } else { 23 };
                    let bw = w - 2 * margin;
                    self.panel(id, [x + margin, y + h / 3, bw, h / 3], [47, 7, 27, 255]);
                    if vol > 0 {
                        self.panel(
                            id + 1,
                            [x + margin, y + h / 3, bw * u32::from(vol) / 100, h / 3],
                            [221, 59, 112, 255],
                        );
                    }
                    let kw = if group == 5 { 36 } else { 58 };
                    let kh = if group == 5 { 32 } else { 52 };
                    self.atlas(
                        id + 2,
                        atlas,
                        size,
                        [x + (w - kw) * u32::from(vol) / 100, y, kw, kh],
                        knob,
                    );
                    if group == 5 {
                        self.text(
                            400 + n as u32,
                            [x + 11, y.saturating_sub(33), 95, 34],
                            20,
                            WHITE,
                            &format!("{vol}%"),
                        );
                    } else {
                        self.text(
                            400 + n as u32,
                            [x + w - 89, y.saturating_sub(30), 85, 31],
                            20,
                            INK,
                            &format!("{vol}%"),
                        );
                    }
                }
                continue;
            }
            let enabled = match (group, i) {
                (0, 0) => Some(s.progressive),
                (1, 0) => Some(s.punctuation),
                (2, 0) => Some(s.read_only_skip),
                (3, 0) => Some(s.auto),
                (4, 0) => Some(s.continue_auto),
                (5, 0) => Some(s.continue_skip),
                (6, 0) => Some(s.choice_save),
                (7, 0) => Some(s.help),
                (8, 0) => Some(s.window_locked),
                (11, _) => Some(s.confirm[i]),
                (13, 0) => Some(s.stand_animation),
                (14, 0) => Some(s.cg_animation),
                _ => None,
            };
            if let Some(on) = enabled {
                self.atlas(id, atlas, size, a.rect, [744, if on { 151 } else { 241 }]);
                continue;
            }
            match group {
                0 | 2 | 3 => {
                    let value = match group {
                        0 => s.speed,
                        2 => s.skip_speed,
                        _ => s.auto_speed,
                    };
                    self.atlas(id, atlas, size, a.rect, [520, 30]);
                    if (group == 2 && !s.read_only_skip) || (group == 3 && !s.auto) {
                        continue;
                    }
                    self.atlas(
                        id + 1,
                        atlas,
                        size,
                        [x + (w - 38) * u32::from(value) / 100, y, 38, 36],
                        [828, 151],
                    );
                }
                9 => {
                    self.atlas(
                        id,
                        atlas,
                        size,
                        [x + (w - 30) * u32::from(s.window_color[i]) / 100, y, 30, 30],
                        [869, 151],
                    );
                }
                10 => {
                    self.atlas(
                        id,
                        atlas,
                        size,
                        a.rect,
                        [782, if s.effects == i as u8 { 231 } else { 151 }],
                    );
                }
                12 => {
                    let sx = [0, 248, 496, 0, 248, 496][i];
                    let sy = 152
                        + if i >= 3 { 152 } else { 0 }
                        + if s.right_click == i as u8 { 76 } else { 0 };
                    self.atlas(id, atlas, size, a.rect, [sx, sy]);
                }
                _ => {}
            }
        }
        if !sound {
            let color = s.window_color.map(|v| (u16::from(v) * 255 / 100) as u8);
            self.atlas(450, "BG004", [1280, 720], [66, 463, 468, 59], [495, 633]);
            self.panel(451, [66, 463, 468, 59], color);
            self.text(452, [155, 471, 370, 45], 26, WHITE, "メッセージサンプル");
        }
        if !p.note.is_empty() {
            self.text(480, [455, 681, 525, 37], 18, INK, &p.note);
        }
    }
    pub(super) fn bonus(&mut self, p: &Play, title: &Title) {
        self.pic(20, FULL, &title.background);
        for (i, a) in title.bonus_controls.iter().enumerate() {
            self.atlas(
                30 + i as u32,
                "TITLE_P",
                title.atlas_size,
                a.rect,
                [
                    [0, 110, 270, 433, 599, 702][i],
                    if matches!(a.id, 256 | 257 | 258 | 259 | 261)
                        || a.id == 260 && p.progress.byte(3006) != 0 { 248 } else { 434 },
                ],
            );
        }
        if !p.note.is_empty() { self.text(40, [30,600,1220,42], 20, WHITE, &p.note); }
    }
    pub(super) fn action_skip(&mut self, prompt: crate::play::ActionSkip) {
        use crate::play::ActionSkip;
        self.panel(2000, FULL, [0, 0, 0, 127]);
        match prompt {
            ActionSkip::Tutorial(hover) => {
                self.pic(2001, FULL, "silky/layer/MOVESKIP_TUTORIAL.AKB");
                self.atlas(2002, "OKBOTTON", [102, 176], [1028, 566, 102, 44],
                    [0, 44 * u32::from(hover)]);
            }
            ActionSkip::Confirm(hover) => self.confirmation(5, hover),
        }
    }
    pub(super) fn confirmation(&mut self, row: u32, hover: Option<bool>) {
        let asset = "DIALOG_P";
        let atlas = [1485, 920];
        self.atlas(2001, asset, atlas, [338, 115, 605, 276], [0, 0]);
        self.atlas(2002, asset, atlas, [450, 215, 380, 29], [878, 200]);
        self.atlas(2003, asset, atlas, [450, 244, 380, 51], [878, 229 + 51 * row]);
        for (id, yes, x, src) in [(2004, true, 494, 605), (2005, false, 694, 699)] {
            self.atlas(id, asset, atlas, [x, 295, 94, 51],
                [src, 200 + 51 * u32::from(hover == Some(yes))]);
        }
    }
    pub(super) fn viewer(&mut self, p: &Play, title: &Title) {
        let v = &p.viewer;
        self.pic(20, FULL, "silky/layer/BG004.AKB");
        if v.hidden {
            return;
        }
        let atlas = "VIEWER_P";
        let size = [2000, 920];
        for (id, r, src) in [
            (30, [245, 21, 243, 243], [467, 672]),
            (31, [1003, 131, 261, 487], [1712, 0]),
            (32, [834, 0, 444, 105], [710, 673]),
            (33, [670, 620, 316, 68], [0, 672]),
            (34, [245, 272, 157, 36], [710, 797]),
        ] {
            self.atlas(id, atlas, size, r, src);
        }
        self.atlas(
            35,
            "TAB_P",
            [896, 1344],
            [254, 30, 224, 224],
            [
                (v.suit as u32 % 4) * 224,
                (v.suit as u32 / 4 + 3 * u32::from(v.stance >= 3)) * 224,
            ],
        );
        for (n, a) in title.viewer_controls.iter().enumerate() {
            let id = 100 + n as u32 * 2;
            let [x, y, w, h] = a.rect;
            let i = a.id & 255;
            let group = a.id >> 8;
            match group {
                0 => {
                    self.atlas(
                        id,
                        atlas,
                        size,
                        a.rect,
                        if !v.permitted(i as usize) {
                            [0, 740]
                        } else {
                            [
                                112 * i,
                                336 * u32::from(v.stance >= 3)
                                    + 112 * u32::from(i as usize == v.suit),
                            ]
                        },
                    );
                }
                1 => {} // The native face bank is one 224-square atlas tile.
                2 => {
                    self.atlas(
                        id,
                        atlas,
                        size,
                        a.rect,
                        [1344 + 173 * u32::from(v.stance < 3), 0],
                    );
                }
                3 => {
                    let selected = v.pressed_action.or(v.action) == Some(v.scroll + i as usize);
                    self.text(
                        id + 1,
                        [x + 1, y, w, h],
                        19,
                        if selected { [255, 255, 0, 255] } else { WHITE },
                        &format!("アクション{:03}", v.scroll + i as usize + 1),
                    );
                }
                4 => {
                    self.atlas(
                        id,
                        atlas,
                        size,
                        [x + ((w - 54) as f32 * v.zoom).round() as u32, y, 54, 53],
                        [316, 672],
                    );
                }
                5 => {
                    self.atlas(id, atlas, size, a.rect, [1344, 548]);
                }
                6 => {
                    self.atlas(
                        id,
                        atlas,
                        size,
                        [x, y + (h - 54) * v.scroll as u32 / 162, w, 54],
                        [431, 672],
                    );
                }
                7 => {
                    self.atlas(id, atlas, size, a.rect, [1422, 548]);
                }
                8 => {
                    self.atlas(
                        id,
                        atlas,
                        size,
                        [368, y, 32, 30],
                        [1154, if v.blush { 771 } else { 672 }],
                    );
                }
                9 => {
                    self.atlas(
                        id,
                        atlas,
                        size,
                        a.rect,
                        [1186, if v.unlock { 800 } else { 672 }],
                    );
                }
                _ => {}
            }
        }
    }
}
