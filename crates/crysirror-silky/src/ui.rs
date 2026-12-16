use super::{
    play::{Forward, Play, Screen},
    profile::Title,
    put,
    slots::Slot,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
type Rect = [u32; 4];
const FULL: Rect = [0, 0, 1280, 720];
const WHITE: [u8; 4] = [255; 4];
const INK: [u8; 4] = [91, 31, 64, 255];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    Save,
    Load,
    QuickSave,
    QuickLoad,
    Voice,
    Jump,
    Log,
    Auto,
    Read,
    All,
    Settings,
    Notebook,
    Fold,
}
const BUTTONS: [Button; 13] = [
    Button::Save,
    Button::Load,
    Button::QuickSave,
    Button::QuickLoad,
    Button::Voice,
    Button::Jump,
    Button::Log,
    Button::Auto,
    Button::Read,
    Button::All,
    Button::Settings,
    Button::Notebook,
    Button::Fold,
];
pub fn button_at(x: i32, y: i32, collapsed: bool) -> Option<Button> {
    let dx = x.checked_sub(591)?;
    if !(682..718).contains(&y) || dx < 0 || dx % 48 >= 44 {
        return None;
    }
    BUTTONS
        .get((dx / 48) as usize)
        .copied()
        .filter(|b| !collapsed || *b == Button::Fold)
}
impl Button {
    pub fn enabled(self, p: &Play, title: &Title) -> bool {
        if p.screen == Screen::Investigation {
            return match self {
                Self::Save | Self::Settings | Self::Auto | Self::All | Self::Fold => true,
                Self::Load => p.has_save(),
                Self::Log => p.log_len() > 0,
                Self::Voice => p.room.as_ref().and_then(|r|r.page.as_ref()).is_some_and(|p|p.voice.is_some()),
                Self::Read => p.room.as_ref().is_some_and(|r|r.current_line_read()),
                Self::Notebook => p.room.as_ref().is_some_and(|r|r.notebook_acquired()),
                _ => false,
            };
        }
        if p.screen == Screen::Recall {
            return match self {
                Self::Auto | Self::All | Self::Fold => true,
                Self::Voice => p.recall_pages.get(p.recall_at).is_some_and(|page| page.voice.is_some()),
                _ => false,
            };
        }
        match self {
            Self::Load => p.has_save(),
            Self::QuickLoad => !p.quick.is_empty(),
            Self::Voice => title.opening.pages[p.page].voice.is_some(),
            Self::Read | Self::Jump => p.is_read(p.page),
            Self::Notebook => false, // Not yet acquired during the reviewed opening.
            _ => true,
        }
    }
    fn active(self, p: &Play) -> bool {
        match self {
            Self::Voice => p.voice_repeat,
            Self::Auto => p.forward == Forward::Auto,
            Self::Read => p.forward == Forward::Read,
            Self::All => p.forward == Forward::All,
            Self::Fold => p.collapsed,
            _ => false,
        }
    }
}
pub const LOG_ROWS: usize = 5;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hotspot_tint_blends_in_the_stored_background_space() {
        let mut view = View(BTreeMap::new());
        view.room_highlight([3, 5, 9, 11], "mask");
        assert_eq!(view.0[&21]["layer"]["blend"], json!({"stored_byte":{"mode":"alpha_over255"}}));
    }
    #[test]
    fn toolbar_hits_visible_cells_and_preserves_gaps() {
        for (i, &button) in BUTTONS.iter().enumerate() {
            let x = 591 + 48 * i as i32;
            assert_eq!(button_at(x, 682, false), Some(button));
            assert_eq!(button_at(x + 44, 700, false), None);
            assert_eq!(button_at(x, 718, false), None);
            assert_eq!(
                button_at(x, 682, true),
                (button == Button::Fold).then_some(button)
            );
        }
    }
}
pub fn hide_message_at(x: i32, y: i32) -> bool {
    (1227..1260).contains(&x) && (560..593).contains(&y)
}

