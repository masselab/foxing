use axum::http::{HeaderMap, HeaderValue};
use domain::DomainError;
use std::net::{IpAddr, SocketAddr};
use web::client_address::{client_ip, ClientSignInLimit, NetworkGateways, TrustedProxies};

fn ip(raw: &str) -> IpAddr {
    raw.parse().unwrap()
}

fn from(raw: &str) -> SocketAddr {
    SocketAddr::new(ip(raw), 40000)
}

fn forwarded(lines: &[&str]) -> HeaderMap {
    let mut headers = HeaderMap::new();
    for line in lines {
        headers.append("x-forwarded-for", HeaderValue::from_str(line).unwrap());
    }
    headers
}

fn rejection(raw: &str) -> String {
    match TrustedProxies::parse(raw) {
        Err(DomainError::ValidationError(message)) => message,
        other => panic!("'{raw}' should be rejected, got {other:?}"),
    }
}

#[test]
fn blank_settings_trust_no_proxy() {
    for raw in ["", "   "] {
        let trusted = TrustedProxies::parse(raw).unwrap();
        assert_eq!(trusted, TrustedProxies::default());
        assert_eq!(client_ip(from("10.0.0.2"), &forwarded(&["203.0.113.5"]), &trusted).unwrap(), ip("10.0.0.2"));
    }
}

#[test]
fn single_addresses_and_cidr_ranges_of_both_families_are_accepted() {
    let trusted = TrustedProxies::parse(" 172.31.253.10 , 10.0.0.0/8,2001:db8::/32, ::ffff:192.0.2.9 ").unwrap();
    let headers = forwarded(&["203.0.113.5"]);
    for proxy in ["172.31.253.10", "10.200.0.1", "2001:db8:ffff::1", "192.0.2.9", "::ffff:10.1.2.3"] {
        assert_eq!(client_ip(from(proxy), &headers, &trusted).unwrap(), ip("203.0.113.5"), "{proxy}");
    }
    for stranger in ["172.31.253.11", "11.0.0.1", "2001:db9::1"] {
        assert_eq!(client_ip(from(stranger), &headers, &trusted).unwrap(), ip(stranger), "{stranger}");
    }
}

#[test]
fn malformed_entries_are_rejected_with_the_setting_and_the_entry_named() {
    for (raw, entry) in [
        ("abc", "abc"),
        ("10.0.0.0/33", "10.0.0.0/33"),
        ("2001:db8::/129", "2001:db8::/129"),
        ("10.0.0.1/24", "10.0.0.1/24"),
        ("10.0.0.0/", "10.0.0.0/"),
        ("10.0.0.0/+8", "10.0.0.0/+8"),
        ("10.0.0.1,,10.0.0.2", ""),
        ("10.0.0.1,", ""),
        ("10.0.0.1:80", "10.0.0.1:80"),
        ("::ffff:0:0/95", "::ffff:0:0/95"),
        ("::ffff:10.0.0.1/104", "::ffff:10.0.0.1/104"),
        ("::ffff:10.0.0.0/129", "::ffff:10.0.0.0/129"),
    ] {
        let message = rejection(raw);
        assert!(message.contains("TRUSTED_PROXIES"), "{message}");
        assert!(message.contains(&format!("'{entry}'")), "{message}");
    }
}

#[test]
fn the_rightmost_untrusted_hop_across_every_header_line_is_the_client() {
    let trusted = TrustedProxies::parse("10.0.0.2, 10.0.0.3").unwrap();
    let proxy = from("10.0.0.2");
    let cases: [(&[&str], &str); 5] = [
        (&["192.0.2.1, 203.0.113.5"], "203.0.113.5"),
        (&["192.0.2.1, 203.0.113.5, 10.0.0.3"], "203.0.113.5"),
        (&["192.0.2.1", "203.0.113.5"], "203.0.113.5"),
        (&["203.0.113.5", "10.0.0.3"], "203.0.113.5"),
        (&["10.0.0.3"], "10.0.0.3"),
    ];
    for (lines, expected) in cases {
        assert_eq!(client_ip(proxy, &forwarded(lines), &trusted).unwrap(), ip(expected), "{lines:?}");
    }
    assert_eq!(client_ip(proxy, &HeaderMap::new(), &trusted).unwrap(), ip("10.0.0.2"));
}

#[test]
fn forwarded_for_from_a_trusted_proxy_must_hold_bare_addresses() {
    let trusted = TrustedProxies::parse("10.0.0.2").unwrap();
    for line in ["unknown", "203.0.113.5:4000", "[2001:db8::1]:443", "203.0.113.5,,10.0.0.2"] {
        let outcome = client_ip(from("10.0.0.2"), &forwarded(&[line]), &trusted);
        assert!(matches!(outcome, Err(DomainError::ValidationError(_))), "{line}: {outcome:?}");
    }
}

