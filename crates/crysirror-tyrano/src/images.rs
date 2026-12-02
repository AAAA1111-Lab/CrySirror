// SPDX-License-Identifier: MPL-2.0
//! Picture sizes (`img.naturalWidth`/`naturalHeight`) through the host's
//! image metadata service, cached per path.
use crate::files::Files;
use crysirror_core::service::ImageMetadata;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

pub struct Images {
    pub meta: Option<Arc<dyn ImageMetadata>>,
    pub files: Arc<Files>,
    cache: RefCell<HashMap<String, Option<[f32; 2]>>>,
}

impl Images {
    pub fn new(meta: Option<Arc<dyn ImageMetadata>>, files: Arc<Files>) -> Self {
        Images { meta, files, cache: RefCell::new(HashMap::new()) }
    }

    /// The natural size of a project-relative picture (None when missing).
    pub fn size(&self, src: &str) -> Option<[f32; 2]> {
        if let Some(v) = self.cache.borrow().get(src) {
            return *v;
        }
        let v = self.files.resolve(src).and_then(|p| self.meta.as_ref()?.size(&p).ok()).map(|[w, h]| [w as f32, h as f32]);
        self.cache.borrow_mut().insert(src.to_string(), v);
        v
    }
}
