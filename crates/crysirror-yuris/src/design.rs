// SPDX-License-Identifier: MPL-2.0
use super::source::*;
use anyhow::{Context, Result, bail, ensure};
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub(crate) enum Action {
    Background,
    Start(i32),
    Load,
    End,
    Unsupported(String),
}

#[derive(Debug, Clone)]
pub(crate) struct Button {
    pub resource: String,
    pub xy: [i32; 2],
    pub z: i32,
    pub action: Action,
}

#[derive(Default)]
struct Pending {
    asset: Option<String>,
    xy: Option<[i32; 2]>,
    z: Option<i32>,
}

pub(crate) fn title(input: &str) -> Result<Vec<Button>> {
    let source = blocks(input)?;
    let mut defined = false;
    let mut out = vec![];
    let mut variables = BTreeMap::<String, i32>::new();
    let mut condition: Option<bool> = None;
    let mut pending = Pending::default();
    let mut returned = false;
    for line in source
        .lines()
        .map(line_code)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if !defined {
            if line == "#=ES.TITLE.BTDEF" {
                defined = true;
            }
            continue;
        }
        if matches!(line, "{" | "}") {
            continue;
        }
        // The stock design has one local default check on a fresh profile.
        // No claim is made to arbitrary YST control flow or an original G bank.
        if line == "IF[@G(1234)==1] @flag_omake=1 IFEND[]" {
            continue;
        }
        if let Some(expr) = line.strip_prefix("IF[").and_then(|s| s.strip_suffix(']')) {
            ensure!(condition.is_none(), "nested ERIS title condition");
            let (lhs, rhs) = expr
                .split_once("==")
                .context("unsupported ERIS title condition")?;
            let current = variables
                .get(lhs.trim())
                .context("unknown ERIS title local")?;
            condition = Some(*current == num(rhs.trim())?);
            continue;
        }
        if line == "ELSE[]" {
            let value = condition.as_mut().context("stray ERIS title ELSE")?;
            *value = !*value;
            continue;
        }
        if line == "IFEND[]" {
            ensure!(condition.take().is_some(), "stray ERIS title IFEND");
            continue;
        }
        if condition == Some(false) {
            continue;
        }
        if line == "RETURN[]" {
            ensure!(condition.is_none(), "unclosed ERIS title conditional");
            returned = true;
            break;
        }
        if let Some(v) = line.strip_prefix("INT[").and_then(|x| x.strip_suffix(']')) {
            ensure!(
                v.starts_with('@') && v.len() <= 50 && variables.len() < 32,
                "ERIS title variable"
            );
            variables.insert(v.into(), 0);
            continue;
        }
        if line.starts_with('@') {
            let (v, n) = line
                .split_once('=')
                .context("unsupported ERIS title assignment")?;
            *variables
                .get_mut(v.trim())
                .context("unknown ERIS title local")? = num(n.trim())?;
            continue;
        }
        let (name, a) = command(line)?;
        match (name, a.as_slice()) {
            ("BTDEF.GROUP", ["ES.TITLE"]) => {}
            ("BT.NAME", [_]) => {
                ensure!(pending.asset.is_none(), "unfinished ERIS title button");
                pending = Pending::default();
            }
            ("BT.GROUP", ["1"]) | ("BT.KEY", ["\"ESC\""]) => {}
            ("BT.CGSYS", [file]) => {
                let file = string(file);
                relative(file)?;
                pending.asset = Some(file.into());
            }
            ("BT.XY", [x, y]) => {
                pending.xy = Some([integer_expr(x)?, integer_expr(y)?]);
            }
            ("BT.Z", [z]) => {
                pending.z = Some(num(z)?);
            }
            ("BT.SET", [kind, rest @ ..]) => {
                let action = match (*kind, rest) {
                    ("TIP.BG", []) => Action::Background,
                    ("BTN.START", [n]) => Action::Start(num(n)?),
                    ("BTN.LOAD", []) => Action::Load,
                    ("BTN.END", ["0"]) => Action::End,
                    (name, []) if name.starts_with("BTN.") => Action::Unsupported(name.into()),
                    _ => bail!("unsupported ERIS title button action {kind}"),
                };
                let button = Button {
                    resource: pending
                        .asset
                        .take()
                        .context("missing ERIS title resource")?,
                    xy: pending.xy.take().context("missing ERIS title position")?,
                    z: pending.z.take().context("missing ERIS title depth")?,
                    action,
                };
                ensure!(out.len() < 24, "ERIS title widget budget");
                out.push(button);
            }
            _ => fail(line)?,
        }
    }
    ensure!(
        defined && returned && !out.is_empty() && pending.asset.is_none(),
        "incomplete ERIS title definition"
    );
    ensure!(
        out.iter().any(|b| matches!(b.action, Action::Start(_))),
        "no ERIS start button"
    );
    Ok(out)
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ChoiceGeometry {
    pub x: i32,
    pub center_y: i32,
    pub step: i32,
}

pub(crate) fn selection(input: &str) -> Result<ChoiceGeometry> {
    let mut nums = BTreeMap::new();
    for line in input.lines().map(line_code).map(str::trim) {
        if let Some((key, v)) = line.split_once('=') {
            if matches!(
                key.trim(),
                "@T(22,01)" | "@T(22,02)" | "@T(22,03)" | "@T(22,04)"
            ) {
                nums.insert(key.trim(), num(v.trim())?);
            }
        }
    }
    let get = |k| {
        nums.get(k)
            .copied()
            .context("missing ERIS choice layout field")
    };
    let x = get("@T(22,01)")?;
    let center_y = get("@T(22,02)")?;
    let step = get("@T(22,04)")?;
    ensure!(
        get("@T(22,03)")? == 1
            && (0..800).contains(&x)
            && (0..600).contains(&center_y)
            && (24..=80).contains(&step),
        "unsupported ERIS choice layout"
    );
    Ok(ChoiceGeometry { x, center_y, step })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn title_design_resolves_the_active_branch() {
        let script = concat!(
            "#=ES.TITLE.BTDEF\n",
            "INT[@flag]\n",
            "@flag = 1\n",
            "IF[@flag==0]\n{\n",
            "\\BT.CGSYS(\"a\")\n",
            "\\BT.XY(1,2)\n",
            "\\BT.Z(20)\n",
            "\\BT.SET(BTN.START, 1)\n}\n",
            "ELSE[]\n{\n",
            "\\BT.CGSYS(\"b\")\n",
            "\\BT.XY(100,270+30*2)\n",
            "\\BT.Z(20)\n",
            "\\BT.SET(BTN.START, 2)\n}\nIFEND[]\nRETURN[]"
        );
        let b = title(script).unwrap();
        assert_eq!(b.len(), 1);
        assert!(matches!(b[0].action, Action::Start(2)));
        assert_eq!(b[0].xy, [100, 330]);
    }
}
