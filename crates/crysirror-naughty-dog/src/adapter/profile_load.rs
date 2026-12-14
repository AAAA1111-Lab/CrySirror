// SPDX-License-Identifier: MPL-2.0
//! Title Load is a separate service request (435B84 → 436E28 state 11),
//! not Continue (state 6). The console delegates its list to cellSaveData;
//! CrySirror has one typed checkpoint per client, not a PS3 save database.
use super::{ClientId, Game, HostServices, MenuCheckpoint, Mount, VfsPath};
use crate::{
    pad::{self, Pad},
    save::Progress,
};

pub(super) fn read(host: &mut dyn HostServices, client: ClientId, game: &Game) -> Option<Progress> {
    let path = VfsPath::new(Mount::Save, crate::save::PATH).ok()?;
    let bytes = host.read(client, &path).ok()?;
    let progress = Progress::from_bytes(&bytes).ok()?;
    MenuCheckpoint::from_save(game, &progress)?;
    Some(progress)
}

pub(super) struct Picker {
    /// A snapshot of the presented entry. Only a confirmed selection
    /// replaces the active profile; cancel must retain the old selection.
    entry: Option<(Progress, String)>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Input {
    Wait,
    Cancel,
    Select,
}

impl Picker {
    pub(super) fn open(host: &mut dyn HostServices, client: ClientId, game: &Game) -> Self {
        let entry = read(host, client, game).and_then(|save| {
            let (node, task) = save.task?;
            let tasks = &game.rt.inner.tasks;
            let (i, j) = tasks.find_in_node(node, task)?;
            let label = tasks.nodes[i].subnodes[j].name.clone();
            Some((save, label))
        });
        Self { entry }
    }

    pub(super) fn label(&self) -> Option<&str> {
        self.entry.as_ref().map(|(_, label)| label.as_str())
    }

    pub(super) fn input(&self, pad: Pad) -> Input {
        if pad.hit(pad::CIRCLE) {
            Input::Cancel
        } else if pad.hit(pad::CROSS | pad::START) {
            if self.entry.is_some() {
                Input::Select
            } else {
                Input::Cancel
            }
        } else {
            Input::Wait
        }
    }

    pub(super) fn selected(self) -> Option<Progress> {
        self.entry.map(|(save, _)| save)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_load_requires_a_second_edge_and_cancel_has_priority() {
        let press = |pressed| Pad {
            pressed,
            ..Pad::default()
        };
        let empty = Picker { entry: None };
        assert_eq!(empty.input(press(pad::CROSS)), Input::Cancel);
        let picker = Picker {
            entry: Some((Progress::default(), "test".into())),
        };
        assert_eq!(
            picker.input(Pad {
                held: pad::START,
                ..Pad::default()
            }),
            Input::Wait
        );
        assert_eq!(picker.input(press(pad::CIRCLE | pad::CROSS)), Input::Cancel);
        assert_eq!(picker.input(press(pad::CROSS)), Input::Select);
        assert_eq!(picker.input(press(pad::START)), Input::Select);
    }
}
