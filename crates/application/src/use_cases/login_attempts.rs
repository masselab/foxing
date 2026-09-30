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

    pub fn ensure_allowed(&self, username: &str, now: DateTime<Utc>) -> Result<(), DomainError> {
        let windows = self.lock_windows()?;
        let locked_until = windows
            .get(&throttle_key(username))
            .and_then(|window| window.locked_until)
            .filter(|until| *until > now);
        match locked_until {
            Some(until) => Err(DomainError::TooManyAttempts {
                retry_after_seconds: seconds_until(now, until),
            }),
            None => Ok(()),
        }
    }

    pub fn record_failure(&self, username: &str, now: DateTime<Utc>) -> Result<(), DomainError> {
        let mut windows = self.lock_windows()?;
        let key = throttle_key(username);
        if !windows.contains_key(&key) && windows.len() >= self.policy.max_tracked_usernames {
            self.make_room(&mut windows, now);
        }
        let policy = self.policy;
        let window = windows
            .entry(key)
            .and_modify(|window| {
                if window.is_stale(&policy, now) {
                    *window = fresh_window(now);
                }
            })
            .or_insert_with(|| fresh_window(now));
        window.failures += 1;
        if window.failures >= policy.max_failures {
            window.locked_until = Some(now + policy.lockout);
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
        let oldest = windows
            .iter()
            .min_by_key(|(_, window)| window.first_failure)
            .map(|(key, _)| key.clone());
        if let Some(oldest) = oldest {
            windows.remove(&oldest);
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