#[test]
fn mapped_ipv4_hops_are_reported_as_ipv4() {
    let trusted = TrustedProxies::parse("10.0.0.2").unwrap();
    assert_eq!(
        client_ip(from("::ffff:10.0.0.2"), &forwarded(&["::ffff:203.0.113.5"]), &trusted).unwrap(),
        ip("203.0.113.5")
    );
    assert_eq!(client_ip(from("::ffff:198.51.100.7"), &HeaderMap::new(), &trusted).unwrap(), ip("198.51.100.7"));
}

#[test]
fn ipv4_mapped_ranges_trust_the_matching_ipv4_range() {
    let trusted = TrustedProxies::parse("::ffff:10.0.0.0/104, ::ffff:0:0/96").unwrap();
    assert_eq!(trusted, TrustedProxies::parse("10.0.0.0/8, 0.0.0.0/0").unwrap());
    let narrow = TrustedProxies::parse("::ffff:10.0.0.0/104").unwrap();
    let headers = forwarded(&["203.0.113.5"]);
    for proxy in ["10.1.2.3", "::ffff:10.200.0.1"] {
        assert_eq!(client_ip(from(proxy), &headers, &narrow).unwrap(), ip("203.0.113.5"), "{proxy}");
    }
    for stranger in ["11.0.0.1", "::ffff:11.0.0.1", "2001:db8::1"] {
        assert_eq!(client_ip(from(stranger), &headers, &narrow).unwrap(), ip(stranger).to_canonical(), "{stranger}");
    }
}

fn ipv4_route_table(gateway: [u8; 4]) -> String {
    format!(
        "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
         eth0\t00000000\t{:08X}\t0003\t0\t0\t0\t00000000\t0\t0\t0\n\
         eth0\t{:08X}\t00000000\t0001\t0\t0\t0\t{:08X}\t0\t0\t0\n",
        u32::from_ne_bytes(gateway),
        u32::from_ne_bytes([172, 18, 0, 0]),
        u32::from_ne_bytes([255, 255, 0, 0]),
    )
}

const IPV6_ROUTE_TABLE: &str = "\
00000000000000000000000000000000 00 00000000000000000000000000000000 00 fe800000000000000000000000000001 00000400 00000001 00000000 00000003 eth0
fd0f7c0e5ac102530000000000000000 40 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001 eth0
00000000000000000000000000000000 00 00000000000000000000000000000000 00 00000000000000000000000000000000 ffffffff 00000001 00000000 00200200 lo
";

#[test]
fn default_route_next_hops_of_both_families_are_the_gateways() {
    let gateways = NetworkGateways::from_route_tables(Some(&ipv4_route_table([172, 18, 0, 1])), Some(IPV6_ROUTE_TABLE)).unwrap();
    assert_eq!(gateways.addresses(), &[ip("172.18.0.1"), ip("fe80::1")]);
    assert!(gateways.contains(ip("::ffff:172.18.0.1")));
    assert!(!gateways.contains(ip("172.18.0.2")));
    assert!(!gateways.contains(ip("fd0f:7c0e:5ac1:253::1")));
}

#[test]
fn missing_route_tables_mean_no_gateway() {
    assert_eq!(NetworkGateways::from_route_tables(None, None).unwrap(), NetworkGateways::default());
    assert_eq!(
        NetworkGateways::from_route_tables(Some("Iface\tDestination\tGateway\n"), Some("")).unwrap(),
        NetworkGateways::default()
    );
}

#[test]
fn malformed_route_tables_stop_startup_with_the_table_named() {
    for (ipv4, ipv6) in [
        (Some("header\neth0\tnot-hex\t00000000\t0003\t0\t0\t0\t00000000\n"), None),
        (Some("header\neth0\t00000000\n"), None),
        (None, Some("00000000000000000000000000000000 00 0000\n")),
    ] {
        match NetworkGateways::from_route_tables(ipv4, ipv6) {
            Err(DomainError::Internal(message)) => assert!(message.contains("/proc/net/"), "{message}"),
            other => panic!("{ipv4:?} {ipv6:?} should be rejected, got {other:?}"),
        }
    }
}

#[test]
fn the_client_sign_in_limit_setting_is_on_unless_set_off() {
    assert_eq!(ClientSignInLimit::parse(None).unwrap(), ClientSignInLimit::On);
    assert_eq!(ClientSignInLimit::parse(Some(" ON ")).unwrap(), ClientSignInLimit::On);
    assert_eq!(ClientSignInLimit::parse(Some("off")).unwrap(), ClientSignInLimit::Off);
    for raw in ["", "false", "0", "disabled"] {
        match ClientSignInLimit::parse(Some(raw)) {
            Err(DomainError::ValidationError(message)) => assert!(message.contains("CLIENT_SIGNIN_LIMIT"), "{message}"),
            other => panic!("'{raw}' should be rejected, got {other:?}"),
        }
    }
}
