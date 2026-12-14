//! CMusicMode. Eight visible rows address a fixed 24-track table. A track
//! preview never calls LIB13, so it cannot create an earned story grant.
use super::*;
use crate::profile::Area;

#[derive(Clone, Copy, Default, serde::Serialize)]
pub(crate) struct Music {
    pub(crate) first: u8,
    pub(crate) playing: Option<u8>,
    pub(crate) hover: Option<u32>,
    pub(crate) confirmation: Option<Option<bool>>,
    #[serde(skip)]
    pointer: Option<[i32; 2]>,
    drag: Option<u32>,
    volume_changed: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Track(Option<u8>),
    Leave(u32),
    Release,
}

// OMAKE.V19 orders CG, Scene and Music just like TITLE2. Each AREA omits
// its own tab. Only an actual switch may enqueue a new collection load.
pub(super) fn shortcut(screen: Screen, id: u32) -> Option<u32> {
    let current = match screen {
        Screen::Gallery => 0xa00,
        Screen::RecallMenu => 0xa01,
        Screen::Music => 0xa02,
        _ => return None,
    };
    (matches!(id, 0xa00..=0xa02) && id != current).then(|| 256 + (id - 0xa00))
}

// Scene and Music share two shortcuts to the left of the selectable rows.
// Keep keyboard focus while the host repeats the same pointer coordinates.
pub(super) fn focus(
    controls: &[Area],
    pointer: &mut Option<[i32; 2]>,
    previous: Option<u32>,
    input: InputFrame,
    columns: u32,
) -> Option<u32> {
    let pos = [input.pointer_x, input.pointer_y];
    let pressed = input.buttons_pressed;
    let click = pressed & buttons::MOUSE_LEFT != 0;
    let hit = if click || *pointer != Some(pos) {
        *pointer = Some(pos);
        controls
            .iter()
            .find(|a| a.hit(pos[0], pos[1]))
            .map(|a| a.id)
    } else {
        previous
    };
    if click || pressed & (buttons::UP | buttons::DOWN | buttons::LEFT | buttons::RIGHT) == 0 {
        return hit;
    }
    let tab = |id| (0xa00..=0xa02).contains(&id);
    let first = controls.iter().map(|a| a.id).filter(|&id| tab(id)).min();
    let last = controls.iter().map(|a| a.id).filter(|&id| tab(id)).max();
    let next = match hit {
        Some(id) if tab(id) => {
            if pressed & buttons::RIGHT != 0 {
                Some(0)
            } else if pressed & buttons::UP != 0 {
                first
            } else if pressed & buttons::DOWN != 0 {
                last
            } else {
                hit
            }
        }
        Some(row @ 0..=7) => {
            if pressed & buttons::LEFT != 0 {
                if row % columns == 0 {
                    first
                } else {
                    Some(row - 1)
                }
            } else if pressed & buttons::RIGHT != 0 && row % columns + 1 < columns && row < 7 {
                Some(row + 1)
            } else if pressed & buttons::UP != 0 {
                Some(row.saturating_sub(columns))
            } else if pressed & buttons::DOWN != 0 {
                Some(if row + columns <= 7 {
                    row + columns
                } else {
                    0x300
                })
            } else {
                hit
            }
        }
        Some(0x300) if pressed & buttons::UP != 0 => Some(7),
        _ if pressed & buttons::LEFT != 0 => first,
        _ => Some(0),
    };
    next.filter(|&id| controls.iter().any(|a| a.id == id))
        .or(hit)
}

