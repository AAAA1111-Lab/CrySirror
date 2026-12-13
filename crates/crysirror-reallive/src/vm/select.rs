// SPDX-License-Identifier: MPL-2.0
// Adopted from siglus_rs 256c398 crates/reallive/src/select.rs (MPL-2.0).
//! Button-object selections (`select_objbtn`, `select_btnobj*`). The
//! window/button selections of `select`/`select_s` are the adapter's shared
//! UI widgets; these work on the VM's own button objects, whose layers the
//! adapter projects.

use anyhow::Result;

use crate::vm::machine::{LongOp, Machine};
use crate::vm::rect::Rect;
use crate::vm::sys_state::{Button, InputEvent, Key, Sys};

// Child-object selection and tests adapted from siglus_rs 265ea55c (MPL-2.0).
use crate::vm::graphics::ObjectRef;
use crate::vm::object::ObjectData;

/// `select_objbtn(group)`: waits for a click on a button object.
#[derive(Debug)]
pub struct ObjectButtonSelect {
    group: i32,
    cancelable: bool,
    hovered: Option<(ObjectRef, i32)>,
    pressed: bool,
}

impl ObjectButtonSelect {
    pub fn new(group: i32, cancelable: bool) -> Self {
        Self {
            group,
            cancelable,
            hovered: None,
            pressed: false,
        }
    }
}

/// Button objects of a group, topmost first: (object reference, button number, bounds).
fn group_buttons(sys: &mut Sys, group: i32) -> Vec<(ObjectRef, i32, Rect)> {
    let now = sys.now();
    let gfx = &sys.gfx;
    let screen = gfx.screen_rect();
    let text_size = gfx.text_size();
    let mut out = Vec::new();
    for (slot, object) in gfx.fg.iter().enumerate() {
        let Some(object) = object else { continue };
        if !object.params.visible {
            continue;
        }
        let now = gfx.paused_animations.get(&slot).copied().unwrap_or(now);
        let reference = ObjectRef::fg(slot as i32);
        let b = &object.params.button;
        if b.is_button != 0 && b.group == group {
            let bounds = object.bounds(now, &text_size, (0, 0));
            out.push((reference, b.number, bounds));
        }
        if let Some(ObjectData::Parent(children)) = &object.data {
            for (index, child) in children.iter().enumerate() {
                let Some(child) = child else { continue };
                let b = &child.params.button;
                if child.params.visible && b.is_button != 0 && b.group == group {
                    let bounds = child.child_button_bounds(now, &text_size, screen, &object.params);
                    let reference = ObjectRef {
                        child: Some(index as i32),
                        ..reference
                    };
                    out.push((reference, b.number, bounds));
                }
            }
        }
    }
    out.sort_by_key(|&(reference, ..)| {
        let p = &gfx.fg[reference.buf as usize]
            .as_ref()
            .expect("present")
            .params;
        // The renderer sorts parent slots and draws each parent's children in slot order.
        std::cmp::Reverse((
            p.z_order,
            p.z_layer,
            p.z_depth,
            reference.buf,
            reference.child,
        ))
    });
    out
}

fn hit_button(sys: &mut Sys, group: i32) -> Option<(ObjectRef, i32)> {
    let (x, y) = sys.input.mouse;
    group_buttons(sys, group)
        .into_iter()
        .find(|(_, _, bounds)| bounds.contains(x, y))
        .map(|(reference, number, _)| (reference, number))
}

fn set_button_state(sys: &mut Sys, reference: ObjectRef, state: i32) {
    // A script may remove a hovered object between polls.
    if sys.gfx.object(reference).is_some()
        && let Ok(object) = sys.gfx.object_mut(reference)
    {
        object.params.button.state = state;
    }
}

/// `select_btnobjstart`..`select_btnobjend`: a button-object selection
/// the script polls (`select_btnobjnow_hit`, `select_btnobjnow_decide`)
/// instead of waiting for it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PolledButtons {
    pub group: i32,
    hovered: Option<(ObjectRef, i32)>,
    /// The button held down, and whether with the right button.
    pushed: Option<(ObjectRef, i32, bool)>,
    /// A click on a button not yet collected by `now_decide`, and whether
    /// it was a right click.
    decided: Option<(i32, bool)>,
    /// `select_btnobjstart_with_right_click`: right clicks work buttons too.
    pub right_click: bool,
}

impl PolledButtons {
    pub fn new(group: i32) -> Self {
        Self {
            group,
            ..Self::default()
        }
    }

