use crate::error::AppError;
use crate::security::SecurityConfig;
use crate::state::AppState;
use application::{ClientNetwork, SignInClient};
use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::request::Parts;
use axum::http::{Extensions, HeaderMap};
use chrono::{DateTime, Duration, Utc};
use domain::DomainError;
use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::Path;
use std::sync::{Arc, Mutex};

pub const TRUSTED_PROXIES_SETTING: &str = "TRUSTED_PROXIES";
pub const CLIENT_SIGNIN_LIMIT_SETTING: &str = "CLIENT_SIGNIN_LIMIT";
const IPV4_ROUTE_TABLE: &str = "/proc/net/route";
const IPV6_ROUTE_TABLE: &str = "/proc/net/ipv6_route";
const FORWARDED_FOR: &str = "x-forwarded-for";
const MAPPED_IPV4_PREFIX: u8 = 96;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct IpNetwork {
    base: IpAddr,
    prefix: u8,
}

impl IpNetwork {
    fn parse(entry: &str) -> Result<Self, DomainError> {
        let (address, prefix) = match entry.split_once('/') {
            Some((address, prefix)) => (address, Some(prefix)),
            None => (entry, None),
        };
        let written = address
            .parse::<IpAddr>()
            .map_err(|_| invalid_entry(entry, "it is not an IP address"))?;
        let width = address_width(written);
        let written_prefix = match prefix {
            None => width,
            Some(raw) => raw
                .parse::<u8>()
                .ok()
                .filter(|prefix| raw.bytes().all(|byte| byte.is_ascii_digit()) && *prefix <= width)
                .ok_or_else(|| invalid_entry(entry, "the prefix length is out of range"))?,
        };
        let base = written.to_canonical();
        let prefix = if base == written {
            written_prefix
        } else {
            written_prefix.checked_sub(MAPPED_IPV4_PREFIX).ok_or_else(|| {
                invalid_entry(entry, "an IPv4-mapped range needs a prefix length of at least 96")
            })?
        };
        if network_of(base, prefix) != base {
            return Err(invalid_entry(entry, "host bits are set after the prefix"));
        }
        Ok(Self { base, prefix })
    }

    fn contains(&self, address: IpAddr) -> bool {
        address.is_ipv4() == self.base.is_ipv4() && network_of(address, self.prefix) == self.base
    }
}

fn address_width(address: IpAddr) -> u8 {
    match address {
        IpAddr::V4(_) => 32,
        IpAddr::V6(_) => 128,
    }
}

fn network_of(address: IpAddr, prefix: u8) -> IpAddr {
    match address {
        IpAddr::V4(v4) => {
            let mask = u32::MAX.checked_shl(32 - u32::from(prefix)).unwrap_or(0);
            IpAddr::from((u32::from(v4) & mask).to_be_bytes())
        }
        IpAddr::V6(v6) => {
            let mask = u128::MAX.checked_shl(128 - u32::from(prefix)).unwrap_or(0);
            IpAddr::from((u128::from(v6) & mask).to_be_bytes())
        }
    }
}