impl Music {
    fn input(
        &mut self,
        controls: &[Area],
        settings: &mut Settings,
        grants: &Progress,
        input: InputFrame,
    ) -> Option<Command> {
        let (x, y) = (input.pointer_x, input.pointer_y);
        let pressed = input.buttons_pressed;
        let click = pressed & buttons::MOUSE_LEFT != 0;
        let back = pressed & (buttons::MOUSE_RIGHT | buttons::ESCAPE) != 0;
        if self.confirmation.is_some() {
            let answer = match (x, y) {
                (494..=587, 295..=345) => Some(true),
                (694..=787, 295..=345) => Some(false),
                _ => None,
            };
            self.confirmation = Some(answer);
            if back || click && answer.is_some() {
                self.confirmation = None;
                return (!back && answer == Some(true)).then_some(Command::Release);
            }
            return None;
        }
        if back {
            return Some(Command::Leave(0x300));
        }
        let hit = focus(controls, &mut self.pointer, self.hover, input, 1);
        if input.buttons_down & buttons::MOUSE_LEFT == 0 {
            self.drag = None;
        }
        if click {
            self.drag = match hit {
                Some(0x102) => hit,
                Some(0x200) if settings.audible[1] => hit,
                _ => None,
            };
        }
        self.hover = self.drag.or(hit);
        match self.drag {
            Some(0x102) => {
                self.first = ((y.saturating_sub(151).clamp(0, 446) * 16 + 223) / 446) as u8;
                return None;
            }
            Some(0x200) => {
                let volume = ((x.saturating_sub(817).clamp(0, 183) * 100 + 91) / 183) as u8;
                self.volume_changed |= settings.volume[1] != volume;
                settings.volume[1] = volume;
                return None;
            }
            _ => {}
        }
        if pressed & buttons::WHEEL_UP != 0 || click && hit == Some(0x100) {
            self.first = self.first.saturating_sub(1);
        } else if pressed & buttons::WHEEL_DOWN != 0 || click && hit == Some(0x101) {
            self.first = (self.first + 1).min(16);
        } else if click || pressed & (buttons::ENTER | buttons::SPACE) != 0 {
            match hit? {
                row @ 0..=7 => {
                    let track = self.first + row as u8 + 1;
                    if grants.music_unlocked(track) {
                        return Some(Command::Track(
                            (self.playing != Some(track)).then_some(track),
                        ));
                    }
                }
                id @ (0x300 | 0xa00 | 0xa01) => return Some(Command::Leave(id)),
                0x400 if click => self.confirmation = Some(None),
                _ => {}
            }
        }
        None
    }
}

impl Play {
    pub(super) fn open_collection(
        &mut self,
        title: &Title,
        host: &mut dyn HostServices,
        client: ClientId,
        pool: &TaskPool,
        destination: u32,
        now: u64,
    ) -> Result<()> {
        if destination == 256 {
            let storage = host.storage(client)?;
            let mut story_images = Vec::new();
            for (i, page) in title.opening.pages.iter().enumerate() {
                if (self.is_read(i)
                    || self.history.contains(&i)
                    || self.slots.contains(&Slot::At(i)))
                    && let Some(image) = title
                        .gallery
                        .images
                        .iter()
                        .position(|path| path == &page.scene.background)
                {
                    story_images.push(image);
                }
            }
            self.io = Some(pool.spawn(move |cancel| {
                cancel.check()?;
                let mut seen = crate::gallery::Seen::load(storage.as_ref())?;
                for image in story_images {
                    seen.mark(image);
                }
                Ok(Completion::GalleryOpened(seen))
            })?);
        } else if destination == 257 {
            let storage = host.storage(client)?;
            let flags = title.recall_flag_ids;
            self.io = Some(pool.spawn(move |cancel| {
                cancel.check()?;
                Ok(Completion::RecallMenu(crate::dynamic_cg::Menu::load(
                    storage.as_ref(),
                    &flags,
                )?))
            })?);
        } else if destination == 258 {
            self.sound.bgm(host, client, None)?;
            self.music = Default::default();
            self.goto(Screen::Music, now);
        } else {
            anyhow::bail!("unexpected collection shortcut");
        }
        Ok(())
    }

    pub(super) fn leave_music(
        &mut self,
        title: &Title,
        host: &mut dyn HostServices,
        client: ClientId,
        pool: &TaskPool,
        destination: u32,
        now: u64,
    ) -> Result<()> {
        self.music = Default::default();
        self.sound.bgm(host, client, None)?;
        self.goto(Screen::Bonus, now);
        if destination == 0x300 {
            return Ok(());
        }
        let tab = shortcut(Screen::Music, destination).context("unexpected music menu exit")?;
        self.open_collection(title, host, client, pool, tab, now)
    }

