//! The native deadline survives a suspended WebView. Never hold this mutex
//! over I/O, IPC, credential checks or a wait for the vault session.
use super::{AppHandle, Bridge};
use std::time::{Duration, Instant, SystemTime};
use vault_core::BackgroundSettings;

#[derive(Clone, Copy)]
struct Start {
    monotonic: Instant,
    wall: SystemTime,
}

impl Start {
    fn now() -> Self {
        Self {
            monotonic: Instant::now(),
            wall: SystemTime::now(),
        }
    }

    fn elapsed(self, now: Self) -> Duration {
        now.monotonic
            .saturating_duration_since(self.monotonic)
            .max(now.wall.duration_since(self.wall).unwrap_or_default())
    }
}

pub(super) enum Event {
    Leave,
    Return,
    Tick,
}

#[derive(Default)]
pub(super) struct Background {
    settings: Option<BackgroundSettings>,
    since: Option<Start>,
}

impl Background {
    pub(super) fn reset(&mut self, settings: Option<BackgroundSettings>) {
        self.settings = settings;
        self.since = None;
    }

    pub(super) fn away(&self) -> bool {
        self.since.is_some()
    }

    fn due(&self, now: Start) -> bool {
        self.since.is_some_and(|start| {
            let seconds = self.settings.map_or(0, |s| s.lock_seconds);
            start.elapsed(now) >= Duration::from_secs(seconds.into())
        })
    }

    pub(super) fn expired(&self) -> bool {
        self.due(Start::now())
    }

    fn update(&mut self, event: Event, now: Start) -> bool {
        if matches!(event, Event::Leave) {
            self.since.get_or_insert(now);
        }
        // An overdue resume must revoke, even if the worker never ran.
        if self.due(now) {
            return true;
        }
        if matches!(event, Event::Return) {
            self.since = None;
        }
        false
    }
}

impl Bridge {
    pub(super) fn lifecycle(&self, app: &AppHandle, event: Event) {
        let leaving = matches!(event, Event::Leave);
        let lock = {
            let mut policy = self.background.lock().unwrap();
            if policy.update(event, Start::now()) {
                // Serialize revocation with return, unlock and manual lock. A
                // late tick from a previous session cannot lock the next one.
                Some(self.revoke_locked(&mut policy))
            } else {
                None
            }
        };
        if let Some(epoch) = lock {
            self.finish_lock(app, epoch);
        } else if leaving {
            self.blur();
        }
    }

    pub(super) fn blur(&self) {
        let keep = self
            .background
            .lock()
            .unwrap()
            .settings
            .is_some_and(|s| !s.hide_password);
        self.invalidate_view(keep);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn later(start: Start, millis: u64) -> Start {
        let elapsed = Duration::from_millis(millis);
        Start {
            monotonic: start.monotonic + elapsed,
            wall: start.wall + elapsed,
        }
    }

    #[test]
    fn duplicate_leave_never_extends_a_deadline_and_return_is_inclusive() {
        let t = Start::now();
        let mut policy = Background::default();
        for seconds in [0, 15, 30, 60, 120, 300] {
            policy.reset(Some(BackgroundSettings {
                lock_seconds: seconds,
                hide_password: false,
            }));
            assert_eq!(policy.update(Event::Leave, t), seconds == 0);
            if seconds == 0 {
                continue;
            }
            let limit = u64::from(seconds) * 1000;
            assert!(!policy.update(Event::Leave, later(t, limit - 1)));
            assert!(policy.update(Event::Return, later(t, limit)));
            assert!(policy.away());
        }
    }

    #[test]
    fn early_return_cancels_only_this_absence_and_lock_resets_the_timer() {
        let t = Start::now();
        let mut policy = Background::default();
        policy.reset(Some(BackgroundSettings::default()));
        assert!(!policy.update(Event::Leave, t));
        assert!(!policy.update(Event::Return, later(t, 29999)));
        assert!(!policy.update(Event::Tick, later(t, 30000)));
        assert!(!policy.update(Event::Leave, later(t, 31000)));
        assert!(policy.update(Event::Tick, later(t, 61000)));
        policy.reset(None);
        policy.reset(Some(BackgroundSettings::default()));
        assert!(!policy.update(Event::Tick, later(t, 62000)));
    }

    #[test]
    fn suspension_and_clock_changes_cannot_extend_a_session() {
        let t = Start::now();
        let mut policy = Background::default();
        policy.reset(Some(BackgroundSettings::default()));
        assert!(!policy.update(Event::Leave, t));
        assert!(policy.update(
            Event::Return,
            Start {
                wall: later(t, 30000).wall,
                ..t
            }
        ));
        assert!(policy.update(
            Event::Tick,
            Start {
                monotonic: later(t, 30000).monotonic,
                ..t
            }
        ));
    }
}
