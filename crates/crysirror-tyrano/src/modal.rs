// SPDX-License-Identifier: MPL-2.0
//! Modal dialogs: `[dialog]`, `[close ask=true]`, the back-to-title
//! question, and the page's `$.alert`/`$.confirm`/`$.prompt`.
//!
//! Releases from 2017-09 show `$.alert`/`$.confirm` in the page's remodal
//! box (`index.html` `[data-remodal-id=modal]`, `tyrano/libs/remodal`);
//! earlier ones, and every prompt, use alertify's markup
//! (`tyrano/libs/alertify`). Which one a game gets is decided by its own
//! page: a page without the remodal box gets alertify. The browser's own
//! `confirm()` (the 3.00–4.55 menu's back-to-title question) has no page
//! markup and is shown in the same box.
use crate::dom::{Action, Id};
use crate::vm::{Pm, Vm, g};
use anyhow::Result;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Alert,
    Confirm,
    Prompt,
}

/// What a button does.
#[derive(Clone, Debug)]
pub enum Then {
    Next,
    /// `[jump]` with these parameters.
    Jump(Pm),
    /// `location.reload()` (sf survives).
    Restart,
    /// The window closes.
    Close,
    /// A page callback (`cb(flag, text)` for prompts).
    Js(u64),
    Nothing,
}

#[derive(Debug)]
pub struct Modal {
    nodes: Vec<Id>,
    input: Option<Id>,
    kind: Kind,
    on_ok: Then,
    on_cancel: Then,
    /// `[dialog type=input name=…]`: the variable taking the text.
    store: Option<String>,
}

const GO_TITLE: &str = "タイトルに戻ります。よろしいですね？";

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The page's remodal box (`<div … data-remodal-id="modal">…</div>`).
fn remodal_markup(page: &str) -> Option<String> {
    let at = page.find("data-remodal-id=\"modal\"").or_else(|| page.find("data-remodal-id='modal'"))?;
    let start = page[..at].rfind("<div")?;
    let mut depth = 0;
    let mut i = start;
    while i < page.len() {
        let rest = &page[i..];
        if rest.starts_with("<div") {
            depth += 1;
            i += 4;
        } else if rest.starts_with("</div") {
            depth -= 1;
            let end = i + rest.find('>')? + 1;
            if depth == 0 {
                return Some(page[start..end].to_string());
            }
            i = end;
        } else if rest.starts_with("<!--") {
            i += rest.find("-->").map_or(rest.len(), |e| e + 3);
        } else {
            i += rest.chars().next().map_or(1, char::len_utf8);
        }
    }
    None
}

impl Vm {
    /// `$.lang(key)` when the game ships `tyrano/lang.js`, else `literal`.
    pub fn lang_or(&mut self, key: &str, literal: &str) -> String {
        let s = self.emb_string(&format!("(typeof tyrano_lang !== 'undefined' && tyrano_lang.word && tyrano_lang.word.{key}) || ''"));
        if s.is_empty() || s == "undefined" { literal.to_string() } else { s }
    }

