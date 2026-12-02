use super::*;

impl Runtime {
    pub(crate) fn globalization_find_string(
        &mut self,
        text: &[u16],
        pattern: &[u16],
        comparison: i32,
        last: bool,
    ) -> VmResult<i32> {
        if !(0..=5).contains(&comparison) {
            return Err(
                self.completion_parameter_error("System.ArgumentException", "comparisonType")
            );
        }
        if pattern.is_empty() {
            return Ok(if last { text.len() as i32 } else { 0 });
        }
        self.global_work(text.len().saturating_mul(pattern.len().max(1)))?;
        if comparison >= 4 {
            if pattern.len() > text.len() {
                return Ok(-1);
            }
            let mut match_at = None;
            if last {
                for index in (0..=text.len() - pattern.len()).rev() {
                    let slice = &text[index..index + pattern.len()];
                    if comparison == 4 && slice == pattern
                        || comparison == 5 && icu::compare_ordinal_ignore_case(slice, pattern)? == 0
                    {
                        match_at = Some(index);
                        break;
                    }
                }
            } else {
                for index in 0..=text.len() - pattern.len() {
                    let slice = &text[index..index + pattern.len()];
                    if comparison == 4 && slice == pattern
                        || comparison == 5 && icu::compare_ordinal_ignore_case(slice, pattern)? == 0
                    {
                        match_at = Some(index);
                        break;
                    }
                }
            }
            return Ok(match_at.map(|index| index as i32).unwrap_or(-1));
        }
        let culture = if comparison >= 2 {
            String::new()
        } else {
            self.globalization_current_name(false)?
        };
        Ok(icu::search::find(
            &culture,
            comparison & 1 != 0,
            text,
            pattern,
            last,
        )?)
    }
}