fn invalid_entry(entry: &str, reason: &str) -> DomainError {
    DomainError::ValidationError(format!(
        "{TRUSTED_PROXIES_SETTING} entry '{entry}' is invalid: {reason}; expected comma-separated IP addresses or CIDR ranges such as 172.31.253.10 or 10.0.0.0/8"
    ))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrustedProxies(Vec<IpNetwork>);

impl TrustedProxies {
    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        if raw.trim().is_empty() {
            return Ok(Self::default());
        }
        raw.split(',')
            .map(str::trim)
            .map(|entry| match entry {
                "" => Err(invalid_entry(entry, "the entry is empty")),
                entry => IpNetwork::parse(entry),
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Self)
    }

    fn contains(&self, address: IpAddr) -> bool {
        self.0.iter().any(|network| network.contains(address))
    }
}

pub fn client_ip(
    peer: SocketAddr,
    headers: &HeaderMap,
    trusted: &TrustedProxies,
) -> Result<IpAddr, DomainError> {
    let peer_ip = peer.ip().to_canonical();
    if !trusted.contains(peer_ip) {
        return Ok(peer_ip);
    }
    let lines = headers
        .get_all(FORWARDED_FOR)
        .iter()
        .map(|line| {
            line.to_str().map_err(|_| {
                DomainError::ValidationError("X-Forwarded-For is not valid ASCII".to_string())
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut nearest = peer_ip;
    for hop in lines.iter().flat_map(|line| line.split(',')).rev() {
        let hop_ip = hop
            .trim()
            .parse::<IpAddr>()
            .map_err(|_| {
                DomainError::ValidationError(format!(
                    "X-Forwarded-For entry '{}' is not a bare IP address",
                    hop.trim()
                ))
            })?
            .to_canonical();
        if !trusted.contains(hop_ip) {
            return Ok(hop_ip);
        }
        nearest = hop_ip;
    }
    Ok(nearest)
}

pub fn client_address_from(
    extensions: &Extensions,
    headers: &HeaderMap,
    trusted: &TrustedProxies,
) -> Result<IpAddr, DomainError> {
    let ConnectInfo(peer) = extensions.get::<ConnectInfo<SocketAddr>>().ok_or_else(|| {
        DomainError::Internal("client address unavailable: serve the router with connect info".to_string())
    })?;
    client_ip(*peer, headers, trusted)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClientSignInLimit {
    On,
    Off,
}

impl ClientSignInLimit {
    pub fn parse(raw: Option<&str>) -> Result<Self, DomainError> {
        match raw.map(|value| value.trim().to_ascii_lowercase()).as_deref() {
            None | Some("on") => Ok(Self::On),
            Some("off") => Ok(Self::Off),
            Some(other) => Err(DomainError::ValidationError(format!(
                "{CLIENT_SIGNIN_LIMIT_SETTING} must be 'on' or 'off', got '{other}'"
            ))),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NetworkGateways(Vec<IpAddr>);

impl NetworkGateways {
    pub fn new(addresses: impl IntoIterator<Item = IpAddr>) -> Self {
        Self(addresses.into_iter().map(|address| address.to_canonical()).collect())
    }

    pub fn read_from_host() -> Result<Self, DomainError> {
        Self::from_route_tables(
            read_route_table(Path::new(IPV4_ROUTE_TABLE))?.as_deref(),
            read_route_table(Path::new(IPV6_ROUTE_TABLE))?.as_deref(),
        )
    }

    pub fn from_route_tables(ipv4_routes: Option<&str>, ipv6_routes: Option<&str>) -> Result<Self, DomainError> {
        let mut gateways = ipv4_routes.map(ipv4_default_gateways).transpose()?.unwrap_or_default();
        gateways.extend(ipv6_routes.map(ipv6_default_gateways).transpose()?.unwrap_or_default());
        Ok(Self::new(gateways))
    }

    pub fn contains(&self, address: IpAddr) -> bool {
        self.0.contains(&address.to_canonical())
    }

    pub fn addresses(&self) -> &[IpAddr] {
        &self.0
    }
}

fn read_route_table(file: &Path) -> Result<Option<String>, DomainError> {
    match std::fs::read_to_string(file) {
        Ok(table) => Ok(Some(table)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(DomainError::Internal(format!(
            "cannot read the route table '{}': {error}",
            file.display()
        ))),
    }
}

fn route_field<'a>(fields: &[&'a str], index: usize, table: &str, line: &str) -> Result<&'a str, DomainError> {
    fields
        .get(index)
        .copied()
        .ok_or_else(|| malformed_route(table, line))
}

fn malformed_route(table: &str, line: &str) -> DomainError {
    DomainError::Internal(format!("the route table {table} has an unexpected line: '{line}'"))
}

fn ipv4_default_gateways(table: &str) -> Result<Vec<IpAddr>, DomainError> {
    let hex = |raw: &str, line: &str| {
        u32::from_str_radix(raw, 16).map_err(|_| malformed_route(IPV4_ROUTE_TABLE, line))
    };
    let mut gateways = Vec::new();
    for line in table.lines().skip(1).filter(|line| !line.trim().is_empty()) {
        let fields = line.split_whitespace().collect::<Vec<_>>();
        let destination = hex(route_field(&fields, 1, IPV4_ROUTE_TABLE, line)?, line)?;
        let gateway = hex(route_field(&fields, 2, IPV4_ROUTE_TABLE, line)?, line)?;
        let mask = hex(route_field(&fields, 7, IPV4_ROUTE_TABLE, line)?, line)?;
        if destination == 0 && mask == 0 && gateway != 0 {
            gateways.push(IpAddr::V4(Ipv4Addr::from(gateway.to_ne_bytes())));
        }
    }
    Ok(gateways)
}

fn ipv6_default_gateways(table: &str) -> Result<Vec<IpAddr>, DomainError> {
    let hex = |raw: &str, line: &str| {
        u128::from_str_radix(raw, 16).map_err(|_| malformed_route(IPV6_ROUTE_TABLE, line))
    };
    let mut gateways = Vec::new();
    for line in table.lines().filter(|line| !line.trim().is_empty()) {
        let fields = line.split_whitespace().collect::<Vec<_>>();
        let destination = hex(route_field(&fields, 0, IPV6_ROUTE_TABLE, line)?, line)?;
        let prefix = hex(route_field(&fields, 1, IPV6_ROUTE_TABLE, line)?, line)?;
        let next_hop = hex(route_field(&fields, 4, IPV6_ROUTE_TABLE, line)?, line)?;
        if destination == 0 && prefix == 0 && next_hop != 0 {
            gateways.push(IpAddr::V6(Ipv6Addr::from(next_hop)));
        }
    }
    Ok(gateways)
}

#[derive(Clone, Debug, Default)]
pub struct UnknownClientNotice(Arc<Mutex<Option<DateTime<Utc>>>>);

impl UnknownClientNotice {
    fn announce(&self, address: IpAddr, every: Duration, now: DateTime<Utc>) -> Result<(), DomainError> {
        let mut next = self
            .0
            .lock()
            .map_err(|_| DomainError::Internal("unknown client notice is poisoned".to_string()))?;
        if next.is_some_and(|next| now < next) {
            return Ok(());
        }
        *next = Some(now + every);
        tracing::warn!(
            "Sign-in from {address}, the address of this container's network gateway: the platform in front of Foxing hides visitor addresses (Docker forwarding IPv6 visitors to an IPv4-only network, Docker Engine older than 27 or ip6tables off, connections from the host or to its own public address, rootless Docker or Podman port forwarding, Docker Desktop). Sign-ins from this address are limited per username only, not per client. See Security notes in the README."
        );
        Ok(())
    }
}

pub fn sign_in_client_from(
    extensions: &Extensions,
    headers: &HeaderMap,
    security: &SecurityConfig,
) -> Result<SignInClient, DomainError> {
    let address = client_address_from(extensions, headers, &security.trusted_proxies)?;
    if security.client_signin_limit == ClientSignInLimit::Off {
        return Ok(SignInClient::Unidentified);
    }
    if security.network_gateways.contains(address) {
        security
            .unknown_client_notice
            .announce(address, security.login_throttle.per_client.window, Utc::now())?;
        return Ok(SignInClient::Unidentified);
    }
    Ok(SignInClient::Identified(ClientNetwork::from(address)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SignInSource(pub SignInClient);

#[axum::async_trait]
impl FromRequestParts<AppState> for SignInSource {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        sign_in_client_from(&parts.extensions, &parts.headers, &state.security)
            .map(Self)
            .map_err(AppError)
    }
}