    pub fn open_modal(&mut self, kind: Kind, text: &str, labels: Option<(&str, &str)>, on_ok: Then, on_cancel: Then, store: Option<String>) {
        self.close_modal();
        let page = self.files.read_text("index.html").unwrap_or_default();
        let root = self.dom.root;
        let before = self.dom.node(root).children.len();
        let remodal = if kind == Kind::Prompt { None } else { remodal_markup(&page) };
        let (ok, cancel, input, centre);
        if let Some(markup) = remodal {
            self.append_html(root, "<div class='remodal-overlay remodal-is-opened' style='display:block'></div>");
            self.append_html(root, &format!("<div class='remodal-wrapper remodal-is-opened' style='display:block'>{markup}</div>"));
            let wrapper = *self.dom.node(root).children.last().expect("wrapper");
            let boxes = self.dom.find_class(wrapper, "remodal");
            let b = boxes.first().copied().unwrap_or(wrapper);
            self.dom.add_class(b, "remodal-is-initialized remodal-is-opened");
            for t in self.dom.find_class(b, "remodal_title") {
                self.dom.clear_children(t);
                self.append_html(t, text);
            }
            let find = |vm: &Self, class: &str, id: &str| vm.dom.find_class(b, class).first().copied().or_else(|| vm.dom.descendants(b).into_iter().find(|n| vm.dom.node(*n).attrs.get("id").is_some_and(|v| v == id)));
            ok = find(self, "remodal-confirm", "remodal-confirm");
            cancel = find(self, "remodal-cancel", "remodal-cancel");
            if let Some(c) = cancel {
                self.dom.style(c).display = kind == Kind::Confirm;
            }
            if let Some(o) = ok {
                self.dom.style(o).display = true;
            }
            self.dom.node_mut(wrapper).action = Some(Action::System("modal:outside".into()));
            input = None;
            centre = Some((wrapper, b));
        } else {
            let (ok_l, cancel_l) = labels.unwrap_or(("OK", "Cancel"));
            let buttons = match kind {
                Kind::Alert => format!("<button class='alertify-button alertify-button-ok' id='alertify-ok'>{}</button>", escape(ok_l)),
                Kind::Confirm => format!("<button class='alertify-button alertify-button-cancel' id='alertify-cancel'>{}</button><button class='alertify-button alertify-button-ok' id='alertify-ok'>{}</button>", escape(cancel_l), escape(ok_l)),
                Kind::Prompt => format!("<button class='alertify-button alertify-button-cancel' id='alertify-cancel'>{}</button><button type='submit' class='alertify-button alertify-button-ok' id='alertify-ok'>{}</button>", escape(cancel_l), escape(ok_l)),
            };
            let field = if kind == Kind::Prompt { "<div class='alertify-text-wrapper'><input type='text' class='alertify-text' id='alertify-text'></div>" } else { "" };
            let class = match kind {
                Kind::Alert => "alert",
                Kind::Confirm => "confirm",
                Kind::Prompt => "prompt",
            };
            self.append_html(root, "<div id='alertify-cover' class='alertify-cover'></div>");
            let cover = *self.dom.node(root).children.last().expect("cover");
            self.dom.node_mut(cover).action = Some(Action::System("modal:outside".into()));
            self.append_html(root, &format!("<section id='alertify' class='alertify alertify-{class}'><div class='alertify-dialog'><article class='alertify-inner'><p class='alertify-message'>{text}</p>{field}<nav class='alertify-buttons'>{buttons}</nav></article></div></section>"));
            let section = *self.dom.node(root).children.last().expect("dialog");
            let by_id = |vm: &Self, id: &str| vm.dom.descendants(section).into_iter().find(|n| vm.dom.node(*n).attrs.get("id").is_some_and(|v| v == id));
            ok = by_id(self, "alertify-ok");
            cancel = by_id(self, "alertify-cancel");
            input = by_id(self, "alertify-text");
            centre = None;
        }
        if let Some((o, (l, _))) = ok.zip(labels.filter(|_| centre.is_some())) {
            self.dom.clear_children(o);
            self.append_html(o, l);
        }
        if let Some((c, (_, l))) = cancel.zip(labels.filter(|_| centre.is_some())) {
            self.dom.clear_children(c);
            self.append_html(c, l);
        }
        if let Some(o) = ok {
            self.dom.node_mut(o).action = Some(Action::System("modal:ok".into()));
        }
        if let Some(c) = cancel {
            self.dom.node_mut(c).action = Some(Action::System("modal:cancel".into()));
        }
        // `.remodal-wrapper:after` centres the box vertically.
        if let Some((wrapper, b)) = centre {
            let h = self.measure(b)[1];
            let wh = self.size[1] - 10.;
            if h < wh {
                self.dom.set_css(b, "margin-top", &format!("{}px", ((wh - h) / 2.).floor()));
            }
            let _ = wrapper;
        }
        if let Some(i) = input {
            self.ui.focus = Some(i);
        }
        let nodes = self.dom.node(root).children[before..].to_vec();
        self.ui.modal = Some(Modal { nodes, input, kind, on_ok, on_cancel, store });
    }

    pub fn modal_open(&self) -> bool {
        self.ui.modal.is_some()
    }

    fn close_modal(&mut self) -> Option<Modal> {
        let m = self.ui.modal.take()?;
        for n in &m.nodes {
            self.dom.remove(*n);
        }
        if self.ui.focus.is_some_and(|f| !self.dom.alive(f)) {
            self.ui.focus = None;
        }
        Some(m)
    }

