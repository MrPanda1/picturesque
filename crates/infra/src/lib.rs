//! Picturesque infrastructure: implementations of the ports defined in
//! `picturesque-app` (catalog, decoding, folder watching,
//! file system).
//!
//! Types from native libraries and frameworks stay inside this crate.

pub mod catalog;
pub mod fs;
pub mod images;
pub mod instance;
pub mod metadata;
pub mod sessions;
pub mod watcher;
