// SPDX-License-Identifier: MPL-2.0
//! Plain YST menu/dialog policy on CrySirror's retained UI.
use anyhow::{Context, Result, ensure};
use crysirror_core::{
    service::{EngineQuery, HostServices},
    state::ClientId,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};

const MENU: u32 = 1;
const DIALOG: u32 = 1;

struct MenuItem {
    id: u32,
    parent: String,
    group: bool,
    label: String,
    enabled: bool,
    checked: bool,
    visible: bool,
    order: i32,
    code: Option<i32>,
}

#[derive(Default)]
pub(super) struct Menus {
    items: BTreeMap<String, MenuItem>,
    mapped: BTreeMap<u32, i32>,
    pending: VecDeque<i32>,
    shown: bool,
}

pub(super) struct MenuDecl {
    pub id: String,
    pub label: String,
    pub enabled: bool,
    pub checked: bool,
    pub visible: bool,
    pub order: i32,
    pub code: Option<i32>,
}
impl Menus {
    pub fn define(&mut self, d: MenuDecl) -> Result<()> {
        let group = d.id.ends_with('/');
        let id = d.id.trim_end_matches('/');
        ensure!(
            id.len() <= 128
                && id.split('/').count() <= 8
                && id.split('/').all(|p| !p.is_empty()
                    && p != "."
                    && p != ".."
                    && !p.chars().any(char::is_control))
                && !d.label.is_empty()
                && d.label.len() <= 256,
            "invalid YST menu identifier or label"
        );
        ensure!(
            !group || d.code.is_none(),
            "YST menu group has an activation code"
        );
        let key = id.to_ascii_uppercase();
        let parent = key
            .rsplit_once('/')
            .map(|(base, _)| base)
            .unwrap_or_default();
        ensure!(
            parent.is_empty() || self.items.get(parent).is_some_and(|i| i.group),
            "missing YST menu parent {parent}"
        );
        let index = if let Some(found) = self.items.get(&key) {
            ensure!(
                found.group == group,
                "cannot change kind of a YST menu item"
            );
            found.id
        } else {
            ensure!(self.items.len() < 256, "YST menu budget");
            1 + self.items.len() as u32
        };
        self.items.insert(
            key.clone(),
            MenuItem {
                id: index,
                parent: parent.into(),
                group,
                label: d.label,
                enabled: d.enabled,
                checked: d.checked,
                visible: d.visible,
                order: d.order,
                code: d.code,
            },
        );
        Ok(())
    }
    fn descendants(&self, parent: &str) -> Vec<Value> {
        let mut entries = self
            .items
            .iter()
            .filter(|(_, i)| i.parent == parent)
            .collect::<Vec<_>>();
        entries.sort_by_key(|(_, i)| (i.order, i.id));
        entries.into_iter().map(|(key,i)| json!({
            "id":i.id,"label":i.label,"enabled":i.enabled,"checked":i.checked,"visible":i.visible,
            "children":self.descendants(key),
        })).collect()
    }
    pub fn show(
        &mut self,
        h: &mut dyn HostServices,
        c: ClientId,
        canvas: [u32; 2],
        font: &str,
    ) -> Result<()> {
        let entries = self.descendants("");
        ensure!(
            !entries.is_empty(),
            "YST MENUID applied before MENU definitions"
        );
        h.submit_engine(
            c,
            1,
            &serde_json::to_vec(&json!({"ui":[{"op":"set_menu","menu":{
                "id":MENU,"rect":[0,0,canvas[0],24],"font":font,"cell_width":108,
                "text_size":16,"items":entries
            }}]}))?,
        )?;
        self.mapped = self
            .items
            .values()
            .filter_map(|i| i.code.map(|code| (i.id, code)))
            .collect();
        self.shown = true;
        Ok(())
    }
    pub fn poll(&mut self, h: &mut dyn HostServices, c: ClientId) -> Result<()> {
        if !self.shown {
            return Ok(());
        }
        let events: Vec<Value> =
            serde_json::from_slice(&h.query_engine(c, EngineQuery::MenuEvents)?)?;
        for e in events {
            if e["kind"] == "menu_activate"
                && e["menu_bar"] == MENU
                && e["widget"]["owner"] == c.0
                && let Some(id) = e["widget"]["id"]
                    .as_u64()
                    .and_then(|v| u32::try_from(v).ok())
                && let Some(code) = self.mapped.get(&id)
            {
                ensure!(self.pending.len() < 64, "YST menu event budget");
                self.pending.push_back(*code);
            }
        }
        Ok(())
    }
    pub fn next(&mut self) -> Option<i32> {
        self.pending.pop_front()
    }
}

pub(super) struct Dialog {
    pub from_task: Option<super::yst::TaskId>,
    pub destination: Option<String>,
    pub yes_no: bool,
}
impl Dialog {
    pub fn open(
        &self,
        h: &mut dyn HostServices,
        c: ClientId,
        caption: &str,
        text: &str,
        font: &str,
        default: u32,
    ) -> Result<()> {
        let (buttons, cancel) = if self.yes_no {
            (
                json!([{"id":1,"label":"はい"},{"id":2,"label":"いいえ"}]),
                2,
            )
        } else {
            (json!([{"id":1,"label":"OK"}]), 1)
        };
        h.submit_engine(
            c,
            1,
            &serde_json::to_vec(&json!({"ui":[{"op":"open_dialog","dialog":{
                "id":DIALOG,"title":caption,"message":text,"buttons":buttons,
                "default":default,"cancel":cancel,"font":font,"text_size":20
            }}]}))?,
        )?;
        Ok(())
    }
    pub fn poll(&self, h: &mut dyn HostServices, c: ClientId) -> Result<Option<u32>> {
        let events: Vec<Value> =
            serde_json::from_slice(&h.query_engine(c, EngineQuery::DialogEvents)?)?;
        for e in events {
            if e["kind"] == "dialog_result"
                && e["widget"]["id"] == DIALOG
                && e["widget"]["owner"] == c.0
            {
                let n = e["value"].as_f64().context("missing YST dialog result")?;
                ensure!(
                    n == 1. || (self.yes_no && n == 2.),
                    "invalid YST dialog result"
                );
                return Ok(Some(n as u32));
            }
        }
        Ok(None)
    }
}
