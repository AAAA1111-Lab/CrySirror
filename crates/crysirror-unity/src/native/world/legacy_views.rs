// SPDX-License-Identifier: MPL-2.0
//! Local, active-component membership for legacy Unity 2017 NetworkView.
use super::{Kind, R, World, host};
use crate::managed::Value as Field;
use crate::native::{bind::props, loader};
use std::collections::{HashMap, HashSet};

pub(crate) const CLASS: i32 = 148;
// The retail group is runtime-only; the transfer does not serialize it.
pub(crate) const GROUP: &str = "__CrySirrorNetworkViewGroup";
pub(crate) type ViewId = [i32; 3];

#[derive(Default)]
pub(crate) struct LegacyViews {
    pub(super) count: usize,
    // Duplicate IDs are permitted; preserve activation order, not ID or
    // assignment order. The ID is still readable on inactive components.
    active: Vec<i32>,
    registered: HashSet<i32>,
    ids: HashMap<i32, ViewId>,
    destroying: HashSet<i32>,
}

impl LegacyViews {
    pub(super) fn forget(&mut self, id: i32) {
        self.count = self.count.saturating_sub(1);
        if self.registered.remove(&id) {
            self.active.retain(|&candidate| candidate != id);
        }
        self.destroying.remove(&id);
        self.ids.remove(&id);
    }
}

impl World {
    /// Called after the object's owner and parent links are established.
    pub(crate) fn refresh_legacy_view(&mut self, id: i32) -> R<()> {
        if self.legacy_views.is_none() {
            return Ok(());
        }
        let object = self.obj(id)?;
        let Kind::Component(component) = &object.kind else {
            return Ok(());
        };
        if object.class != CLASS {
            return Ok(());
        }
        let active = component.enabled
            && self
                .go(component.go)
                .is_ok_and(|go| go.scene != loader::ASSET_SCENE)
            && self.active_in_hierarchy(component.go);
        let views = self.legacy_views.as_mut().expect("already checked");
        if active && !views.destroying.contains(&id) {
            if views.registered.insert(id) {
                views.active.push(id);
            }
        } else if views.registered.remove(&id) {
            views.active.retain(|&candidate| candidate != id);
        }
        Ok(())
    }

    pub(crate) fn refresh_legacy_view_hierarchy(&mut self, go: i32) -> R<()> {
        if self
            .legacy_views
            .as_ref()
            .is_none_or(|views| views.count == 0)
        {
            return Ok(());
        }
        // Retail SetActive walks each child subtree before its parent, and
        // preserves sibling/component order. Registration order is observable
        // when a subtree contains colliding IDs.
        let mut pending = vec![(go, false)];
        while let Some((go, visited)) = pending.pop() {
            if !visited {
                pending.push((go, true));
                let tr = self.tr(self.transform_of(go)?)?;
                for &child in tr.children.iter().rev() {
                    pending.push((self.tr(child)?.go, false));
                }
                continue;
            }
            let views = self
                .go(go)?
                .components
                .iter()
                .copied()
                .filter(|id| self.objects.get(id).is_some_and(|o| o.class == CLASS))
                .collect::<Vec<_>>();
            for id in views {
                self.refresh_legacy_view(id)?;
            }
        }
        Ok(())
    }

    fn legacy_view_component(&self, id: i32) -> R<&super::Component> {
        let object = self.obj(id)?;
        match &object.kind {
            Kind::Component(c) if object.class == CLASS => Ok(c),
            _ => Err(host("object is not a legacy NetworkView")),
        }
    }

    pub(crate) fn legacy_view_id(&self, id: i32) -> R<ViewId> {
        let component = self.legacy_view_component(id)?;
        let views = self
            .legacy_views
            .as_ref()
            .ok_or_else(|| host("legacy NetworkView registry is unavailable"))?;
        Ok(views.ids.get(&id).copied().unwrap_or_else(|| {
            let raw = |path| match props::field(&component.fields, path) {
                Some(Field::Int(n)) => *n as i32,
                _ => 0,
            };
            // Retail 4EC6D0 transfers only words b/c; the local detached
            // player initializes the runtime level-prefix word a to zero.
            [0, raw("m_ViewID.m_ID"), raw("m_ViewID.m_Type")]
        }))
    }

    pub(crate) fn set_legacy_view_id(&mut self, id: i32, value: ViewId) -> R<()> {
        self.legacy_view_component(id)?;
        let views = self
            .legacy_views
            .as_mut()
            .ok_or_else(|| host("legacy NetworkView registry is unavailable"))?;
        views.ids.insert(id, value);
        Ok(())
    }

    pub(crate) fn find_legacy_view(&self, value: ViewId) -> Option<i32> {
        self.legacy_views
            .as_ref()?
            .active
            .iter()
            .copied()
            .find(|&id| {
                self.legacy_view_id(id)
                    .is_ok_and(|current| current == value)
            })
    }

    /// A zero-delay Object.Destroy removes lookup membership immediately,
    /// but the managed wrapper and ID only disappear at destruction time.
    pub(crate) fn retire_legacy_views(&mut self, target: i32) {
        if self
            .legacy_views
            .as_ref()
            .is_none_or(|views| views.count == 0)
        {
            return;
        }
        let targets = match self.objects.get(&target) {
            Some(o) if o.class == CLASS => vec![target],
            Some(o) if matches!(&o.kind, Kind::GameObject(_)) => self
                .hierarchy(target)
                .into_iter()
                .filter_map(|go| self.go(go).ok())
                .flat_map(|go| go.components.iter().copied())
                .filter(|id| self.objects.get(id).is_some_and(|o| o.class == CLASS))
                .collect(),
            _ => return,
        };
        if targets.is_empty() {
            return;
        }
        let views = self.legacy_views.as_mut().expect("already checked");
        for id in targets {
            views.destroying.insert(id);
            views.registered.remove(&id);
        }
        views.active.retain(|id| views.registered.contains(id));
    }
}
