//! Picturesque use cases and the ports they depend on.
//!
//! Commands exposed to the UI are defined here so that every transport
//! (Tauri IPC, development HTTP) shares one definition.

#![forbid(unsafe_code)]

pub mod analysis;
pub mod api;
pub mod clear;
pub mod export;
pub mod finish;
pub mod hooks;
pub mod info;
pub mod library;
pub mod originals;
pub mod pipeline;
pub mod ports;
pub mod rejects;
pub mod scan;
pub mod series;
pub mod sessions;
pub mod settings;
pub mod sidecars;
pub mod stats;
pub mod templates;
pub mod thumbnails;
pub mod work;

#[cfg(test)]
mod testing;
