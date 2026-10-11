use chrono::{DateTime, Duration, Utc};
use domain::DomainError;
use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoginAttemptPolicy {
    pub max_failures: u32,
    pub window: Duration,
    pub lockout: Duration,
    pub max_tracked_usernames: usize,
}

impl LoginAttemptPolicy {
    pub const STANDARD: Self = Self {
        max_failures: 5,
        window: Duration::minutes(15),
        lockout: Duration::minutes(15),
        max_tracked_usernames: 10_000,
    };
}

#[derive(Clone, Copy, Debug)]
struct FailureWindow {
    first_failure: DateTime<Utc>,
    failures: u32,
    locked_until: Option<DateTime<Utc>>,
}

impl FailureWindow {
    fn is_stale(&self, policy: &LoginAttemptPolicy, now: DateTime<Utc>) -> bool {
        match self.locked_until {
            Some(until) => now >= until,
            None => now - self.first_failure >= policy.window,
        }
    }
}

pub struct LoginAttemptLimiter {
    policy: LoginAttemptPolicy,
    windows: Mutex<HashMap<String, FailureWindow>>,
}

impl LoginAttemptLimiter {
    pub fn new(policy: LoginAttemptPolicy) -> Self {
        Self {
            policy,
            windows: Mutex::new(HashMap::new()),
        }
    }

    pub fn begin_attempt(&self, username: &str, now: DateTime<Utc>) -> Result<(), DomainError> {
        let mut windows = self.lock_windows()?;
        let key = throttle_key(username);
        if !windows.contains_key(&key) && windows.len() >= self.policy.max_tracked_usernames {
            self.make_room(&mut windows, now);
        }
        let policy = self.policy;
        let window = windows.entry(key).or_insert_with(|| fresh_window(now));
        if window.is_stale(&policy, now) {
            *window = fresh_window(now);
        }
        if let Some(until) = window.locked_until {
            return Err(DomainError::TooManyAttempts {
                retry_after_seconds: seconds_until(now, until),
            });
        }
        window.failures += 1;
        if window.failures >= policy.max_failures {
            window.locked_until = Some(now + policy.lockout);
        }
        Ok(())
    }

    pub fn forgive_attempt(&self, username: &str) -> Result<(), DomainError> {
        let mut windows = self.lock_windows()?;
        if let Some(window) = windows.get_mut(&throttle_key(username)) {
            window.failures = window.failures.saturating_sub(1);
            if window.failures < self.policy.max_failures {
                window.locked_until = None;
            }
        }
        Ok(())
    }

    pub fn record_success(&self, username: &str) -> Result<(), DomainError> {
        self.lock_windows()?.remove(&throttle_key(username));
        Ok(())
    }

    fn make_room(&self, windows: &mut HashMap<String, FailureWindow>, now: DateTime<Utc>) {
        windows.retain(|_, window| !window.is_stale(&self.policy, now));
        if windows.len() < self.policy.max_tracked_usernames {
            return;
        }
        let oldest_unlocked = windows
            .iter()
            .filter(|(_, window)| window.locked_until.is_none())
            .min_by_key(|(_, window)| window.first_failure)
            .map(|(key, _)| key.clone());
        let newest_lock = || {
            windows
                .iter()
                .max_by_key(|(_, window)| window.locked_until)
                .map(|(key, _)| key.clone())
        };
        if let Some(evicted) = oldest_unlocked.or_else(newest_lock) {
            windows.remove(&evicted);
        }
    }

    fn lock_windows(
        &self,
    ) -> Result<std::sync::MutexGuard<'_, HashMap<String, FailureWindow>>, DomainError> {
        self.windows
            .lock()
            .map_err(|_| DomainError::Internal("Login attempt registry is poisoned".to_string()))
    }
}

fn fresh_window(now: DateTime<Utc>) -> FailureWindow {
    FailureWindow {
        first_failure: now,
        failures: 0,
        locked_until: None,
    }
}

fn throttle_key(username: &str) -> String {
    username.trim().to_lowercase()
}

fn seconds_until(now: DateTime<Utc>, until: DateTime<Utc>) -> u64 {
    (until - now)
        .num_milliseconds()
        .max(0)
        .unsigned_abs()
        .div_ceil(1000)
}
