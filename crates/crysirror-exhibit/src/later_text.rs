// SPDX-License-Identifier: MPL-2.0
//! Text-presentation settings the late residents' definition programs make
//! before any ordinary script prints (Vol. 1 RVAs; Vol. 2 has the same
//! handlers at its own addresses):
//!
//! - action 117 (0x1337c0): mode 0 replaces the style word at
//!   `RetouchSystem+0x9db8` (bit 0 removes 「」, bit 1 『』, bit 2 brackets,
//!   bits 0–2 together are `fdsIsRemoveKakko`, bit 7 disables the added
//!   period, bit 31 is the speech-balloon state); mode 1 sets the field at
//!   `+0x9db4` (`fdsInit` default 4, negative values become 0) that
//!   `fdsPrint` uses for its alignment cases 2 and 8; mode 3 sets or, with a
//!   negative argument, toggles a resident byte. Modes 2 and 9 load files
//!   or system flag 25 with a text argument and stay unsupported.
//! - action 118 (0x133990): four signed glyph-cell margins (left, top,
//!   right, bottom) shared by `printSub`, `printEx_jp/cns` and `fdsPrint`;
//!   cell advance and buffer size add left+right and top+bottom.
//! - action 286 (0x13caa0): mode 0 allocates (argument 0, zeroed 256-entry
//!   table, `RetouchPrintManager::createCSecChara`) or frees (argument 1)
//!   the per-character colour-section table; mode 1 sets (argument 0) or
//!   clears (argument 1) entry 0–255 when the table exists.
//! - action 349 (0x1407c0): mode 0 writes a 3-bit field of system register
//!   23 (selector 0: bits 8–10, selector 1: bits 12–14); mode 1 reads it
//!   into the result; mode 2 (message-area colour sections) is unsupported.
//!
//! Every handler returns 4096, which the direct-script caller ignores.
use crate::registers::{Registers, Value};
use anyhow::{Result, bail};

/// `selector,result,p1,p2,p3,p4,text` of the four handlers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub selector: i32,
    pub result: i32,
    pub p: [i32; 4],
}