    /// Per frame: hover highlighting and clicks.
    pub fn update(&mut self, sys: &mut Sys) {
        let hit = hit_button(sys, self.group);
        if hit != self.hovered {
            if let Some((slot, _)) = self.hovered {
                set_button_state(sys, slot, 0);
            }
            if let Some((slot, _)) = hit {
                sys.play_se(0);
                set_button_state(sys, slot, 1);
            }
            self.hovered = hit;
        }
        let Some((slot, number)) = hit else {
            self.pushed = None;
            return;
        };
        if self
            .pushed
            .is_some_and(|(object, n, _)| (object, n) != (slot, number))
        {
            self.pushed = None;
        }
        let mut rest = Vec::new();
        for event in std::mem::take(&mut sys.input.events) {
            let right = match event {
                InputEvent::Press(Button::Left) | InputEvent::Release(Button::Left) => false,
                InputEvent::Press(Button::Right) | InputEvent::Release(Button::Right)
                    if self.right_click =>
                {
                    true
                }
                other => {
                    rest.push(other);
                    continue;
                }
            };
            if matches!(event, InputEvent::Press(_)) {
                set_button_state(sys, slot, 2);
                self.pushed = Some((slot, number, right));
            } else if self.decided.is_none() {
                set_button_state(sys, slot, 1);
                sys.play_se(1);
                self.pushed = None;
                self.decided = Some((number, right));
            }
        }
        sys.input.events = rest;
    }

    pub fn hovered(&self) -> i32 {
        self.hovered.map_or(-1, |(_, number)| number)
    }

    /// The button held down (`None`: either mouse button, else only the
    /// left or right one), or -1.
    pub fn pushed(&self, right: Option<bool>) -> i32 {
        match self.pushed {
            Some((_, number, r)) if right.is_none_or(|want| want == r) => number,
            _ => -1,
        }
    }

    /// Collects a click (`None`: with either button), or -1.
    pub fn take_decided(&mut self, right: Option<bool>) -> i32 {
        match self.decided {
            Some((number, r)) if right.is_none_or(|want| want == r) => {
                self.decided = None;
                number
            }
            _ => -1,
        }
    }

    /// Returns the highlighted button to normal.
    pub fn finish(&mut self, sys: &mut Sys) {
        if let Some((slot, _)) = self.hovered.take() {
            set_button_state(sys, slot, 0);
        }
    }
}

impl ObjectButtonSelect {
    fn update(&mut self, sys: &mut Sys) -> Option<i32> {
        let hit = hit_button(sys, self.group);
        if hit != self.hovered {
            if let Some((slot, _)) = self.hovered {
                set_button_state(sys, slot, 0);
            }
            if let Some((slot, _)) = hit {
                sys.play_se(0);
                set_button_state(sys, slot, 1);
            }
            self.hovered = hit;
        }
        let events = std::mem::take(&mut sys.input.events);
        let mut rest = Vec::new();
        let mut result = None;
        for event in events {
            match event {
                InputEvent::Press(Button::Left) => {
                    self.pressed = true;
                    if let Some((slot, _)) = hit {
                        set_button_state(sys, slot, 2);
                    }
                }
                InputEvent::Release(Button::Left) => {
                    self.pressed = false;
                    if let Some((slot, number)) = hit {
                        set_button_state(sys, slot, 0);
                        result = Some(number);
                    }
                }
                InputEvent::Press(Button::Right) | InputEvent::KeyDown(Key::Escape)
                    if self.cancelable =>
                {
                    result = Some(-1);
                }
                other => rest.push(other),
            }
            if result.is_some() {
                break;
            }
        }
        sys.input.events = rest;
        if let Some(number) = result {
            if number >= 0 {
                sys.play_se(1);
            }
            if let Some((reference, _)) = self.hovered.take() {
                set_button_state(sys, reference, 0);
            }
        }
        result
    }
}

impl LongOp for ObjectButtonSelect {
    fn step(&mut self, machine: &mut Machine) -> Result<bool> {
        let Some(number) = self.update(&mut machine.sys) else {
            return Ok(false);
        };
        machine.store = number;
        Ok(true)
    }

    fn name(&self) -> &'static str {
        "select_objbtn"
    }
}

#[cfg(test)]
mod object_button_tests {
    use std::rc::Rc;

    use super::*;
    use crate::vm::gameexe::Gameexe;
    use crate::vm::graphics::Image;

