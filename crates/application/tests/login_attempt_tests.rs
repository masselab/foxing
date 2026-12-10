use application::{LoginAttemptLimiter, LoginAttemptPolicy};
use chrono::{DateTime, Duration, TimeZone, Utc};
use domain::DomainError;

const POLICY: LoginAttemptPolicy = LoginAttemptPolicy {
    max_failures: 3,
    window: Duration::minutes(10),
    lockout: Duration::minutes(5),
    max_tracked_usernames: 2,
};

fn start() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 9, 30, 12, 0, 0).unwrap()
}

fn fail_times(limiter: &LoginAttemptLimiter, username: &str, at: DateTime<Utc>, times: u32) {
    for _ in 0..times {
        limiter.begin_attempt(username, at).unwrap();
    }
}

fn retry_after(outcome: Result<(), DomainError>) -> Option<u64> {
    match outcome {
        Err(DomainError::TooManyAttempts {
            retry_after_seconds,
        }) => Some(retry_after_seconds),
        _ => None,
    }
}

#[test]
fn locks_after_the_maximum_number_of_failures_and_reports_the_remaining_wait() {
    let limiter = LoginAttemptLimiter::new(POLICY);
    fail_times(&limiter, "alice", start(), 2);
    assert!(limiter.begin_attempt("alice", start()).is_ok());
    assert_eq!(
        retry_after(limiter.begin_attempt("alice", start())),
        Some(300)
    );
    assert_eq!(
        retry_after(limiter.begin_attempt(
            "alice",
            start() + Duration::seconds(299) + Duration::milliseconds(500)
        )),
        Some(1)
    );
}

#[test]
fn lockout_expires_after_the_lockout_duration() {
    let limiter = LoginAttemptLimiter::new(POLICY);
    fail_times(&limiter, "alice", start(), 3);
    assert!(limiter
        .begin_attempt("alice", start() + POLICY.lockout)
        .is_ok());
    assert!(limiter
        .begin_attempt("alice", start() + POLICY.lockout)
        .is_ok());
}

#[test]
fn failures_older_than_the_window_are_forgotten() {
    let limiter = LoginAttemptLimiter::new(POLICY);
    fail_times(&limiter, "alice", start(), 2);
    fail_times(&limiter, "alice", start() + POLICY.window, 2);
    assert!(limiter
        .begin_attempt("alice", start() + POLICY.window)
        .is_ok());
    assert!(retry_after(limiter.begin_attempt("alice", start() + POLICY.window)).is_some());
}

#[test]
fn usernames_are_throttled_case_insensitively_and_independently() {
    let limiter = LoginAttemptLimiter::new(POLICY);
    fail_times(&limiter, " Alice ", start(), 3);
    assert!(retry_after(limiter.begin_attempt("alice", start())).is_some());
    assert!(limiter.begin_attempt("bob", start()).is_ok());
}

#[test]
fn success_clears_the_failure_count() {
    let limiter = LoginAttemptLimiter::new(POLICY);
    fail_times(&limiter, "alice", start(), 2);
    limiter.record_success("alice").unwrap();
    fail_times(&limiter, "alice", start(), 2);
    assert!(limiter.begin_attempt("alice", start()).is_ok());
    assert!(retry_after(limiter.begin_attempt("alice", start())).is_some());
}

#[test]
fn flooding_unlocked_usernames_never_lifts_an_existing_lock() {
    let limiter = LoginAttemptLimiter::new(POLICY);
    fail_times(&limiter, "victim", start(), 3);
    for junk in 0..50 {
        fail_times(
            &limiter,
            &format!("junk-{junk}"),
            start() + Duration::seconds(1),
            1,
        );
    }
    assert!(retry_after(limiter.begin_attempt("victim", start() + Duration::seconds(2))).is_some());
}

#[test]
fn when_every_tracked_username_is_locked_the_newest_lock_is_evicted_first() {
    let limiter = LoginAttemptLimiter::new(POLICY);
    fail_times(&limiter, "victim", start(), 3);
    fail_times(&limiter, "attacker-1", start() + Duration::seconds(1), 3);
    fail_times(&limiter, "attacker-2", start() + Duration::seconds(2), 3);
    let now = start() + Duration::seconds(3);
    assert!(retry_after(limiter.begin_attempt("victim", now)).is_some());
    assert!(retry_after(limiter.begin_attempt("attacker-2", now)).is_some());
    assert!(limiter.begin_attempt("attacker-1", now).is_ok());
}
