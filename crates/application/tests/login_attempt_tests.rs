use application::{ClientAdmission, ClientAttemptLimiter, ClientNetwork, LoginAttemptLimiter, LoginAttemptPolicy};
use chrono::{DateTime, Duration, TimeZone, Utc};
use domain::DomainError;
use std::net::{IpAddr, Ipv4Addr};

const POLICY: LoginAttemptPolicy = LoginAttemptPolicy {
    max_failures: 3,
    window: Duration::minutes(10),
    lockout: Duration::minutes(5),
    max_tracked_keys: 2,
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
    assert_eq!(retry_after(limiter.begin_attempt("alice", start())), Some(300));
    assert_eq!(
        retry_after(limiter.begin_attempt("alice", start() + Duration::seconds(299) + Duration::milliseconds(500))),
        Some(1)
    );
}

#[test]
fn lockout_expires_after_the_lockout_duration() {
    let limiter = LoginAttemptLimiter::new(POLICY);
    fail_times(&limiter, "alice", start(), 3);
    assert!(limiter.begin_attempt("alice", start() + POLICY.lockout).is_ok());
    assert!(limiter.begin_attempt("alice", start() + POLICY.lockout).is_ok());
}

#[test]
fn failures_older_than_the_window_are_forgotten() {
    let limiter = LoginAttemptLimiter::new(POLICY);
    fail_times(&limiter, "alice", start(), 2);
    fail_times(&limiter, "alice", start() + POLICY.window, 2);
    assert!(limiter.begin_attempt("alice", start() + POLICY.window).is_ok());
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
        fail_times(&limiter, &format!("junk-{junk}"), start() + Duration::seconds(1), 1);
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

fn client(last: u8) -> ClientNetwork {
    ClientNetwork::V4(Ipv4Addr::new(198, 51, 100, last))
}

fn fail_client(limiter: &ClientAttemptLimiter, network: ClientNetwork, at: DateTime<Utc>, times: u32) {
    for _ in 0..times {
        assert_eq!(limiter.begin_attempt(network, at).unwrap(), ClientAdmission::Tracked(network));
    }
}

fn client_retry_after(outcome: Result<ClientAdmission, DomainError>) -> Option<u64> {
    retry_after(outcome.map(|_| ()))
}

#[test]
fn a_full_client_table_refuses_to_track_new_clients_and_keeps_every_live_window() {
    let limiter = ClientAttemptLimiter::new(POLICY);
    fail_client(&limiter, client(1), start(), 3);
    fail_client(&limiter, client(2), start(), 1);
    let later = start() + Duration::seconds(30);
    for _ in 0..10 {
        assert_eq!(limiter.begin_attempt(client(3), later).unwrap(), ClientAdmission::Untracked);
    }
    assert!(client_retry_after(limiter.begin_attempt(client(1), later)).is_some());
    fail_client(&limiter, client(2), later, 1);
    assert!(limiter.begin_attempt(client(2), later).is_ok());
    assert!(client_retry_after(limiter.begin_attempt(client(2), later)).is_some());
}

#[test]
fn a_full_client_table_drops_expired_windows_to_track_a_new_client() {
    let limiter = ClientAttemptLimiter::new(POLICY);
    fail_client(&limiter, client(1), start(), 3);
    fail_client(&limiter, client(2), start(), 1);
    let after_window = start() + POLICY.window;
    fail_client(&limiter, client(3), after_window, 3);
    assert!(client_retry_after(limiter.begin_attempt(client(3), after_window)).is_some());
    assert_eq!(limiter.begin_attempt(client(1), after_window).unwrap(), ClientAdmission::Tracked(client(1)));
}

#[test]
fn forgiving_a_client_gives_back_one_slot_without_clearing_earlier_failures() {
    let limiter = ClientAttemptLimiter::new(POLICY);
    fail_client(&limiter, client(1), start(), 2);
    let admission = limiter.begin_attempt(client(1), start()).unwrap();
    assert!(client_retry_after(limiter.begin_attempt(client(1), start())).is_some());
    limiter.forgive_attempt(admission).unwrap();
    assert!(limiter.begin_attempt(client(1), start()).is_ok());
    assert!(client_retry_after(limiter.begin_attempt(client(1), start())).is_some());
}

#[test]
fn forgiving_an_untracked_admission_changes_nothing() {
    let limiter = ClientAttemptLimiter::new(POLICY);
    fail_client(&limiter, client(1), start(), 3);
    limiter.forgive_attempt(ClientAdmission::Untracked).unwrap();
    assert!(client_retry_after(limiter.begin_attempt(client(1), start())).is_some());
}

#[test]
fn ipv6_clients_are_grouped_by_their_64_bit_prefix_and_mapped_ipv4_is_ipv4() {
    let host = |raw: &str| ClientNetwork::from(raw.parse::<IpAddr>().unwrap());
    assert_eq!(host("2001:db8:1:2::1"), host("2001:db8:1:2:ffff:ffff:ffff:ffff"));
    assert_ne!(host("2001:db8:1:2::1"), host("2001:db8:1:3::1"));
    assert_eq!(host("::ffff:198.51.100.7"), host("198.51.100.7"));
    assert_eq!(host("198.51.100.7"), client(7));
}
