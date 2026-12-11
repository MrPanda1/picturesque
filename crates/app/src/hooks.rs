//! Reactions to events: background work that follows other work.

use std::sync::{Arc, OnceLock};

use crate::analysis::AnalysisService;
use crate::ports::events::{AppEvent, EventSink};
use crate::series::SeriesService;

/// Forwards events to the UI and starts follow-up work:
///
/// - a photo was analyzed: recompute series (debounced).
///
/// Services are set after construction because they emit through this
/// sink themselves.
pub struct EventHooks {
    pub inner: Arc<dyn EventSink>,
    pub analysis: OnceLock<Arc<AnalysisService>>,
    pub series: OnceLock<Arc<SeriesService>>,
}

impl EventHooks {
    pub fn new(inner: Arc<dyn EventSink>) -> Self {
        Self {
            inner,
            analysis: OnceLock::new(),
            series: OnceLock::new(),
        }
    }
}

impl std::fmt::Debug for EventHooks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EventHooks").finish_non_exhaustive()
    }
}

impl EventSink for EventHooks {
    fn emit(&self, event: &AppEvent) {
        self.inner.emit(event);
        match event {
            AppEvent::AnalysisProgress(_) => {
                if let Some(series) = self.series.get() {
                    series.notify();
                }
            }
            AppEvent::SeriesChanged(_)
            | AppEvent::ExportProgress(_)
            | AppEvent::OriginalsProgress(_)
            | AppEvent::PipelineProgress(_)
            | AppEvent::SidecarProgress(_) => {}
        }
    }
}
