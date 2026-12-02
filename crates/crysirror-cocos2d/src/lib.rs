// SPDX-License-Identifier: MPL-2.0
//! cocos2d in adopt mode: the engine semantics of cocos2d-x, cocos2d-js and
//! cocos2d-html5 implemented over CrySirror services, with one API profile
//! per upstream release (see README.md).
pub mod action;
pub mod adapter;
pub mod files;
pub mod plist;
pub mod math;
pub mod node;
pub mod js;
pub mod lua;
pub mod profile;
pub mod rt;
pub mod scripts;
pub mod scheduler;
pub mod tween;
pub mod xml;
