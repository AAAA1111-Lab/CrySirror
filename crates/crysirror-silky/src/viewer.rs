use super::story::Scene;
const SUITS: [&str; 12] = [
    "00", "01", "02", "03", "10", "11", "20", "21", "30", "31", "40", "41",
];
pub const ACTIONS: usize = 180;
pub struct Viewer {
    pub suit: usize,
    pub stance: u8,
    pub face: u8,
    pub blush: bool,
    pub action: Option<usize>,
    pub(super) pressed_action: Option<usize>,
    pub scroll: usize,
    pub zoom: f32,
    pub hidden: bool,
    pub unlock: bool,
    seen_suits: u16,
    pub revision: u64,
    pub scene: Scene,
}
impl Default for Viewer {
    fn default() -> Self {
        let mut v = Self {
            suit: 0,
            stance: 0,
            face: 0,
            blush: false,
            action: None,
            pressed_action: None,
            scroll: 0,
            zoom: 0.28,
            hidden: false,
            unlock: false,
            seen_suits: 1,
            revision: 0,
            scene: Scene::default(),
        };
        v.refresh();
        v
    }
}
impl Viewer {
    /// The viewer immediately releases the two held turns and held pose
    /// in each 46-timeline action group when selecting the next row.
    pub fn stops_before_switch(index: usize) -> bool {
        index < 184 && matches!(index % 46, 0 | 1 | 10)
    }
    pub fn permitted(&self, index: usize) -> bool {
        index < SUITS.len() && (self.unlock || self.seen_suits & (1 << index) != 0)
    }
    pub fn mark_seen(&mut self, path: &str) {
        let name = path.rsplit('/').next().unwrap_or(path);
        if let Some(suit) = name
            .strip_prefix("TA")
            .or_else(|| name.strip_prefix("TB"))
            .and_then(|s| s.split_once("_H"))
            .map(|pair| pair.0)
            && let Some(index) = SUITS.iter().position(|code| *code == suit)
        {
            self.seen_suits |= 1 << index;
        }
    }
    pub fn layers(&self) -> [usize; 2] {
        let secondary = self.face >= 8;
        [
            usize::from(self.stance % 3) + if secondary { 9 } else { 10 },
            usize::from(self.blush) + if secondary { 7 } else { 8 },
        ]
    }
    pub fn model_origin_y(&self) -> f32 {
        // The player scales about a moving vertical pivot before applying the
        // front/side view offset. Both native coordinate writes truncate.
        let offset = self.zoom * if self.stance < 3 { 150. } else { 180. };
        self.scene.model_origin_y() + offset.trunc()
    }
    pub fn refresh(&mut self) {
        let side = if self.stance < 3 { "A" } else { "B" };
        let bank = if self.face < 8 { "0007" } else { "0813" };
        self.scene.portrait = Some(format!(
            "silky/data/T{side}{}_H{bank}.PSB",
            SUITS[self.suit]
        ));
        self.scene.scale = 32 + (68. * self.zoom) as u8;
        self.scene.face = Some(usize::from(if self.face < 8 {
            self.face
        } else {
            self.face - 7
        }));
        self.scene.overlays = self.layers().map(Some);
        self.scene.pose = self.action.map(|a| {
            (0..184)
                .filter(|i| ![29, 75, 121, 167].contains(i))
                .nth(a)
                .unwrap()
        });
    }
    pub fn operate(&mut self, id: u32, position: u16) -> bool {
        let i = (id & 255) as usize;
        match id >> 8 {
            0 if i < 12 && self.permitted(i) => {
                self.suit = i;
                self.action = None
            }
            1 if i < 14 => self.face = i as u8,
            2 => {
                self.stance = (self.stance + 1) % 6;
                self.action = None
            }
            3 if i < 18 => {
                // The list highlights this row immediately. The same row starts
                // playing on mouse-up, even when the pointer has left the list.
                self.pressed_action = Some(self.scroll + i);
                return false;
            }
            4 => self.zoom = f32::from(position.min(256)) / 256.,
            5 => return true,
            6 => self.scroll = (usize::from(position.min(100)) * (ACTIONS - 18) + 50) / 100,
            7 => self.hidden = true,
            8 => self.blush = !self.blush,
            9 => self.unlock = true,
            _ => return false,
        };
        self.refresh();
        false
    }

    pub(super) fn release_action(&mut self) -> bool {
        let Some(action) = self.pressed_action.take() else { return false };
        self.action = Some(action);
        self.revision = self.revision.wrapping_add(1);
        self.refresh();
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pressing_an_action_row_does_not_start_the_timeline() {
        let mut viewer = Viewer::default();
        viewer.operate(0x307, 0);
        assert_eq!(viewer.scene.pose, None);
        assert_eq!(viewer.revision, 0);
        assert_eq!(viewer.pressed_action, Some(7));
        assert!(viewer.release_action());
        assert_eq!(viewer.scene.pose, Some(7));
        assert_eq!(viewer.revision, 1);
        assert!(!viewer.release_action());

        // Pressing a different row keeps the old motion running. Releasing
        // needs no hit test, and selecting the same row again restarts it.
        viewer.operate(0x301, 0);
        assert_eq!(viewer.scene.pose, Some(7));
        assert_eq!(viewer.pressed_action, Some(1));
        viewer.release_action();
        viewer.operate(0x301, 0);
        viewer.release_action();
        assert_eq!(viewer.scene.pose, Some(1));
        assert_eq!(viewer.revision, 3);
    }

    #[test]
    fn zoom_uses_native_integer_scale_and_separate_side_offset() {
        let mut v = Viewer::default();
        for (slider, scale, front, side) in [(0,32,454.,454.),(128,66,682.,697.),(256,100,910.,940.)] {
            v.stance = 0;
            v.operate(0x400, slider);
            assert_eq!(v.scene.scale, scale);
            assert_eq!(v.model_origin_y(), front);
            v.stance = 3;
            assert_eq!(v.model_origin_y(), side);
        }
    }
    #[test]
    fn bank_and_action_boundaries() {
        let mut v = Viewer::default();
        assert!(!v.permitted(2));
        v.mark_seen("silky/data/TB02_H0813.PSB");
        assert!(v.permitted(2));
        assert!(!v.permitted(12));
        v.operate(0x108, 0);
        assert!(v.scene.portrait.as_ref().unwrap().ends_with("0813.PSB"));
        assert_eq!(v.scene.face, Some(1));
        v.operate(0x600, 100);
        v.operate(0x311, 0);
        v.release_action();
        assert_eq!(v.scene.pose, Some(183));
    }
}

#[cfg(test)]
mod portrait_matrix;
