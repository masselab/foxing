use application::ProxyRole;
use axum::http::header::AUTHORIZATION;
use axum::http::{HeaderMap, HeaderName};
use domain::DomainError;
use ipnet::IpNet;
use std::net::IpAddr;
use std::str::FromStr;

pub const DEFAULT_USER_HEADER: &str = "Remote-User";
pub const DEFAULT_GROUPS_HEADER: &str = "Remote-Groups";

#[derive(Clone, Debug, Default)]
pub struct TrustedProxySettings {
    pub enabled: bool,
    pub cidrs: Option<String>,
    pub user_header: Option<String>,
    pub groups_header: Option<String>,
    pub admin_users: Option<String>,
    pub admin_group: Option<String>,
}

#[derive(Clone, Debug)]
pub struct TrustedProxyConfig {
    networks: Vec<IpNet>,
    user_header: HeaderName,
    groups_header: HeaderName,
    admin_users: Vec<String>,
    admin_group: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProxyIdentity {
    Absent,
    Asserted { username: String, role: ProxyRole },
    Unusable(&'static str),
}

fn refusal(message: String) -> DomainError {
    DomainError::ValidationError(message)
}

fn parse_network(raw: &str) -> Result<IpNet, DomainError> {
    let network = IpNet::from_str(raw)
        .or_else(|_| IpAddr::from_str(raw).map(IpNet::from))
        .map_err(|_| {
            refusal(format!(
                "TRUSTED_PROXY_CIDRS: '{raw}' is not an IP address or a CIDR block"
            ))
        })?;
    if network.prefix_len() == 0 {
        return Err(refusal(format!(
            "TRUSTED_PROXY_CIDRS: '{raw}' would trust every address; list the proxy's own address or network"
        )));
    }
    Ok(network)
}

fn parse_header(
    variable: &str,
    raw: Option<&str>,
    default: &str,
) -> Result<HeaderName, DomainError> {
    let name = raw.unwrap_or(default).trim();
    let header = HeaderName::from_str(name)
        .map_err(|_| refusal(format!("{variable}: '{name}' is not a valid header name")))?;
    if header == AUTHORIZATION || header.as_str() == "cookie" || header.as_str() == "host" {
        return Err(refusal(format!(
            "{variable}: '{name}' cannot carry the proxy identity"
        )));
    }
    Ok(header)
}

fn list(raw: Option<&str>) -> Vec<String> {
    raw.unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_string)
        .collect()
}

impl TrustedProxyConfig {
    pub fn from_settings(settings: TrustedProxySettings) -> Result<Option<Self>, DomainError> {
        if !settings.enabled {
            let stray = [
                ("TRUSTED_PROXY_CIDRS", &settings.cidrs),
                ("TRUSTED_PROXY_USER_HEADER", &settings.user_header),
                ("TRUSTED_PROXY_GROUPS_HEADER", &settings.groups_header),
                ("TRUSTED_PROXY_ADMIN_USERS", &settings.admin_users),
                ("TRUSTED_PROXY_ADMIN_GROUP", &settings.admin_group),
            ]
            .into_iter()
            .find(|(_, value)| value.is_some());
            return match stray {
                Some((name, _)) => Err(refusal(format!(
                    "{name} is set but TRUSTED_PROXY_AUTH is not true"
                ))),
                None => Ok(None),
            };
        }
        let networks = list(settings.cidrs.as_deref())
            .iter()
            .map(|raw| parse_network(raw))
            .collect::<Result<Vec<_>, _>>()?;
        if networks.is_empty() {
            return Err(refusal(
                "TRUSTED_PROXY_AUTH=true needs TRUSTED_PROXY_CIDRS: the address or network of the reverse proxy".to_string(),
            ));
        }
        let user_header = parse_header(
            "TRUSTED_PROXY_USER_HEADER",
            settings.user_header.as_deref(),
            DEFAULT_USER_HEADER,
        )?;
        let groups_header = parse_header(
            "TRUSTED_PROXY_GROUPS_HEADER",
            settings.groups_header.as_deref(),
            DEFAULT_GROUPS_HEADER,
        )?;
        if user_header == groups_header {
            return Err(refusal(
                "TRUSTED_PROXY_USER_HEADER and TRUSTED_PROXY_GROUPS_HEADER must differ".to_string(),
            ));
        }
        Ok(Some(Self {
            networks,
            user_header,
            groups_header,
            admin_users: list(settings.admin_users.as_deref()),
            admin_group: settings
                .admin_group
                .map(|group| group.trim().to_string())
                .filter(|group| !group.is_empty()),
        }))
    }

    pub fn trusts(&self, peer: IpAddr) -> bool {
        let peer = peer.to_canonical();
        self.networks.iter().any(|network| network.contains(&peer))
    }

    pub fn identity(&self, peer: Option<IpAddr>, headers: &HeaderMap) -> ProxyIdentity {
        let mut values = headers.get_all(&self.user_header).iter();
        let Some(first) = values.next() else {
            return ProxyIdentity::Absent;
        };
        if !peer.is_some_and(|peer| self.trusts(peer)) || headers.contains_key(AUTHORIZATION) {
            return ProxyIdentity::Absent;
        }
        if values.next().is_some() {
            return ProxyIdentity::Unusable("The proxy sent several user headers");
        }
        let Some(username) = first
            .to_str()
            .ok()
            .map(str::trim)
            .filter(|name| !name.is_empty())
        else {
            return ProxyIdentity::Unusable("The proxy sent an empty or non-ASCII user name");
        };
        ProxyIdentity::Asserted {
            username: username.to_string(),
            role: self.role_for(username, headers),
        }
    }

    fn role_for(&self, username: &str, headers: &HeaderMap) -> ProxyRole {
        if self.admin_users.is_empty() && self.admin_group.is_none() {
            return ProxyRole::Unmanaged;
        }
        let named_admin = self.admin_users.iter().any(|admin| admin == username);
        let in_admin_group = self.admin_group.as_ref().is_some_and(|group| {
            headers
                .get_all(&self.groups_header)
                .iter()
                .filter_map(|value| value.to_str().ok())
                .flat_map(|value| value.split(','))
                .any(|candidate| candidate.trim() == group)
        });
        if named_admin || in_admin_group {
            ProxyRole::Admin
        } else {
            ProxyRole::Member
        }
    }
}