struct View(BTreeMap<u32, Value>);
impl View {
    fn layer(&mut self, id: u32, r: Rect, paint: Value, uv: Option<[f32; 4]>) -> &mut Value {
        self.0.entry(id).or_insert_with(|| put(id, r, paint, uv))
    }
    fn pic(&mut self, id: u32, r: Rect, asset: &str) {
        self.layer(id, r, json!({"kind":"image","asset":asset}), None);
    }
    fn room_highlight(&mut self, r: Rect, asset: &str) {
        let op = self.layer(21, r, json!({"kind":"image","asset":asset}), None);
        op["layer"]["blend"] = json!({"stored_byte":{"mode":"alpha_over255"}});
    }
    fn atlas(
        &mut self,
        id: u32,
        asset: &str,
        size: [u32; 2],
        r: Rect,
        src: [u32; 2],
    ) -> &mut Value {
        let [x, y] = src;
        let [_, _, w, h] = r;
        self.layer(
            id,
            r,
            json!({"kind":"image","asset":format!("silky/layer/{asset}.AKB")}),
            Some([
                x as f32 / size[0] as f32,
                y as f32 / size[1] as f32,
                (x + w) as f32 / size[0] as f32,
                (y + h) as f32 / size[1] as f32,
            ]),
        )
    }
    fn text(&mut self, id: u32, r: Rect, size: u32, color: [u8; 4], s: &str) {
        self.layer(
            id,
            r,
            json!({"kind":"text","font":"default","size":size,"color":color,"text":s}),
            None,
        );
    }
    fn panel(&mut self, id: u32, r: Rect, c: [u8; 4]) {
        self.layer(id, r, json!({"kind":"solid","color":c}), None);
    }
    fn slots(&mut self, p: &Play, title: &Title) {
        let save = p.screen == Screen::Save;
        self.pic(
            20,
            FULL,
            if save {
                "silky/layer/SAVE_BG.AKB"
            } else {
                "silky/layer/LOAD_BG.AKB"
            },
        );
        for (i, s) in p.slots.iter().enumerate() {
            let x = 6 + (i as u32 % 2) * 568;
            let y = 149 + (i as u32 / 2) * 130;
            let id = 30 + i as u32 * 4;
            self.atlas(
                id,
                "SAVE_LOAD_P",
                [1700, 1300],
                [x, y, 566, 129],
                [if *s == Slot::Empty { 1132 } else { 0 }, 0],
            );
            self.text(
                id + 1,
                [x + 429, y + 4, 122, 38],
                24,
                INK,
                &format!("{:03}", i + 1),
            );
            match *s {
                Slot::At(n) => {
                    self.pic(
                        id + 2,
                        [x + 18, y + 8, 192, 108],
                        &title.opening.pages[n].scene.background,
                    );
                    self.text(
                        id + 3,
                        [x + 221, y + 45, 331, 76],
                        18,
                        INK,
                        &title.opening.pages[n].text,
                    );
                }
                Slot::Room(label) => self.text(id + 3, [x + 221, y + 45, 331, 76], 18, INK, &format!("調査　{:03}", label)),
                Slot::Unsupported => {
                    self.text(id + 3, [x + 221, y + 45, 331, 76], 18, INK, "対応範囲外")
                }
                Slot::Empty => {}
            }
        }
        self.atlas(65, "CONFIG_P", [1480, 920], [1067, 679, 52, 38], [416, 0]);
        self.text(
            66,
            [27, 678, 990, 40],
            18,
            INK,
            if p.note.is_empty() {
                "001–008　右クリック / Esc で戻る"
            } else {
                &p.note
            },
        );
        if p.confirm.is_some() {
            self.panel(70, FULL, [20, 12, 20, 160]);
            self.panel(
                71,
                [397, 206, 485, if save { 255 } else { 180 }],
                [87, 30, 57, 255],
            );
            self.text(
                72,
                [456, 254, 420, 50],
                24,
                WHITE,
                if save {
                    "セーブしますか？"
                } else {
                    "ロードしますか？"
                },
            );
            for (id, x, label) in [(73, 495, "YES"), (75, 680, "NO")] {
                let top = if save { 366 } else { 292 };
                self.panel(id, [x, top, 105, 69], [152, 49, 92, 255]);
                self.text(id + 1, [x + 22, top + 14, 80, 46], 22, WHITE, label);
            }
        }
    }
}
pub fn slot_at(x: i32, y: i32) -> Option<usize> {
    if !(6..1140).contains(&x) || !(149..668).contains(&y) {
        return None;
    }
    let dx = x - 6;
    let dy = y - 149;
    (dx % 568 < 566 && dy % 130 < 129).then_some((dy / 130 * 2 + dx / 568) as usize)
}
const RECALL_CHOICE: Rect = [300, 202, 680, 80];
pub(crate) fn recall_choice_hit(x: i32, y: i32) -> bool {
    let [left, top, width, height] = RECALL_CHOICE.map(|n| n as i32);
    (left..left + width).contains(&x) && (top..top + height).contains(&y)
}

