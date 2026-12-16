use super::{HashMap, TypeName};

// Primitives and the initial run of synthetic types use small domain-local
// tokens. Bound the direct index so repeated assembly load/unload does not
// leave a vector proportional to the lifetime token count.
const DIRECT_END: u32 = 4096;

#[derive(Default)]
pub(super) struct BuiltinNames {
    direct: Vec<Option<TypeName>>,
    overflow: HashMap<u32, TypeName>,
}

impl BuiltinNames {
    #[inline]
    pub(super) fn get(&self, token: &u32) -> Option<&TypeName> {
        if *token < DIRECT_END {
            self.direct.get(*token as usize)?.as_ref()
        } else {
            self.overflow.get(token)
        }
    }

    pub(super) fn contains_key(&self, token: &u32) -> bool {
        self.get(token).is_some()
    }

    pub(super) fn insert(&mut self, token: u32, name: TypeName) {
        if token < DIRECT_END {
            let index = token as usize;
            if self.direct.len() <= index {
                self.direct.resize(index + 1, None);
            }
            self.direct[index] = Some(name);
        } else {
            self.overflow.insert(token, name);
        }
    }

    pub(super) fn remove(&mut self, token: &u32) {
        if *token < DIRECT_END {
            if let Some(slot) = self.direct.get_mut(*token as usize) {
                *slot = None;
            }
        } else {
            self.overflow.remove(token);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sparse_and_reclaimed_names_do_not_alias() {
        let mut names = BuiltinNames::default();
        for token in [8, DIRECT_END - 1, DIRECT_END, u32::MAX] {
            assert!(names.get(&token).is_none());
            names.insert(token, "Old".into());
            names.remove(&token);
            assert!(!names.contains_key(&token));
            names.insert(token, "Current".into());
            assert!(names.get(&token).is_some_and(|v| v == "Current"));
        }
        assert_eq!(names.direct.len(), DIRECT_END as usize);
        assert!(names.get(&15).is_none());
    }
}
