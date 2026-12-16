// SPDX-License-Identifier: MPL-2.0
//! Original state-10 transaction, behind an explicit save-selector service.
//! This module does not select, create or overwrite a profile on its own.
//! The single-document desktop legacy New Game path has not opted in.

use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Difficulty {
    VeryEasy,
    Easy,
    Normal,
    Hard,
    Crushing,
}

/// The selected menu action, not a save destination. Chapter indices are
/// already admitted by the chapter page; original 41AAE8 bounds that value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Seed {
    NewGame {
        difficulty: Difficulty,
        keep_bonus: bool,
    },
    Chapter {
        difficulty: Difficulty,
        index: u16,
    },
}

impl Seed {
    /// Resolves an admitted difficulty button. The caller owns visibility
    /// and the earlier authored keep-bonus prompt, not this transaction.
    pub fn from_difficulty_button(name: &str, keep_bonus: bool) -> Option<Self> {
        let difficulty = match name {
            "BUTTON_NEWGAME_ULTRAEASY" => Difficulty::VeryEasy,
            "BUTTON_NEWGAME_EASY" => Difficulty::Easy,
            "BUTTON_NEWGAME_NORMAL" => Difficulty::Normal,
            "BUTTON_NEWGAME_HARD" => Difficulty::Hard,
            "BUTTON_NEWGAME_ULTRAHARD" => Difficulty::Crushing,
            _ => return None,
        };
        Some(Self::NewGame {
            difficulty,
            keep_bonus,
        })
    }

    /// 436E28 state 10 -> 8C9EDC(reason=1, selector=12, flags=0,...).
    /// The final value is the chapter seed for option 3, not a save slot.
    pub fn service_arguments(self) -> (u8, u8, u8, u8, i32) {
        match self {
            Self::NewGame {
                keep_bonus: false, ..
            } => (1, 12, 0, 1, -1),
            Self::NewGame {
                keep_bonus: true, ..
            } => (1, 12, 0, 2, -1),
            Self::Chapter { index, .. } => (1, 12, 0, 3, i32::from(index)),
        }
    }

    fn without_save_prompt(self) -> u32 {
        match self {
            Self::NewGame { .. } => 0x66bc_b9ce,
            Self::Chapter { .. } => 0x66da_c6c4,
        }
    }
}

/// Opaque identity of one selector request. Its allocation is retained
/// by any late callback, so address reuse cannot match a replacement.
#[derive(Clone, Debug)]
pub struct Ticket(Arc<()>);

#[derive(Clone, Debug)]
pub struct Request {
    ticket: Ticket,
    seed: Seed,
}

impl Request {
    pub fn ticket(&self) -> &Ticket {
        &self.ticket
    }
    pub fn seed(&self) -> Seed {
        self.seed
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SaveSlot(i32);

impl SaveSlot {
    /// The worker has published a selected destination. A negative
    /// sentinel (including "no destination") cannot produce a receipt.
    pub fn published(raw: i32) -> Option<Self> {
        (raw >= 0).then_some(Self(raw))
    }
    pub fn id(self) -> i32 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Worker {
    /// 8CA29C reports busy both while queued and while the worker runs.
    Busy,
    /// Only the currently registered service may report successful commit
    /// and publication. Never synthesize this from a highlighted row.
    Saved(SaveSlot),
    Cancelled,
    Failed,
    /// 8C9EDC returned false before a worker was admitted (state 12,
    /// not the worker's "start without saving?" dialogue).
    Refused,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DialogAnswer {
    Yes,
    No,
}

#[derive(Debug, Eq, PartialEq)]
pub enum Outcome {
    Ignored,
    Waiting,
    WithoutSavePrompt {
        key: u32,
    },
    Closed,
    /// One-shot receipt for leaving state 10. `slot: None` is an
    /// explicit unsaved start; neither autosave path may infer a slot.
    Start {
        seed: Seed,
        slot: Option<SaveSlot>,
    },
}

#[derive(Clone, Copy)]
enum Phase {
    Service,
    UnsavedDialog,
}

#[derive(Default)]
pub struct Selection {
    active: Option<(Request, Phase)>,
}

impl Selection {
    /// Opens one explicit request. Replacing a page/profile invalidates
    /// the previous token even if the button and desired slot match.
    pub fn open(&mut self, seed: Seed) -> Request {
        let req = Request {
            ticket: Ticket(Arc::new(())),
            seed,
        };
        self.active = Some((req.clone(), Phase::Service));
        req
    }

    pub fn retire(&mut self) {
        self.active = None;
    }

    pub fn receive(&mut self, ticket: &Ticket, status: Worker) -> Outcome {
        let Some((req, phase @ Phase::Service)) = self.active.as_mut() else {
            return Outcome::Ignored;
        };
        if !Arc::ptr_eq(&req.ticket.0, &ticket.0) {
            return Outcome::Ignored;
        }
        match status {
            Worker::Busy => Outcome::Waiting,
            Worker::Saved(slot) => {
                let seed = req.seed;
                self.retire();
                Outcome::Start {
                    seed,
                    slot: Some(slot),
                }
            }
            Worker::Cancelled | Worker::Failed => {
                *phase = Phase::UnsavedDialog;
                Outcome::WithoutSavePrompt {
                    key: req.seed.without_save_prompt(),
                }
            }
            Worker::Refused => {
                self.retire();
                Outcome::Closed
            }
        }
    }

    pub fn answer(&mut self, ticket: &Ticket, answer: DialogAnswer) -> Outcome {
        let Some((req, Phase::UnsavedDialog)) = self.active.as_ref() else {
            return Outcome::Ignored;
        };
        if !Arc::ptr_eq(&req.ticket.0, &ticket.0) {
            return Outcome::Ignored;
        }
        let seed = req.seed;
        self.retire();
        match answer {
            DialogAnswer::Yes => Outcome::Start { seed, slot: None },
            DialogAnswer::No => Outcome::Closed,
        }
    }
}
