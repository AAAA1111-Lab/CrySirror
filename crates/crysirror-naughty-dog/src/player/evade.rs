// SPDX-License-Identifier: MPL-2.0
//! BCAS20097 ordinary grounded evade; shared across ordinary player rigs.
//! The special ledge and cover actions are owned by their own controllers.
use super::{Animator, Frame, StateTable, sid};

pub(super) const ORDINARY_SPEED: f32 = 4.0; // 5B1380, +544 clear

const IDLE_ENTRY: u32 = sid("idle^evade");
const RUN_ENTRY: u32 = sid("run^evade");
const EVADE: u32 = sid("evade");
const IDLE_EXIT: u32 = sid("evade^idle");
const RUN_EXIT: u32 = sid("evade^run");

pub(super) fn owned_state(s: u32) -> bool {
    matches!(s, IDLE_ENTRY | RUN_ENTRY | EVADE | IDLE_EXIT | RUN_EXIT)
}

fn entry(speed: f32) -> u32 {
    // 5B0E70/74 reads the pre-action velocity, not the current stick.
    if speed > 0.5 { RUN_ENTRY } else { IDLE_ENTRY }
}

pub(super) struct Action;

impl Action {
    pub(super) fn start(anim: &mut Animator, yaw: &mut f32, table: &StateTable, f: &Frame) -> Option<Self> {
        if !f.ground_evade_allowed || !f.grounded || f.death.is_some()
            || f.cover.is_some() || f.top_ledge_drop.is_some()
            || ![IDLE_ENTRY, RUN_ENTRY, EVADE, IDLE_EXIT, RUN_EXIT].iter().all(|&s| table.get(s).is_some())
        {
            return None;
        }
        // 5B0E84–5B0FC0 chooses the sampled move direction, with
        // actor facing as the zero-input fallback, and binds it to
        // the animation reference before dispatch. 4FD72C fade is .20.
        if let Some(h) = f.heading { *yaw = h; }
        anim.machine.force(entry(f.ground_speed), 0.2);
        Some(Self)
    }

    pub(super) fn tick(&mut self, anim: &mut Animator, table: &StateTable, f: &Frame) -> Option<bool> {
        let state = anim.machine.state;
        if !f.ground_evade_allowed || !f.grounded || f.death.is_some() || !owned_state(state) {
            return None;
        }
        if state == EVADE {
            // 5B19D8 waits for the entry action receipt, then uses
            // positive sampled input instead of the entry's speed.
            // The authored AUTO is the entry's ordinary handoff.
            anim.machine.request(table, if f.heading.is_some() { RUN_EXIT } else { IDLE_EXIT });
        } else if state == RUN_EXIT && f.heading.is_none() {
            anim.machine.request(table, sid("idle"));
        }
        // Roll's authored exit pose carries its own independent step.
        Some(matches!(state, IDLE_ENTRY | RUN_ENTRY | EVADE))
    }
}

#[test]
fn original_entry_checks_actual_velocity_at_half_metre_per_second() {
    for (speed, s) in [
        (0., IDLE_ENTRY), (0.25, IDLE_ENTRY), (0.49, IDLE_ENTRY), (0.5, IDLE_ENTRY),
        (0.501, RUN_ENTRY), (1., RUN_ENTRY), (2.85, RUN_ENTRY)
    ] {
        assert_eq!(entry(speed), s);
    }
}