    pub(super) fn music_input(
        &mut self,
        title: &Title,
        host: &mut dyn HostServices,
        client: ClientId,
        pool: &TaskPool,
        input: InputFrame,
        now: u64,
    ) -> Result<()> {
        if self.music.playing.is_some() && !self.sound.music_busy(host, client)? {
            self.sound.bgm(host, client, None)?;
            self.music.playing = None;
            self.dirty = true;
        }
        let before = self.music;
        let volume = self.settings.volume[1];
        let command = self.music.input(
            &title.music_controls,
            &mut self.settings,
            &self.progress,
            input,
        );
        self.dirty |= self.music.hover != before.hover
            || self.music.first != before.first
            || self.music.confirmation != before.confirmation
            || self.settings.volume[1] != volume;
        match command {
            Some(Command::Track(track)) => {
                self.sound.bgm(host, client, track)?;
                self.music.playing = track;
                self.dirty = true;
            }
            Some(Command::Leave(destination)) if self.music.volume_changed => {
                self.store_then(host, client, pool, Completion::MusicExit(destination))?;
            }
            Some(Command::Leave(destination)) => {
                self.leave_music(title, host, client, pool, destination, now)?;
            }
            Some(Command::Release) => {
                self.persist_progress(host, client, pool, vec![Fact::ReleaseMusic])?;
            }
            None => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn click(x: i32, y: i32) -> InputFrame {
        InputFrame {
            pointer_x: x,
            pointer_y: y,
            buttons_pressed: buttons::MOUSE_LEFT,
            ..Default::default()
        }
    }

    #[test]
    fn collection_destinations_are_page_specific() {
        for (page, current) in [
            (Screen::Gallery, 0xa00),
            (Screen::RecallMenu, 0xa01),
            (Screen::Music, 0xa02),
        ] {
            for id in 0xa00..=0xa02 {
                assert_eq!(
                    shortcut(page, id),
                    (id != current).then_some(256 + id - 0xa00)
                );
            }
            for id in [0, 7, 256, 768, 1024, 0xa03, u32::MAX] {
                assert_eq!(shortcut(page, id), None);
            }
        }
        assert_eq!(shortcut(Screen::Recall, 0xa00), None);
    }

    #[test]
    fn collection_scene_focus_tracks_the_native_gap_and_yields_to_clicks() {
        let areas = [
            Area {
                id: 0,
                rect: [324, 160, 262, 150],
            },
            Area {
                id: 0xa00,
                rect: [38, 121, 210, 164],
            },
            Area {
                id: 0xa02,
                rect: [38, 479, 210, 164],
            },
        ];
        let mut pointer = None;
        let mut hover = None;
        let mut step = |x, y, button| {
            hover = focus(
                &areas,
                &mut pointer,
                hover,
                InputFrame {
                    pointer_x: x,
                    pointer_y: y,
                    buttons_pressed: button,
                    ..Default::default()
                },
                3,
            );
            hover
        };
        assert_eq!(step(330, 210, buttons::LEFT), Some(0xa00));
        assert_eq!(step(330, 210, buttons::DOWN), Some(0xa02));
        assert_eq!(step(330, 210, 0), Some(0xa02));
        assert_eq!(step(330, 210, buttons::MOUSE_LEFT), Some(0));
        assert_eq!(step(100, 330, 0), None);
        assert_eq!(step(38, 479, 0), Some(0xa02));
        assert_eq!(step(248, 479, 0), None);
    }

    #[test]
    fn collection_music_key_activation_uses_the_selected_tab_without_unlocking_tracks() {
        let areas = [
            Area {
                id: 0,
                rect: [291, 114, 768, 64],
            },
            Area {
                id: 0xa00,
                rect: [38, 121, 210, 164],
            },
            Area {
                id: 0xa01,
                rect: [8, 300, 210, 164],
            },
        ];
        let mut music = Music::default();
        let mut settings = Settings::default();
        let progress = Progress::default();
        let mut key = |button| {
            music.input(
                &areas,
                &mut settings,
                &progress,
                InputFrame {
                    pointer_x: 300,
                    pointer_y: 130,
                    buttons_pressed: button,
                    ..Default::default()
                },
            )
        };
        assert_eq!(key(buttons::ENTER), None);
        assert_eq!(key(buttons::LEFT), None);
        assert_eq!(key(0), None);
        assert_eq!(key(buttons::ENTER), Some(Command::Leave(0xa00)));
        assert_eq!(key(buttons::DOWN), None);
        assert_eq!(key(buttons::SPACE), Some(Command::Leave(0xa01)));
        assert_eq!(key(buttons::RIGHT), None);
        assert_eq!(key(buttons::ENTER), None);
        assert!(!progress.music_unlocked(1));
    }

    #[test]
    fn rows_use_actual_unlocks_and_stop_or_switch_tracks() {
        let mut music = Music::default();
        let mut settings = Settings::default();
        let mut grants = Progress::default();
        let areas = [
            Area {
                id: 0,
                rect: [291, 114, 768, 64],
            },
            Area {
                id: 1,
                rect: [291, 178, 768, 64],
            },
            Area {
                id: 7,
                rect: [291, 562, 768, 64],
            },
            Area {
                id: 0x102,
                rect: [1063, 120, 49, 509],
            },
        ];
        assert_eq!(
            music.input(&areas, &mut settings, &grants, click(300, 130)),
            None
        );
        grants.accept(grants.opening_music(1).unwrap());
        assert_eq!(
            music.input(&areas, &mut settings, &grants, click(300, 130)),
            Some(Command::Track(Some(1)))
        );
        music.playing = Some(1);
        assert_eq!(
            music.input(&areas, &mut settings, &grants, click(300, 130)),
            Some(Command::Track(None))
        );
        assert_eq!(
            music.input(&areas, &mut settings, &grants, click(300, 180)),
            None
        );
        music.input(&areas, &mut settings, &grants, click(1070, 628));
        assert_eq!(music.first, 16);
        assert_eq!(
            music.input(&areas, &mut settings, &grants, click(300, 590)),
            None
        );
        grants.accept(Fact::Grant(3074, 1));
        assert_eq!(
            music.input(&areas, &mut settings, &grants, click(300, 590)),
            Some(Command::Track(Some(24)))
        );
        assert!(!grants.music_unlocked(22));
    }

    #[test]
    fn explicit_music_release_requires_confirmation_and_preserves_earned_flags() {
        let areas = [Area {
            id: 0x400,
            rect: [1203, 9, 71, 64],
        }];
        let mut music = Music::default();
        let mut settings = Settings::default();
        let mut grants = Progress::default();
        for exit in [
            click(740, 311),
            InputFrame {
                buttons_pressed: buttons::ESCAPE,
                ..Default::default()
            },
        ] {
            assert_eq!(
                music.input(&areas, &mut settings, &grants, click(1220, 13)),
                None
            );
            assert_eq!(music.input(&areas, &mut settings, &grants, exit), None);
            assert!(music.confirmation.is_none());
            assert!(!grants.music_unlocked(24));
        }
        music.input(&areas, &mut settings, &grants, click(1220, 13));
        assert_eq!(
            music.input(&areas, &mut settings, &grants, click(520, 310)),
            Some(Command::Release)
        );
        grants.accept(Fact::ReleaseMusic);
        assert!((1..=24).all(|track| grants.music_unlocked(track)));
        assert_eq!(
            [3007, 3071, 3072, 3074].map(|flag| grants.byte(flag)),
            [0, 1, 0, 0]
        );
        assert_eq!(grants.opening_music(13), Some(Fact::Grant(3063, 1)));
    }

    #[test]
    fn music_scroll_and_volume_are_bounded_during_drag() {
        let mut music = Music::default();
        let mut settings = Settings::default();
        let grants = Progress::default();
        let areas = [Area {
            id: 0x200,
            rect: [796, 637, 226, 40],
        }];
        for _ in 0..30 {
            music.input(
                &areas,
                &mut settings,
                &grants,
                InputFrame {
                    buttons_pressed: buttons::WHEEL_DOWN,
                    ..Default::default()
                },
            );
        }
        assert_eq!(music.first, 16);
        music.input(&areas, &mut settings, &grants, click(817, 660));
        assert_eq!(settings.volume[1], 0);
        music.input(
            &areas,
            &mut settings,
            &grants,
            InputFrame {
                pointer_x: 1100,
                buttons_down: buttons::MOUSE_LEFT,
                ..Default::default()
            },
        );
        assert_eq!(settings.volume[1], 100);
        settings.audible[1] = false;
        music.input(&areas, &mut settings, &grants, click(817, 660));
        assert_eq!(settings.volume[1], 100);
    }
}
