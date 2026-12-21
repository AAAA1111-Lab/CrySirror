// SPDX-License-Identifier: MPL-2.0
//! Declarative profiles for the original ERIS 0.92 sample.
use crate::design::{Action, Button, ChoiceGeometry};
use crate::source::{blocks, command, integer_expr, line_code, normalize, num, relative, string};
use anyhow::{Context, Result, bail, ensure};
use std::collections::BTreeMap;

fn literal(value: &str) -> Result<String> {
    ensure!(
        value.starts_with('"') && value.ends_with('"'),
        "expected ERIS literal"
    );
    let value = string(value);
    relative(value)?;
    Ok(value.into())
}

#[derive(Default)]
struct Widget {
    images: Option<[String; 2]>,
    xy: Option<[i32; 2]>,
}

pub(crate) struct Title {
    pub buttons: Vec<Button>,
    pub starts: BTreeMap<i32, String>,
    pub bgm: Option<String>,
}

impl Title {
    pub(crate) fn parse(input: &str) -> Result<Self> {
        let source = blocks(input)?;
        let mut sections = ("".to_string(), false);
        let mut clear = None;
        let mut bindings = BTreeMap::new();
        let mut starts = BTreeMap::new();
        let mut buttons = vec![];
        let mut bgm = None;
        let mut widget = Widget::default();
        for line in source
            .lines()
            .map(line_code)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if line.starts_with('#') {
                sections = (normalize(line), true);
                continue;
            }
            if line.eq_ignore_ascii_case("RETURN[]") {
                ensure!(clear.is_none(), "unclosed legacy ERIS title condition");
                sections.1 = false;
            }
            if !sections.1 || matches!(line, "{" | "}") {
                continue;
            }
            match sections.0.as_str() {
                "ES.SCENETITLE.DEFINE" => {
                    if let Some((var, value)) = line.split_once('=')
                        && var.trim().starts_with("@es.CNUM.TITLE.")
                    {
                        let var = var.trim().to_ascii_uppercase();
                        ensure!(
                            bindings.insert(var, num(value.trim())?).is_none(),
                            "duplicate title binding"
                        );
                        continue;
                    }
                    match command(line)? {
                        ("TITLE.BGM", a) if a.len() == 1 => {
                            ensure!(bgm.replace(literal(a[0])?).is_none(), "duplicate title BGM");
                        }
                        ("TITLE.STARTLABEL", a) if a.len() == 2 => {
                            let id = num(a[0])?;
                            ensure!((1..=20).contains(&id), "legacy ERIS title start index");
                            ensure!(
                                starts.insert(id, normalize(string(a[1]))).is_none(),
                                "duplicate legacy title start"
                            );
                        }
                        _ => bail!("unsupported legacy ERIS title declaration {line}"),
                    }
                }
                "ES.SCENETITLE.BTNSET" => {
                    match line {
                        // Fresh ERIS profile: its initial global bank is zero.
                        "IF[@G.I(1234)==0]" => {
                            ensure!(
                                clear.replace(false).is_none(),
                                "nested legacy title condition"
                            );
                            continue;
                        }
                        "ELSE[]" => {
                            let old = clear.as_mut().context("stray legacy title ELSE")?;
                            *old = !*old;
                            continue;
                        }
                        "IFEND[]" => {
                            ensure!(clear.take().is_some(), "stray legacy title IFEND");
                            continue;
                        }
                        _ if clear == Some(true) => continue,
                        _ => {}
                    }
                    let (name, args) = command(line)?;
                    match (name, args.as_slice()) {
                        ("BTN.CG", [off]) => widget.images = Some([literal(off)?, literal(off)?]),
                        ("BTN.CG", [off, over]) => {
                            widget.images = Some([literal(off)?, literal(over)?])
                        }
                        ("BTN.XY", [x, y]) => {
                            widget.xy = Some([integer_expr(x)?, integer_expr(y)?])
                        }
                        ("BTN.KEY", [key]) => {
                            // In the supported route navigation is through the host,
                            // and Escape is explicitly connected to the existing exit.
                            ensure!(
                                matches!(string(key), "L" | "O" | "ESC"),
                                "legacy title hotkey"
                            );
                        }
                        ("BTNDEF", [value]) => {
                            let value = value.to_ascii_uppercase();
                            let action = if let Some(key) = value.strip_prefix("@ES.CNUM.TITLE.") {
                                ensure!(
                                    bindings.contains_key(&value),
                                    "missing legacy title binding {value}"
                                );
                                match key {
                                    "LOAD" => Action::Load,
                                    "EXIT" => Action::End,
                                    start if start.starts_with("START") => {
                                        let number = num(&start[5..])?;
                                        ensure!(
                                            starts.contains_key(&number),
                                            "missing legacy title destination"
                                        );
                                        Action::Start(number)
                                    }
                                    other => Action::Unsupported(other.into()),
                                }
                            } else {
                                ensure!(num(&value)? == 1, "unknown legacy title numeric action");
                                Action::Background
                            };
                            let [resource, over] = widget
                                .images
                                .take()
                                .context("missing legacy title images")?;
                            ensure!(buttons.len() < 24, "legacy title widget budget");
                            buttons.push(Button {
                                action,
                                resource,
                                over: Some(over),
                                xy: widget.xy.take().context("missing legacy title position")?,
                                z: 10 + buttons.len() as i32,
                            });
                        }
                        _ => bail!("unsupported legacy ERIS title widget {line}"),
                    }
                }
                _ => {}
            }
        }
        ensure!(
            !sections.1 && clear.is_none() && widget.images.is_none() && widget.xy.is_none(),
            "incomplete legacy ERIS title design"
        );
        ensure!(
            buttons.iter().any(|b| matches!(b.action, Action::Start(_))),
            "no legacy ERIS title start button"
        );
        Ok(Self {
            buttons,
            starts,
            bgm,
        })
    }
}

