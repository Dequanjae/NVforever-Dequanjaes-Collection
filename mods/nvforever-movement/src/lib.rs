// SPDX-License-Identifier: GPL-3.0-only
//! Pure controller; host collision remains authoritative for ordinary locomotion.
pub mod animation;
pub mod controller;
#[cfg(target_arch = "wasm32")]
mod host;
#[cfg(target_arch = "wasm32")]
mod presentation;
pub mod settings;
