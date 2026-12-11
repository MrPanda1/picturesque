//! Reading decisions from XMP sidecars other tools wrote (ADR-0009).

use std::path::Path;

use picturesque_core::decision::Decision;

pub trait SidecarStore: Send + Sync {
    /// The decision recorded in a sidecar by any tool; `None` if it has none.
    fn read(&self, path: &Path) -> Result<Option<Decision>, String>;
}
