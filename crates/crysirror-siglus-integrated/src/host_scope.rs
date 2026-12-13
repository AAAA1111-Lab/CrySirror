// SPDX-License-Identifier: MPL-2.0
use std::{cell::RefCell, path::PathBuf};
#[derive(Clone)]
pub struct Scope {
    pub resource_root: PathBuf,
    pub user_root: PathBuf,
    pub font: Option<PathBuf>,
    pub font_face_index: u32,
    pub material: crate::native_assets::key_toml::KeyTomlConfig,
    /// Host system font in memory (console shared font), used after game and
    /// configured fonts. Never copied to storage.
    pub system_font: Option<&'static [u8]>,
}
thread_local! {static SCOPE:RefCell<Option<Scope>>=const {RefCell::new(None)};}
pub fn install(scope: Scope) {
    SCOPE.with(|s| *s.borrow_mut() = Some(scope));
}
pub fn user_root() -> Option<PathBuf> {
    SCOPE.with(|s| s.borrow().as_ref().map(|s| s.user_root.clone()))
}
pub fn font() -> Option<PathBuf> {
    SCOPE.with(|s| s.borrow().as_ref().and_then(|s| s.font.clone()))
}
pub fn material() -> Option<crate::native_assets::key_toml::KeyTomlConfig> {
    SCOPE.with(|s| s.borrow().as_ref().map(|s| s.material.clone()))
}
pub fn admit_read(path: &std::path::Path) -> anyhow::Result<()> {
    SCOPE.with(|scope| {
        if let Some(scope) = scope.borrow().as_ref() {
            let path = crate::native_vm::resource::fs::canonicalize(path)?;
            anyhow::ensure!(
                path.starts_with(&scope.resource_root)
                    || path.starts_with(&scope.user_root)
                    || scope.font.as_ref().is_some_and(|font| font == &path),
                "Siglus resource escapes its host roots"
            );
        }
        Ok(())
    })
}

pub fn system_font() -> Option<&'static [u8]> {
    SCOPE.with(|s| s.borrow().as_ref().and_then(|s| s.system_font))
}

pub fn font_face_index() -> u32 {
    SCOPE.with(|s| s.borrow().as_ref().map_or(0, |s| s.font_face_index))
}

#[cfg(test)]
pub(crate) fn with_system_font<T>(font: &'static [u8], run: impl FnOnce() -> T) -> T {
    struct Restore(Option<Scope>);
    impl Drop for Restore {
        fn drop(&mut self) {
            SCOPE.with(|scope| scope.replace(self.0.take()));
        }
    }
    let root = std::env::temp_dir().canonicalize().unwrap();
    let _restore = Restore(SCOPE.with(|scope| {
        scope.replace(Some(Scope {
            resource_root: root.clone(),
            user_root: root,
            font: None,
            font_face_index: 0,
            material: Default::default(),
            system_font: Some(font),
        }))
    }));
    run()
}