    fn install_button(sys: &mut Sys, reference: ObjectRef, group: i32, number: i32) {
        let object = sys.gfx.object_mut(reference).unwrap();
        object.data = Some(ObjectData::File {
            name: "test-button".into(),
            image: Rc::new(Image {
                asset: "button".into(),
                width: 10,
                height: 10,
                regions: vec![],
            }),
        });
        object.params.visible = true;
        object.params.x = 10;
        object.params.y = 10;
        object.params.button.is_button = 1;
        object.params.button.group = group;
        object.params.button.number = number;
    }

    #[test]
    fn blocking_selection_uses_visible_child_buttons_in_the_requested_group() {
        let mut sys = Sys::new(&Gameexe::default());
        let parent = ObjectRef::fg(4);
        let child = ObjectRef {
            child: Some(2),
            ..parent
        };
        let other_group = ObjectRef {
            child: Some(3),
            ..parent
        };
        install_button(&mut sys, child, 0, 14);
        install_button(&mut sys, other_group, 1, 27);
        let params = &mut sys.gfx.object_mut(parent).unwrap().params;
        params.x = 60;
        params.y = 30;
        params.adjust_x[0] = 5;
        params.width = 200;
        sys.input.mouse = (91, 43);

        let mut select = ObjectButtonSelect::new(0, false);
        assert!(select.update(&mut sys).is_none());
        assert_eq!(sys.gfx.object(child).unwrap().params.button.state, 0);
        let params = &mut sys.gfx.object_mut(parent).unwrap().params;
        params.visible = true;
        params.own_clip = Some(Rect::new(0, 0, 26, 60));
        assert!(select.update(&mut sys).is_none());
        assert_eq!(sys.gfx.object(child).unwrap().params.button.state, 0);
        sys.gfx.object_mut(parent).unwrap().params.own_clip = None;
        sys.input.events.push(InputEvent::Press(Button::Left));
        assert!(select.update(&mut sys).is_none());
        assert_eq!(sys.gfx.object(child).unwrap().params.button.state, 2);
        assert_eq!(sys.gfx.object(other_group).unwrap().params.button.state, 0);
        sys.input.events.push(InputEvent::Release(Button::Left));
        assert_eq!(select.update(&mut sys), Some(14));
        assert_eq!(sys.gfx.object(child).unwrap().params.button.state, 0);

        let mut select = ObjectButtonSelect::new(1, true);
        sys.input.events.push(InputEvent::Press(Button::Right));
        assert_eq!(select.update(&mut sys), Some(-1));
        assert_eq!(sys.gfx.object(other_group).unwrap().params.button.state, 0);
    }

    #[test]
    fn polled_selection_follows_draw_order_and_clears_the_child_state() {
        let mut sys = Sys::new(&Gameexe::default());
        let top_level = ObjectRef::fg(3);
        let parent = ObjectRef::fg(4);
        let lower_child = ObjectRef {
            child: Some(2),
            ..parent
        };
        let upper_child = ObjectRef {
            child: Some(3),
            ..parent
        };
        install_button(&mut sys, top_level, 2, 10);
        install_button(&mut sys, lower_child, 2, 20);
        install_button(&mut sys, upper_child, 2, 30);
        sys.gfx.object_mut(parent).unwrap().params.visible = true;
        sys.gfx.object_mut(lower_child).unwrap().params.z_order = 99;
        sys.input.mouse = (12, 12);

        let mut select = PolledButtons::new(2);
        select.right_click = true;
        select.update(&mut sys);
        assert_eq!(select.hovered(), 30);
        assert_eq!(sys.gfx.object(upper_child).unwrap().params.button.state, 1);
        sys.input.events.push(InputEvent::Press(Button::Right));
        select.update(&mut sys);
        assert_eq!(select.pushed(Some(true)), 30);
        assert_eq!(sys.gfx.object(upper_child).unwrap().params.button.state, 2);
        sys.input.events.push(InputEvent::Release(Button::Right));
        select.update(&mut sys);
        assert_eq!(select.take_decided(Some(true)), 30);
        assert_eq!(sys.gfx.object(upper_child).unwrap().params.button.state, 1);
        select.finish(&mut sys);
        assert_eq!(sys.gfx.object(upper_child).unwrap().params.button.state, 0);

        sys.gfx.object_mut(top_level).unwrap().params.z_order = 1;
        select.update(&mut sys);
        assert_eq!(select.hovered(), 10);
        sys.gfx.fg[top_level.buf as usize] = None;
        select.finish(&mut sys);
        assert!(sys.gfx.object(top_level).is_none());
    }
}