pub(crate) fn selection(input: &str) -> Result<ChoiceGeometry> {
    let text = blocks(input)?;
    let mut started = false;
    let mut arts = None;
    let (mut x_and_y, mut spacing, mut centered) = (None, None, None);
    let (mut text_y, mut text_size) = (None, None);
    for line in text
        .lines()
        .map(line_code)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if line.eq_ignore_ascii_case("#=es.SceneSelect.Define") {
            started = true;
        } else if started && line.eq_ignore_ascii_case("return[]") {
            break;
        } else if started {
            let (name, a) = command(line)?;
            match (name, a.as_slice()) {
                ("SEL.CG.DEF", [off, over]) => arts = Some([literal(off)?, literal(over)?]),
                ("SEL.XY.DEF", [x, y]) => x_and_y = Some([num(x)?, num(y)?]),
                ("SEL.LINESPACE", [n]) => spacing = Some(num(n)?),
                ("SEL.ALIGN.Y", [n]) => centered = Some(num(n)?),
                ("SEL.TX.Y", [n]) => text_y = Some(num(n)?),
                ("SEL.TX.SIZE", [n]) => text_size = Some(num(n)?),
                _ => {} // Other theme settings remain outside this verified path.
            }
        }
    }
    let [x, y] = x_and_y.context("missing legacy ERIS selection position")?;
    let step = spacing.context("missing legacy ERIS selection spacing")?;
    let centered = centered.context("missing legacy ERIS selection alignment")?;
    let text_y = text_y.context("missing legacy ERIS selection text offset")?;
    let text_size = text_size.context("missing legacy ERIS selection text size")?;
    ensure!(
        (0..800).contains(&x)
            && (0..600).contains(&y)
            && (24..=120).contains(&step)
            && matches!(centered, 0 | 1)
            && (0..64).contains(&text_y)
            && (6..=64).contains(&text_size),
        "legacy ERIS selection geometry bounds"
    );
    Ok(ChoiceGeometry {
        x,
        center_y: y,
        centered: centered == 1,
        step,
        text_y,
        text_size,
        arts: Some(arts.context("missing legacy ERIS selection skins")?),
    })
}
