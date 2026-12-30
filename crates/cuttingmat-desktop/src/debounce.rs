//! Trailing-edge event debouncer with bounded starvation wait.

use std::time::{Duration, Instant};

use crate::sync_engine::DisplayEvent;

/// Default trailing debounce quiet period (`250 ms`).
pub const DEFAULT_DEBOUNCE_WINDOW: Duration = Duration::from_millis(250);

/// Default upper bound on burst deferral (`1500 ms`) to prevent starvation.
pub const DEFAULT_MAX_DEBOUNCE_WAIT: Duration = Duration::from_millis(1500);

/// Coalesced burst ready to trigger a single reconciliation pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlushBatch {
    pub coalesced_count: usize,
    pub force_reapply: bool,
    pub shutdown: bool,
    pub last_event: DisplayEvent,
}

/// Coalesces burst display notifications using a trailing window and max-wait ceiling.
#[derive(Debug, Clone)]
pub struct TrailingDebouncer {
    trailing_window: Duration,
    max_wait: Duration,
    first_event_at: Option<Instant>,
    last_event_at: Option<Instant>,
    coalesced_count: usize,
    pending_force_reapply: bool,
    pending_shutdown: bool,
    pending_config_reload: bool,
    last_event: Option<DisplayEvent>,
}

impl Default for TrailingDebouncer {
    fn default() -> Self {
        Self::new(DEFAULT_DEBOUNCE_WINDOW, DEFAULT_MAX_DEBOUNCE_WAIT)
    }
}

impl TrailingDebouncer {
    /// Creates a new debouncer with the given trailing window and max wait ceiling.
    ///
    /// If `max_wait < trailing_window`, `max_wait` is clamped up to `trailing_window`.
    pub fn new(trailing_window: Duration, max_wait: Duration) -> Self {
        Self {
            trailing_window,
            max_wait: max_wait.max(trailing_window),
            first_event_at: None,
            last_event_at: None,
            coalesced_count: 0,
            pending_force_reapply: false,
            pending_shutdown: false,
            pending_config_reload: false,
            last_event: None,
        }
    }

    /// Records a newly arrived [`DisplayEvent`] at timestamp `now`.
    pub fn push(&mut self, event: DisplayEvent, now: Instant) {
        if self.first_event_at.is_none() {
            self.first_event_at = Some(now);
        }
        self.last_event_at = Some(now);
        self.coalesced_count = self.coalesced_count.saturating_add(1);
        if event == DisplayEvent::ForceReapply {
            self.pending_force_reapply = true;
        }
        if event == DisplayEvent::ConfigReloaded {
            self.pending_config_reload = true;
        }
        if event == DisplayEvent::Shutdown {
            self.pending_shutdown = true;
        }
        self.last_event = Some(event);
    }

    /// Returns whether at least one event is pending reconciliation.
    pub fn has_pending(&self) -> bool {
        self.last_event.is_some()
    }

    /// Returns whether a pending `ConfigReloaded` event was seen in the current batch.
    pub fn pending_config_reload(&self) -> bool {
        self.pending_config_reload
    }

    /// Returns the instant at which the pending batch must flush, or `None` if idle.
    pub fn next_deadline(&self) -> Option<Instant> {
        let first = self.first_event_at?;
        let last = self.last_event_at?;
        if self.pending_shutdown {
            return Some(last);
        }
        let trailing = last.checked_add(self.trailing_window).unwrap_or(last);
        let bounded = first.checked_add(self.max_wait).unwrap_or(first);
        Some(trailing.min(bounded))
    }

    /// Flushes and resets the pending batch if the deadline has been reached at `now`.
    pub fn poll_flush(&mut self, now: Instant) -> Option<FlushBatch> {
        let deadline = self.next_deadline()?;
        if !self.pending_shutdown && now < deadline {
            return None;
        }
        Some(self.force_flush())
    }

    /// Drains all pending state immediately, returning the coalesced batch.
    pub fn force_flush(&mut self) -> FlushBatch {
        let batch = FlushBatch {
            coalesced_count: self.coalesced_count,
            force_reapply: self.pending_force_reapply,
            shutdown: self.pending_shutdown,
            last_event: self.last_event.unwrap_or(DisplayEvent::DisplayChanged),
        };
        self.first_event_at = None;
        self.last_event_at = None;
        self.coalesced_count = 0;
        self.pending_force_reapply = false;
        self.pending_shutdown = false;
        self.pending_config_reload = false;
        self.last_event = None;
        batch
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coalesces_burst_events_into_single_trailing_flush() {
        let mut debouncer =
            TrailingDebouncer::new(Duration::from_millis(250), Duration::from_millis(1500));
        let t0 = Instant::now();

        for i in 0..6 {
            let at = t0 + Duration::from_millis(i * 30);
            debouncer.push(DisplayEvent::DisplayChanged, at);
            assert!(debouncer.poll_flush(at).is_none());
        }

        let last_event_at = t0 + Duration::from_millis(150);
        assert!(debouncer
            .poll_flush(last_event_at + Duration::from_millis(249))
            .is_none());

        let batch = debouncer
            .poll_flush(last_event_at + Duration::from_millis(250))
            .expect("expected flush after 250ms trailing window");
        assert_eq!(batch.coalesced_count, 6);
        assert!(!batch.force_reapply);
        assert!(!batch.shutdown);
        assert_eq!(batch.last_event, DisplayEvent::DisplayChanged);
        assert!(!debouncer.has_pending());
        assert!(debouncer.next_deadline().is_none());
    }

    #[test]
    fn enforces_max_starvation_wait_bound() {
        let mut debouncer =
            TrailingDebouncer::new(Duration::from_millis(250), Duration::from_millis(1500));
        let t0 = Instant::now();

        for step in 0..10 {
            let at = t0 + Duration::from_millis(step * 150);
            debouncer.push(DisplayEvent::DisplayChanged, at);
            if at < t0 + Duration::from_millis(1500) {
                assert!(debouncer.poll_flush(at).is_none());
            }
        }

        // At t0 + 1500ms, max wait fires even though last push was at t0 + 1350ms.
        let batch = debouncer
            .poll_flush(t0 + Duration::from_millis(1500))
            .expect("expected max-wait flush at 1500ms");
        assert_eq!(batch.coalesced_count, 10);
    }

    #[test]
    fn preserves_force_reapply_and_flushes_shutdown_immediately() {
        let mut debouncer = TrailingDebouncer::default();
        let t0 = Instant::now();

        debouncer.push(DisplayEvent::ForceReapply, t0);
        debouncer.push(DisplayEvent::DisplayChanged, t0 + Duration::from_millis(20));
        assert!(debouncer
            .poll_flush(t0 + Duration::from_millis(50))
            .is_none());

        let batch = debouncer
            .poll_flush(t0 + Duration::from_millis(270))
            .expect("expected flush");
        assert!(batch.force_reapply);
        assert_eq!(batch.coalesced_count, 2);

        debouncer.push(DisplayEvent::DisplayChanged, t0 + Duration::from_secs(1));
        debouncer.push(DisplayEvent::Shutdown, t0 + Duration::from_secs(1));
        let shutdown_batch = debouncer
            .poll_flush(t0 + Duration::from_secs(1))
            .expect("shutdown must flush immediately");
        assert!(shutdown_batch.shutdown);
        assert_eq!(shutdown_batch.coalesced_count, 2);
    }
}