impl Command {
    pub fn parse<'a>(selector: i32, mut fields: impl Iterator<Item = &'a [u8]>) -> Result<Command> {
        let mut n = || -> Result<i32> {
            let f = fields.next().unwrap_or_default();
            if f.is_empty() {
                return Ok(0);
            }
            // The late calcExpression is not ported; admit scalar integers.
            match std::str::from_utf8(f).ok().and_then(|s| s.parse::<i32>().ok()) {
                Some(v) => Ok(v),
                None if f.starts_with(b"0x") => Ok(crate::native_numbers::integer2011(f)),
                None => bail!("unverified ExHibit action {selector} expression"),
            }
        };
        let result = n()?;
        Ok(Command { selector, result, p: [n()?, n()?, n()?, n()?] })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextState {
    pub style: u32,
    pub alignment_field: i32,
    pub resident_byte: bool,
    pub glyph_margins: [i32; 4],
    pub character_sections: Option<Box<[i32; 256]>>,
}

impl Default for TextState {
    fn default() -> Self {
        TextState {
            style: 0,
            alignment_field: 4,
            resident_byte: false,
            glyph_margins: [0; 4],
            character_sections: None,
        }
    }
}

impl TextState {
    pub fn remove_kagi(&self) -> bool {
        self.style & 1 != 0
    }
    pub fn remove_yama(&self) -> bool {
        self.style & 2 != 0
    }
    pub fn remove_bracket(&self) -> bool {
        self.style & 4 != 0
    }
    pub fn disable_added_period(&self) -> bool {
        self.style & 0x80 != 0
    }

    /// Runs one handler; the result register receives what mode 1 of 349
    /// reads.
    pub fn apply(&mut self, c: &Command, registers: &mut Registers) -> Result<()> {
        let [p1, p2, p3, p4] = c.p;
        match (c.selector, p1) {
            (117, 0) => self.style = p2 as u32,
            (117, 1) => self.alignment_field = p2.max(0),
            (117, 3) => self.resident_byte = if p2 >= 0 { p2 != 0 } else { !self.resident_byte },
            (117, 2 | 9) => bail!("unsupported ExHibit action 117 mode {p1}"),
            (117, _) => {}
            (118, _) => self.glyph_margins = [p1, p2, p3, p4],
            (286, 0) => match p2 {
                0 => self.character_sections = Some(Box::new([0; 256])),
                1 => self.character_sections = None,
                _ => {}
            },
            (286, 1) => {
                if let Some(table) = &mut self.character_sections {
                    if let Ok(i) = usize::try_from(p3) {
                        if i <= 0xff {
                            match p2 {
                                0 => table[i] = p4,
                                1 => table[i] = 0,
                                _ => {}
                            }
                        }
                    }
                }
            }
            (286, _) => {}
            (349, 0 | 1) => {
                let shift = match p2 {
                    0 => 8,
                    1 => 12,
                    _ => return Ok(()),
                };
                let s23 = registers.read(Value::System(23))?;
                if p1 == 0 {
                    let v = (s23 & !(7 << shift)) | ((p3 & 7) << shift);
                    registers.set_system(23, v)?;
                } else if c.result >= 0 {
                    registers.set_normal(c.result, (s23 >> shift) & 7)?;
                }
            }
            (349, 2) => bail!("unsupported ExHibit action 349 message-area colour sections"),
            (349, _) => {}
            (s, _) => bail!("unsupported ExHibit late text action {s}"),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(csv: &str) -> Command {
        let mut f = csv.as_bytes().split(|b| *b == b',');
        let s = std::str::from_utf8(f.next().unwrap()).unwrap().parse().unwrap();
        Command::parse(s, f).unwrap()
    }

    #[test]
    fn installed_definition_calls() -> Result<()> {
        let mut regs = crate::native_state_tests::fresh(3)?;
        regs.set_system(23, 0x7fff)?;
        let mut t = TextState::default();
        for c in [
            "118,-1,6,2,2,2,*",
            "117,-1,0,0x0087,0,0,*",
            "286,-1,0,0,0,0,*",
            "286,-1,1,0,4,1,*",
            "286,-1,1,0,3,6,*",
            "286,-1,1,0,11,5,*",
            "349,-1,0,1,0,0,*",
        ] {
            t.apply(&cmd(c), &mut regs)?;
        }
        assert_eq!(t.glyph_margins, [6, 2, 2, 2]);
        assert!(t.remove_kagi() && t.remove_yama() && t.remove_bracket() && t.disable_added_period());
        let table = t.character_sections.as_ref().unwrap();
        assert_eq!((table[3], table[4], table[11], table[5]), (6, 1, 5, 0));
        assert_eq!(regs.read(Value::System(23))?, 0x7fff & !0x7000);
        Ok(())
    }

    #[test]
    fn modes_follow_the_native_branches() -> Result<()> {
        let mut regs = crate::native_state_tests::fresh(3)?;
        let mut t = TextState::default();
        // No table: entries are ignored; out-of-range indices are ignored.
        t.apply(&cmd("286,-1,1,0,4,1,*"), &mut regs)?;
        assert!(t.character_sections.is_none());
        t.apply(&cmd("286,-1,0,0,0,0,*"), &mut regs)?;
        t.apply(&cmd("286,-1,1,0,256,9,*"), &mut regs)?;
        t.apply(&cmd("286,-1,1,0,7,9,*"), &mut regs)?;
        t.apply(&cmd("286,-1,1,1,7,9,*"), &mut regs)?;
        assert!(t.character_sections.as_ref().unwrap().iter().all(|v| *v == 0));
        t.apply(&cmd("286,-1,0,1,0,0,*"), &mut regs)?;
        assert!(t.character_sections.is_none());
        t.apply(&cmd("117,-1,1,-5,0,0,*"), &mut regs)?;
        assert_eq!(t.alignment_field, 0);
        t.apply(&cmd("117,-1,3,-1,0,0,*"), &mut regs)?;
        t.apply(&cmd("117,-1,3,-1,0,0,*"), &mut regs)?;
        t.apply(&cmd("117,-1,3,-1,0,0,*"), &mut regs)?;
        assert!(t.resident_byte);
        assert!(t.apply(&cmd("117,-1,9,1,0,0,x"), &mut regs).is_err());
        t.apply(&cmd("349,-1,0,0,5,0,*"), &mut regs)?;
        t.apply(&cmd("349,4,1,0,0,0,*"), &mut regs)?;
        assert_eq!(regs.read(Value::Local(4))?, 5);
        Ok(())
    }
}