pub fn draw(p: &Play, title: &Title) -> BTreeMap<u32, Value> {
    let mut v = View(BTreeMap::new());
    if p.screen == Screen::Investigation {
        v.notices(p);
    }
    let opening = &title.opening;
    let room_page = p.room.as_ref().filter(|_|p.screen==Screen::Investigation).and_then(|r|r.page.as_ref());
    match if room_page.is_some() { Screen::Story } else {p.screen} {
        Screen::Title | Screen::ExitPrompt => {}
        Screen::Card(i) => v.pic(20, FULL, &opening.cards[i]),
        Screen::Story | Screen::Recall => {
            let page = if let Some(page)=room_page {page} else if p.screen == Screen::Recall { &p.recall_pages[p.recall_at] } else { &opening.pages[p.page] };
            v.pic(20, FULL, &page.scene.background);
            if p.message_hidden || p.recall_ramp.as_ref().is_some_and(|r| r.to == 255) {
                return v.0;
            }
            let [r, g, b, alpha] = p.settings.window_color;
            let base =
                &mut v.atlas(21, "MESSAGE_P", [1480, 920], [0, 505, 1280, 215], [0, 0])["layer"];
            base["opacity"] = json!(u16::from(alpha) * 255 / 100);
            if r != 0 || g != 0 || b != 0 {
                base["filter"] =
                    json!({"add":[f32::from(r)/100.,f32::from(g)/100.,f32::from(b)/100.]});
            }
            v.atlas(22, "MESSAGE_P", [1480, 920], [0, 505, 1280, 215], [0, 220])["layer"]["opacity"] =
                json!(u16::from(alpha) * 46 / 100);
            if let Some(name) = &page.speaker {
                v.text(23, [279, 531, 700, 38], 24, WHITE, name);
            }
            let shown = page.text.chars().take(p.visible).collect::<String>();
            v.text(24, [280, 576, 940, 110], 28, WHITE, &shown);
            if p.screen == Screen::Recall && let Some(option) = p.recall_choice() {
                v.atlas(60, "MESSAGE_P", [1480, 920], RECALL_CHOICE,
                    [0, if p.choice_hovered { 520 } else { 440 }]);
                let w = (28 * option.chars().count() as u32).min(RECALL_CHOICE[2]);
                v.text(61, [640 - w / 2, 225, w + 8, 40], 28, WHITE, option);
            }
            v.atlas(
                38,
                "MESSAGE_P",
                [1480, 920],
                [1227, 560, 33, 33],
                [682, 584],
            );
            for (index, button) in BUTTONS.into_iter().enumerate() {
                if p.collapsed && button != Button::Fold {
                    continue;
                }
                let index = index as u32;
                v.atlas(
                    25 + index,
                    "MESSAGE_P",
                    [1480, 920],
                    [591 + 48 * index, 682, 44, 36],
                    [
                        682 + 44 * index,
                        if !button.enabled(p, title) {
                            548
                        } else if button.active(p) {
                            512
                        } else if p.hover == Some(button) {
                            476
                        } else {
                            440
                        },
                    ],
                );
            }
            if p.settings.help
                && let Some(b) = p.hover
            {
                v.text(41, [8, 679, 555, 35], 18, WHITE, b.help());
            }
            if !p.note.is_empty() {
                v.text(39, [275, 680, 305, 37], 18, WHITE, &p.note);
            }
        }
        Screen::Settings => v.settings(p, title),
        Screen::Bonus => v.bonus(p, title),
        Screen::RecallMenu => {
            v.pic(20, FULL, "silky/layer/SCENEMODE_BG.AKB");
            if let Some(menu) = &p.recall_menu {
                for area in &menu.controls {
                    let i = area.id as usize;
                    if area.id == 768 {
                        v.atlas(55, "SCENEMODE_P", [1280,920], area.rect,
                            [630, 600 + 57 * u32::from(menu.hover == Some(area.id))]);
                        continue;
                    }
                    let Some(&unlocked) = menu.unlocked.get(i) else { continue };
                    let [x,y,w,h] = area.rect;
                    v.atlas(30+area.id*2, "SCENEMODE_P", [1280,920], [x,y,w,h],
                        [630,if !unlocked {450} else if menu.hover==Some(area.id) {150} else {0}]);
                    if unlocked {
                        v.atlas(31+area.id*2, "SCENE_THUMB", [768,432], [x+3,y+3,256,144],
                            [(area.id%3)*256,(area.id/3)*144]);
                    }
                }
            }
            if !p.note.is_empty() { v.text(60,[280,630,900,45],20,WHITE,&p.note); }
        }
        Screen::Gallery => v.gallery(p, title),
        Screen::Viewer => v.viewer(p, title),
        Screen::Notebook => v.notebook(p, title),
        Screen::Save | Screen::Load => {
            v.slots(p, title);
            if p.screen == Screen::Load && p.confirm.is_none() && !p.quick.is_empty() {
                v.panel(67, [860, 677, 190, 39], INK);
                v.text(68, [872, 680, 175, 36], 20, WHITE, "クイック一覧");
            }
        }
        Screen::QuickList | Screen::Backlog => {
            let log = p.screen == Screen::Backlog;
            let background = p.room.as_ref().map_or(&opening.pages[p.page].scene.background, |room| &room.scene.background);
            v.pic(20, FULL, background);
            v.panel(21, FULL, [42, 19, 43, 232]);
            v.text(
                22,
                [65, 28, 1000, 48],
                30,
                WHITE,
                if log {
                    "メッセージ履歴"
                } else {
                    "クイックロード"
                },
            );
            let start = p.log_end.saturating_sub(LOG_ROWS);
            let rows = if log { p.log_end - start } else { p.quick.len() };
            for row in 0..rows {
                let h = if log { 114 } else { 56 };
                let y = 84 + h * row as u32;
                let id = 30 + row as u32 * 2;
                v.panel(id, [65, y, 1140, h - 4], [84, 47, 75, 255]);
                let text = if log {
                    let Some((speaker, text, voice)) = p.log_line(title, start + row) else {continue};
                    format!("{}　{}{}", speaker, if voice.is_some() { "♪　" } else { "" }, text)
                } else {
                    let line = &opening.pages[p.quick[row]];
                    format!("Q.{:02}　{}", row + 1, line.text.lines().next().unwrap_or(""))
                };
                v.text(
                    id + 1,
                    [78, y + 4, if log { 982 } else { 1110 }, h - 8],
                    22,
                    WHITE,
                    &text,
                );
                if log {
                    v.text(
                        170 + row as u32,
                        [1085, y + 30, 110, 35],
                        18,
                        WHITE,
                        "ジャンプ",
                    );
                }
            }
            if log {
                v.text(
                    62,
                    [70, 667, 860, 44],
                    20,
                    WHITE,
                    "▲ 前へ　　 ▼ 次へ　　 ♪ 行をクリックして音声再生",
                );
            }
            v.panel(63, [1030, 666, 175, 47], INK);
            v.text(64, [1070, 672, 140, 38], 22, WHITE, "戻る");
        }
        Screen::Investigation => {
            let Some(room)=p.room.as_ref() else {return v.0;};
            v.pic(20, FULL, &room.scene.background);
            if let Some((background, tween)) = room.surface_tween() {
                if let Some((_, path)) = &p.room_rule {
                    let op = v.layer(21, FULL, json!({"kind":"image","asset":background}), None);
                    op["layer"]["filter"] = json!({"mask":{"asset":path,"channel":"red","scale":-1.0,"offset":tween.offset()}});
                    op["layer"]["blend"] = json!({"stored_byte":{"mode":"alpha_over255"}});
                }
                return v.0;
            }
            if let Some(color) = room.cover_color() {
                let op = v.layer(85, FULL, json!({"kind":"solid","color":color}), None);
                op["layer"]["blend"] = json!({"stored_byte":{"mode":"alpha_over255"}});
                return v.0;
            }
            if !matches!(room.wait, crate::room::Wait::Action(_) | crate::room::Wait::Hotspot { .. }) {
                if room.wait == crate::room::Wait::NotebookHint {
                    v.atlas(36, "MESSAGE_P", [1480,920], [591 + 48*11,682,44,36],
                        [682 + 44*11, if p.notebook_hint_step % 2 == 0 {512} else {440}]);
                }
                return v.0;
            }
            let atlas = [1600, 1200];
            if let crate::room::Wait::Action(enabled)=&room.wait {
                v.atlas(22, "MOVE_P", atlas, [985, 61, 295, 68], [1268, 786]);
                for area in &title.room_maps.actions {
                    if enabled.get(area.id as usize)==Some(&true) {
                        let hovered=room.hover==Some(area.id as i32+1);
                        v.atlas(41+area.id,"MOVE_P",atlas,area.rect,[380*area.id,152+134*u32::from(hovered)]);
                    }
                }
            } else if matches!(room.wait,crate::room::Wait::Hotspot{..}) {
                if let Some(h)=&p.room_highlight {v.room_highlight(h.rect,&h.path);}
                v.atlas(22, "MOVE_P", atlas, [860, 29, 419, 100], [1143, 654]);
                if let Some(area)=title.room_maps.hotspot_controls.iter().find(|a|a.id==256){
                    v.atlas(41,"MOVE_P",atlas,area.rect,[1143,854+57*u32::from(room.hover==Some(100))]);
                }
            }
            v.atlas(23, "MOVE_P", atlas, [0, 687, 545, 30], [548, 30]);
            v.atlas(24, "MOVE_P", atlas, [602, 687, 513, 30], [548, 0]);
            for i in 0..8 {
                v.atlas(
                    30 + i,
                    "MOVE_P",
                    atlas,
                    [40 + 60 * i, 679, 52, 38],
                    [80 + 52 * i, if p.room_panel(0xf00 + i).is_some() { 0 } else { 114 }],
                );
            }
            if !p.note.is_empty() {
                v.text(40, [657, 688, 610, 30], 17, WHITE, &p.note);
            }
        }
    }
    if p.screen == Screen::Story && p.message_offset != 0 {
        for (&id, l) in &mut v.0 {
            if id > 20 {
                let y = l["layer"]["rect"][1].as_i64().unwrap_or(0);
                l["layer"]["rect"][1] = json!(y + i64::from(p.message_offset));
            }
        }
    }
    if let Some(action) = p.system_action {
        use super::play::SystemAction;
        v.panel(2000, [420, 270, 440, 150], INK);
        if action == SystemAction::EndRecall {
            let opt = if p.remember_recall_exit { "☑ 次回は確認しない" } else { "□ 次回は確認しない" };
            v.text(2003, [650,390,195,28], 16, WHITE, opt);
        }
        v.text(
            2001,
            [470, 287, 370, 42],
            24,
            WHITE,
            match action {
                SystemAction::EndRecall => "回想選択に戻りますか？",
                SystemAction::ReleaseGallery => "すべてのCGを解放しますか？",
                SystemAction::Title => "タイトルへ戻りますか？",
                SystemAction::Exit => "ゲームを終了しますか？",
                SystemAction::Jump(_) | SystemAction::JumpRoom(_) => "このメッセージに戻りますか？",
            },
        );
        v.text(
            2002,
            [485, 350, 300, 44],
            23,
            WHITE,
            "　はい　　　　　いいえ",
        );
    }
    v.0
}
#[path = "ui_controls.rs"]
mod controls;
#[path = "ui_gallery.rs"]
mod gallery;
#[path = "ui_notebook.rs"]
mod notebook;
