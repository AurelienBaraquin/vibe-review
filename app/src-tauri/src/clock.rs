//! The session clock: seconds since the review started, **paused time excluded**.
//!
//! The WAV writer drops audio while paused, so this clock and the audio
//! timeline stay identical and word timestamps line up with events.

use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy)]
pub struct SessionClock {
    started: Instant,
    paused_total: Duration,
    paused_at: Option<Instant>,
}

impl SessionClock {
    pub fn start(now: Instant) -> Self {
        Self {
            started: now,
            paused_total: Duration::ZERO,
            paused_at: None,
        }
    }

    /// Identifies a session (used by the pill ticker).
    pub fn started(&self) -> Instant {
        self.started
    }

    pub fn is_paused(&self) -> bool {
        self.paused_at.is_some()
    }

    pub fn elapsed_at(&self, now: Instant) -> f64 {
        let end = self.paused_at.unwrap_or(now);
        end.saturating_duration_since(self.started)
            .saturating_sub(self.paused_total)
            .as_secs_f64()
    }

    pub fn elapsed(&self) -> f64 {
        self.elapsed_at(Instant::now())
    }

    /// Returns false if already paused.
    pub fn pause_at(&mut self, now: Instant) -> bool {
        if self.paused_at.is_some() {
            return false;
        }
        self.paused_at = Some(now);
        true
    }

    /// Returns false if not paused.
    pub fn resume_at(&mut self, now: Instant) -> bool {
        let Some(at) = self.paused_at.take() else {
            return false;
        };
        self.paused_total += now.saturating_duration_since(at);
        true
    }

    pub fn pause(&mut self) -> bool {
        self.pause_at(Instant::now())
    }

    pub fn resume(&mut self) -> bool {
        self.resume_at(Instant::now())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(secs: f64) -> Duration {
        Duration::from_secs_f64(secs)
    }

    #[test]
    fn paused_time_is_excluded() {
        let t0 = Instant::now();
        let mut c = SessionClock::start(t0);
        assert!((c.elapsed_at(t0 + s(2.0)) - 2.0).abs() < 1e-9);
        assert!(c.pause_at(t0 + s(2.0)));
        // Frozen while paused.
        assert!((c.elapsed_at(t0 + s(7.0)) - 2.0).abs() < 1e-9);
        assert!(c.resume_at(t0 + s(7.0)));
        assert!((c.elapsed_at(t0 + s(8.0)) - 3.0).abs() < 1e-9);
    }

    #[test]
    fn pause_and_resume_are_idempotent() {
        let t0 = Instant::now();
        let mut c = SessionClock::start(t0);
        assert!(!c.resume_at(t0 + s(1.0)));
        assert!(c.pause_at(t0 + s(1.0)));
        assert!(!c.pause_at(t0 + s(2.0))); // key auto-repeat
        assert!(c.resume_at(t0 + s(3.0)));
        assert!((c.elapsed_at(t0 + s(4.0)) - 2.0).abs() < 1e-9);
    }

    #[test]
    fn can_start_paused() {
        // Push-to-talk: the session starts paused.
        let t0 = Instant::now();
        let mut c = SessionClock::start(t0);
        c.pause_at(t0);
        c.resume_at(t0 + s(10.0));
        assert!((c.elapsed_at(t0 + s(11.5)) - 1.5).abs() < 1e-9);
    }
}
