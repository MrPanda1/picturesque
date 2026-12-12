//! Picturesque use cases and the ports they depend on.
//!
//! Commands exposed to the UI are defined here so that every transport
//! (Tauri IPC, development HTTP) shares one definition.

#![forbid(unsafe_code)]

pub mod analysis;
pub mod api;
pub mod hooks;
pub mod info;
pub mod library;
pub mod pipeline;
pub mod ports;
pub mod routing;
pub mod scan;
pub mod series;
pub mod sessions;
pub mod settings;
pub mod stats;
pub mod thumbnails;
pub mod work;

#[cfg(test)]
mod testing;
