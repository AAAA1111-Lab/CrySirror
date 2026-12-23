// Copyright (c) 2026 CrySirror contributors.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. A copy is available at https://mozilla.org/MPL/2.0/.
//! Existence and listing for plugin storage media (`var://`, `mem://`,
//! `zip://`, `psb://`). Reads and writes go through the runtime's
//! storage-media hook; these are the `iTVPStorageMedia` queries
//! (`CheckExistentStorage`, `GetListAt`) that the hook does not carry.
use crate::natives::Rt;
use crysirror_tjs2::Result;

/// `Some(exists)` when `name` belongs to a plugin medium.
pub(crate) fn exists(rt: &mut Rt, name: &str) -> Option<Result<bool>> {
    if crate::varfile_plugin::is_uri(name) {
        Some(crate::varfile_plugin::exists(rt, name))
    } else if crate::memfile_plugin::is_uri(name) {
        Some(crate::memfile_plugin::exists(rt, name))
    } else if crate::minizip_plugin::is_uri(name) {
        Some(crate::minizip_plugin::exists(rt, name))
    } else if crate::psbfile_plugin::is_uri(name) {
        Some(crate::psbfile_plugin::exists(rt, name))
    } else {
        None
    }
}

/// `Some(names)` when directory `name` belongs to a plugin medium.
pub(crate) fn list(rt: &mut Rt, name: &str) -> Option<Result<Vec<String>>> {
    if crate::varfile_plugin::is_uri(name) {
        Some(crate::varfile_plugin::list(rt, name))
    } else if crate::memfile_plugin::is_uri(name) {
        Some(crate::memfile_plugin::list(rt, name))
    } else if crate::minizip_plugin::is_uri(name) {
        Some(crate::minizip_plugin::list(rt, name))
    } else {
        None
    }
}

/// Whether `name` is read by the generic encoded-image path of its medium.
pub(crate) fn decodes_images(name: &str) -> bool {
    crate::varfile_plugin::is_uri(name) || crate::memfile_plugin::is_uri(name) || crate::minizip_plugin::is_uri(name)
}
