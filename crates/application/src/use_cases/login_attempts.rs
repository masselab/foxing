use chrono::{DateTime, Duration, Utc};
use domain::DomainError;
use std::collections::HashMap;
use std::hash::Hash;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Mutex, MutexGuard};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoginAttemptPolicy {
    pub max_failures: u32,
    pub window: Duration,
    pub lockout: Duration,
    pub max_tracked_keys: usize,
}

impl LoginAttemptPolicy {
    pub const STANDARD: Self = Self {
        max_failures: 5,
        window: Duration::minutes(15),
        lockout: Duration::minutes(15),
        max_tracked_keys: 10_000,
    };

    pub const PER_CLIENT: Self = Self {
        max_failures: 20,
        window: Duration::minutes(15),
        lockout: Duration::minutes(15),
        max_tracked_keys: 50_000,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoginThrottlePolicy {
    pub per_username: LoginAttemptPolicy,
    pub per_client: LoginAttemptPolicy,
}

impl LoginThrottlePolicy {
    pub const STANDARD: Self = Self {
        per_username: LoginAttemptPolicy::STANDARD,
        per_client: LoginAttemptPolicy::PER_CLIENT,
    };
}

impl Default for LoginThrottlePolicy {
    fn default() -> Self {
        Self::STANDARD
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClientNetwork {
    V4(Ipv4Addr),
    V6Prefix(u64),
}

impl From<IpAddr> for ClientNetwork {
    fn from(address: IpAddr) -> Self {
        match address.to_canonical() {
            IpAddr::V4(v4) => Self::V4(v4),
            IpAddr::V6(v6) => {
                let [a, b, c, d, ..] = v6.segments();
                Self::V6Prefix(
                    (u64::from(a) << 48) | (u64::from(b) << 32) | (u64::from(c) << 16) | u64::from(d),
                )
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignInClient {
    Identified(ClientNetwork),
    Unidentified,
}

impl From<ClientNetwork> for SignInClient {
    fn from(network: ClientNetwork) -> Self {
        Self::Identified(network)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClientAdmission {
    Tracked(ClientNetwork),
    Untracked,
}

#[derive(Clone, Copy, Debug)]
struct FailureWindow {
    first_failure: DateTime<Utc>,
    failures: u32,
    locked_until: Option<DateTime<Utc>>,
}

impl FailureWindow {
    fn fresh(now: DateTime<Utc>) -> Self {
        Self {
            first_failure: now,
            failures: 0,
            locked_until: None,
        }
    }

    fn expiry(&self, policy: &LoginAttemptPolicy) -> DateTime<Utc> {
        self.locked_until
            .unwrap_or(self.first_failure + policy.window)
    }

    fn is_stale(&self, policy: &LoginAttemptPolicy, now: DateTime<Utc>) -> bool {
        now >= self.expiry(policy)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WhenFull {
    EvictLiveWindow,
    RefuseNewKey,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Admission {
    Tracked,
    Untracked,
}

struct WindowTable<K> {
    windows: HashMap<K, FailureWindow>,
    earliest_expiry: Option<DateTime<Utc>>,
    next_full_warning: Option<DateTime<Utc>>,
}

impl<K: Eq + Hash + Clone> WindowTable<K> {
    fn note_expiry(&mut self, expiry: DateTime<Utc>) {
        self.earliest_expiry = Some(self.earliest_expiry.map_or(expiry, |known| known.min(expiry)));
    }

    fn drop_stale(&mut self, policy: &LoginAttemptPolicy, now: DateTime<Utc>) {
        if self.earliest_expiry.is_some_and(|earliest| now < earliest) {
            return;
        }
        self.windows.retain(|_, window| !window.is_stale(policy, now));
        self.earliest_expiry = self.windows.values().map(|window| window.expiry(policy)).min();
    }

    fn evict_one_live_window(&mut self) {
        let oldest_unlocked = self
            .windows
            .iter()
            .filter(|(_, window)| window.locked_until.is_none())
            .min_by_key(|(_, window)| window.first_failure)
            .map(|(key, _)| key.clone());
        let newest_lock = || {
            self.windows
                .iter()
                .max_by_key(|(_, window)| window.locked_until)
                .map(|(key, _)| key.clone())
        };
        if let Some(evicted) = oldest_unlocked.or_else(newest_lock) {
            self.windows.remove(&evicted);
        }
    }

    fn warn_full(&mut self, policy: &LoginAttemptPolicy, now: DateTime<Utc>) {
        if self.next_full_warning.is_some_and(|next| now < next) {
            return;
        }
        self.next_full_warning = Some(now + policy.window);
        tracing::warn!(
            "Sign-in failures are tracked for {} client addresses already; new addresses are not limited per address until older windows expire",
            policy.max_tracked_keys
        );
    }
}

struct FailureWindows<K> {
    policy: LoginAttemptPolicy,
    when_full: WhenFull,
    table: Mutex<WindowTable<K>>,
}

impl<K: Eq + Hash + Clone> FailureWindows<K> {
    fn new(policy: LoginAttemptPolicy, when_full: WhenFull) -> Self {
        Self {
            policy,
            when_full,
            table: Mutex::new(WindowTable {
                windows: HashMap::new(),
                earliest_expiry: None,
                next_full_warning: None,
            }),
        }
    }

    fn begin(&self, key: K, now: DateTime<Utc>) -> Result<Admission, DomainError> {
        let policy = self.policy;
        let mut table = self.lock_table()?;
        if !table.windows.contains_key(&key) && table.windows.len() >= policy.max_tracked_keys {
            table.drop_stale(&policy, now);
            if table.windows.len() >= policy.max_tracked_keys {
                match self.when_full {
                    WhenFull::EvictLiveWindow => table.evict_one_live_window(),
                    WhenFull::RefuseNewKey => {
                        table.warn_full(&policy, now);
                        return Ok(Admission::Untracked);
                    }
                }
            }
        }
        let window = table.windows.entry(key).or_insert_with(|| FailureWindow::fresh(now));
        if window.is_stale(&policy, now) {
            *window = FailureWindow::fresh(now);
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
        let expiry = window.expiry(&policy);
        table.note_expiry(expiry);
        Ok(Admission::Tracked)
    }

    fn forgive(&self, key: &K) -> Result<(), DomainError> {
        let policy = self.policy;
        let mut table = self.lock_table()?;
        let Some(window) = table.windows.get_mut(key) else {
            return Ok(());
        };
        window.failures = window.failures.saturating_sub(1);
        if window.failures < policy.max_failures {
            window.locked_until = None;
        }
        let expiry = window.expiry(&policy);
        table.note_expiry(expiry);
        Ok(())
    }

    fn clear(&self, key: &K) -> Result<(), DomainError> {
        self.lock_table()?.windows.remove(key);
        Ok(())
    }

    fn lock_table(&self) -> Result<MutexGuard<'_, WindowTable<K>>, DomainError> {
        self.table
            .lock()
            .map_err(|_| DomainError::Internal("Login attempt registry is poisoned".to_string()))
    }
}

pub struct LoginAttemptLimiter {
    windows: FailureWindows<String>,
}

impl LoginAttemptLimiter {
    pub fn new(policy: LoginAttemptPolicy) -> Self {
        Self {
            windows: FailureWindows::new(policy, WhenFull::EvictLiveWindow),
        }
    }

    pub fn begin_attempt(&self, username: &str, now: DateTime<Utc>) -> Result<(), DomainError> {
        self.windows.begin(throttle_key(username), now).map(|_| ())
    }

    pub fn forgive_attempt(&self, username: &str) -> Result<(), DomainError> {
        self.windows.forgive(&throttle_key(username))
    }

    pub fn record_success(&self, username: &str) -> Result<(), DomainError> {
        self.windows.clear(&throttle_key(username))
    }
}

pub struct ClientAttemptLimiter {
    windows: FailureWindows<ClientNetwork>,
}

impl ClientAttemptLimiter {
    pub fn new(policy: LoginAttemptPolicy) -> Self {
        Self {
            windows: FailureWindows::new(policy, WhenFull::RefuseNewKey),
        }
    }

    pub fn begin_attempt(
        &self,
        client: ClientNetwork,
        now: DateTime<Utc>,
    ) -> Result<ClientAdmission, DomainError> {
        Ok(match self.windows.begin(client, now)? {
            Admission::Tracked => ClientAdmission::Tracked(client),
            Admission::Untracked => ClientAdmission::Untracked,
        })
    }

    pub fn begin_sign_in(&self, client: SignInClient, now: DateTime<Utc>) -> Result<ClientAdmission, DomainError> {
        match client {
            SignInClient::Identified(network) => self.begin_attempt(network, now),
            SignInClient::Unidentified => Ok(ClientAdmission::Untracked),
        }
    }

    pub fn forgive_attempt(&self, admission: ClientAdmission) -> Result<(), DomainError> {
        match admission {
            ClientAdmission::Tracked(client) => self.windows.forgive(&client),
            ClientAdmission::Untracked => Ok(()),
        }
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