    /// A modal button (`modal:ok`, `modal:cancel`, `modal:outside`).
    pub fn modal_click(&mut self, what: &str) -> Result<()> {
        if what == "modal:outside" {
            return Ok(());
        }
        let ok = what == "modal:ok";
        let text = self.ui.modal.as_ref().and_then(|m| m.input).filter(|i| self.dom.alive(*i)).and_then(|i| self.dom.node(i).attrs.get("value").cloned()).unwrap_or_default();
        let Some(m) = self.close_modal() else { return Ok(()) };
        if ok
            && let Some(name) = &m.store
        {
            self.eval_script(&format!("{name} = {}", serde_json::to_string(&text)?));
        }
        let then = if ok { m.on_ok } else { m.on_cancel };
        match then {
            Then::Next => self.next(),
            Then::Jump(pm) => self.start_tag("jump", pm)?,
            Then::Restart => self.restart = true,
            Then::Close => {
                self.note("the game asked to close; the session ends");
                self.halted = Some(String::new());
            }
            Then::Js(cb) => {
                let args = if m.kind == Kind::Prompt { vec![serde_json::json!(ok), serde_json::json!(text)] } else { Vec::new() };
                if let Err(e) = self.lend(|js| js.callback_with(cb, &args)) {
                    self.error(format!("dialog callback: {e}"));
                }
                let _ = self.requests();
            }
            Then::Nothing => {}
        }
        self.run()
    }

    /// `[dialog]`.
    pub fn tag_dialog(&mut self, pm: Pm) {
        let finish = |storage: &str, target: &str| {
            if storage.is_empty() && target.is_empty() {
                Then::Next
            } else {
                let mut j = Pm::new();
                j.insert("storage".into(), storage.into());
                j.insert("target".into(), target.into());
                Then::Jump(j)
            }
        };
        let ok = finish(g(&pm, "storage"), g(&pm, "target"));
        let ng = finish(g(&pm, "storage_cancel"), g(&pm, "target_cancel"));
        let labels = Some((g(&pm, "label_ok"), g(&pm, "label_cancel")));
        match g(&pm, "type") {
            "confirm" => self.open_modal(Kind::Confirm, g(&pm, "text"), labels, ok, ng, None),
            "input" => {
                let name = g(&pm, "name").to_string();
                self.open_modal(Kind::Prompt, g(&pm, "text"), labels, ok, ng, Some(name));
            }
            _ => self.open_modal(Kind::Alert, g(&pm, "text"), labels, ok.clone(), ok, None),
        }
    }

    /// The menu's and the `title` role's back-to-title question, per
    /// release: 2.x reloads directly; 3.00–4.55 ask with the browser's
    /// `confirm()`; 4.61+ (`kag.backTitle`) and the 4.21+ role use
    /// `$.confirm($.lang("go_title"))`.
    pub fn ask_back_title(&mut self, from_menu: bool) {
        if from_menu && !self.profile.at_least(3, 0) {
            self.restart = true;
            return;
        }
        let text = self.lang_or("go_title", GO_TITLE);
        self.open_modal(Kind::Confirm, &text, None, Then::Restart, Then::Nothing, None);
    }

    /// `[close ask=true]`.
    pub fn ask_close(&mut self) {
        let text = self.lang_or("exit_game", "ウィンドウを閉じて終了します。よろしいですか？");
        self.open_modal(Kind::Confirm, &text, None, Then::Close, Then::Next, None);
    }

    /// `$.alert`/`$.confirm`/`$.prompt` from page scripts.
    pub fn page_modal(&mut self, d: &serde_json::Value) {
        let kind = match d["type"].as_str() {
            Some("confirm") => Kind::Confirm,
            Some("prompt") => Kind::Prompt,
            _ => Kind::Alert,
        };
        let cb = |k: &str| d[k].as_u64().filter(|c| *c > 0).map_or(Then::Nothing, Then::Js);
        let text = d["text"].as_str().unwrap_or("").to_string();
        let (ok, ng) = if kind == Kind::Prompt { (cb("ok"), cb("ok")) } else { (cb("ok"), cb("ng")) };
        self.open_modal(kind, &text, None, ok, ng, None);
    }
}
