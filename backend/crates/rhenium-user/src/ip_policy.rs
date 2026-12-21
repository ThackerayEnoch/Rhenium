use rhenium_core::{AppError, AppResult, ErrorCode, UtcDateTime};
use serde::{Deserialize, Serialize};
use std::net::IpAddr;
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IpCidr {
    address: IpAddr,
    prefix: u8,
}

impl IpCidr {
    pub fn parse_canonical(raw: &str) -> AppResult<Self> {
        let (address, prefix) = match raw.split_once('/') {
            Some((address, prefix)) => (address, Some(prefix)),
            None => (raw, None),
        };
        let address: IpAddr = address.parse().map_err(|_| invalid_cidr())?;
        let bits = if address.is_ipv4() { 32 } else { 128 };
        let prefix = prefix
            .map(str::parse::<u8>)
            .transpose()
            .map_err(|_| invalid_cidr())?
            .unwrap_or(bits);
        if prefix > bits {
            return Err(invalid_cidr());
        }
        let cidr = Self { address, prefix };
        let canonical = match address {
            IpAddr::V4(ip) => u32::from(ip) & !mask_v4(prefix) == 0,
            IpAddr::V6(ip) => u128::from(ip) & !mask_v6(prefix) == 0,
        };
        if !canonical {
            return Err(invalid_cidr());
        }
        Ok(cidr)
    }

    pub fn contains(&self, ip: IpAddr) -> bool {
        match (self.address, to_canonical(ip)) {
            (IpAddr::V4(network), IpAddr::V4(ip)) => {
                u32::from(ip) & mask_v4(self.prefix) == u32::from(network)
            }
            (IpAddr::V6(network), IpAddr::V6(ip)) => {
                u128::from(ip) & mask_v6(self.prefix) == u128::from(network)
            }
            _ => false,
        }
    }

    pub fn ip_type(&self) -> &'static str {
        if self.address.is_ipv4() {
            "IPv4"
        } else {
            "IPv6"
        }
    }
}

impl std::fmt::Display for IpCidr {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}/{}", self.address, self.prefix)
    }
}

fn mask_v4(prefix: u8) -> u32 {
    u32::MAX.checked_shl(u32::from(32 - prefix)).unwrap_or(0)
}
fn mask_v6(prefix: u8) -> u128 {
    u128::MAX.checked_shl(u32::from(128 - prefix)).unwrap_or(0)
}
fn invalid_cidr() -> AppError {
    AppError::biz(ErrorCode::ValidationFailed, "IP CIDR 格式或网络地址无效")
}

pub fn parse_ip_batch(rows: &[Vec<String>]) -> AppResult<Vec<Vec<String>>> {
    rows.iter()
        .map(|row| {
            parse_whitelist(row).map(|cidrs| cidrs.iter().map(ToString::to_string).collect())
        })
        .collect()
}

pub fn parse_whitelist(values: &[String]) -> AppResult<Vec<IpCidr>> {
    if values.len() > 200 {
        return Err(AppError::biz(
            ErrorCode::ValidationFailed,
            "IP 白名单条目不能超过 200 个",
        ));
    }
    let mut seen = std::collections::HashSet::with_capacity(values.len());
    let mut parsed = Vec::with_capacity(values.len());
    for value in values {
        let cidr = IpCidr::parse_canonical(value)?;
        if seen.insert(cidr) {
            parsed.push(cidr);
        }
    }
    Ok(parsed)
}

pub fn is_private_ip(ip: IpAddr) -> bool {
    match to_canonical(ip) {
        IpAddr::V4(ip) => {
            let octets = ip.octets();
            ip.is_loopback()
                || ip.is_private()
                || ip.is_link_local()
                || (octets[0] == 100 && (64..=127).contains(&octets[1]))
        }
        IpAddr::V6(ip) => {
            ip.is_loopback()
                || ip.segments()[0] & 0xfe00 == 0xfc00
                || ip.segments()[0] & 0xffc0 == 0xfe80
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum IpMode {
    AllowAll,
    DenyAll,
    Whitelist,
}
impl IpMode {
    pub fn as_db_str(self) -> &'static str {
        match self {
            Self::AllowAll => "ALLOW_ALL",
            Self::DenyAll => "DENY_ALL",
            Self::Whitelist => "WHITELIST",
        }
    }

    pub fn from_db_str(raw: &str) -> AppResult<Self> {
        match raw {
            "ALLOW_ALL" => Ok(Self::AllowAll),
            "DENY_ALL" => Ok(Self::DenyAll),
            "WHITELIST" => Ok(Self::Whitelist),
            _ => Err(AppError::internal("invalid stored IP mode")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum IpScope {
    All,
    PrivateOnly,
    PublicOnly,
}

impl IpScope {
    pub fn as_db_str(self) -> &'static str {
        match self {
            Self::All => "ALL",
            Self::PrivateOnly => "PRIVATE_ONLY",
            Self::PublicOnly => "PUBLIC_ONLY",
        }
    }

    pub fn from_db_str(raw: &str) -> AppResult<Self> {
        match raw {
            "ALL" => Ok(Self::All),
            "PRIVATE_ONLY" => Ok(Self::PrivateOnly),
            "PUBLIC_ONLY" => Ok(Self::PublicOnly),
            _ => Err(AppError::internal("invalid stored IP scope")),
        }
    }
}
#[derive(Debug, Clone)]
pub struct UserIpStrategyRecord {
    pub ipv4_mode: IpMode,
    pub ipv6_mode: IpMode,
    pub ip_scope: IpScope,
    pub is_enabled: bool,
    pub expire_at: Option<UtcDateTime>,
}

impl UserIpStrategyRecord {
    pub(crate) fn is_live(&self, now: UtcDateTime) -> bool {
        self.is_enabled && !self.expire_at.is_some_and(|expiry| expiry <= now)
    }
    pub(crate) fn restricts_missing_ip(&self, now: UtcDateTime) -> bool {
        self.is_live(now)
            && (self.ip_scope != IpScope::All
                || self.ipv4_mode != IpMode::AllowAll
                || self.ipv6_mode != IpMode::AllowAll)
    }
}

pub fn evaluate_ip_login_policy(
    client_ip: IpAddr,
    now: UtcDateTime,
    strategy: Option<&UserIpStrategyRecord>,
    whitelist: &[IpCidr],
) -> AppResult<()> {
    let client_ip = to_canonical(client_ip);
    let Some(strategy) = strategy.filter(|strategy| strategy.is_live(now)) else {
        return Ok(());
    };
    let in_scope = match strategy.ip_scope {
        IpScope::All => true,
        IpScope::PrivateOnly => is_private_ip(client_ip),
        IpScope::PublicOnly => !is_private_ip(client_ip),
    };
    let mode = if client_ip.is_ipv4() {
        strategy.ipv4_mode
    } else {
        strategy.ipv6_mode
    };
    if in_scope
        && match mode {
            IpMode::AllowAll => true,
            IpMode::DenyAll => false,
            IpMode::Whitelist => whitelist.iter().any(|cidr| cidr.contains(client_ip)),
        }
    {
        return Ok(());
    }
    Err(ip_blocked())
}

fn to_canonical(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V4(ip) => ip.into(),
        IpAddr::V6(ip) => ip.to_canonical(),
    }
}

pub(crate) fn ip_blocked() -> AppError {
    AppError::biz(ErrorCode::AuthIpBlocked, "当前 IP 不在允许登录范围内")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapped_ipv4_is_canonical_for_private_detection_and_whitelist_matching() {
        let mapped: IpAddr = "::ffff:10.1.2.3".parse().unwrap();
        assert!(is_private_ip(mapped));
        let cidr = IpCidr::parse_canonical("10.1.2.0/24").unwrap();
        assert!(cidr.contains(mapped));
        assert_eq!(cidr.ip_type(), "IPv4");
        let policy = UserIpStrategyRecord {
            ipv4_mode: IpMode::Whitelist,
            ipv6_mode: IpMode::DenyAll,
            ip_scope: IpScope::All,
            is_enabled: true,
            expire_at: None,
        };
        assert!(evaluate_ip_login_policy(
            mapped,
            UtcDateTime::from_unix_timestamp(1_000).unwrap(),
            Some(&policy),
            &[cidr],
        )
        .is_ok());
    }

    #[test]
    fn database_enum_values_round_trip_and_reject_unknown_values() {
        for mode in [IpMode::AllowAll, IpMode::DenyAll, IpMode::Whitelist] {
            assert_eq!(IpMode::from_db_str(mode.as_db_str()).unwrap(), mode);
        }
        for scope in [IpScope::All, IpScope::PrivateOnly, IpScope::PublicOnly] {
            assert_eq!(IpScope::from_db_str(scope.as_db_str()).unwrap(), scope);
        }
        assert!(IpMode::from_db_str("RESET").is_err());
        assert!(IpScope::from_db_str("ANYWHERE").is_err());
    }

    #[test]
    fn missing_ip_is_blocked_only_by_live_restrictive_strategies() {
        let now = UtcDateTime::from_unix_timestamp(1000).unwrap();
        let mut strategy = UserIpStrategyRecord {
            ipv4_mode: IpMode::AllowAll,
            ipv6_mode: IpMode::AllowAll,
            ip_scope: IpScope::All,
            is_enabled: true,
            expire_at: None,
        };
        assert!(!strategy.restricts_missing_ip(now));
        strategy.ip_scope = IpScope::PrivateOnly;
        assert!(strategy.restricts_missing_ip(now));
        strategy.ip_scope = IpScope::All;
        strategy.ipv4_mode = IpMode::DenyAll;
        assert!(strategy.restricts_missing_ip(now));
        strategy.ipv4_mode = IpMode::AllowAll;
        strategy.ipv6_mode = IpMode::Whitelist;
        assert!(strategy.restricts_missing_ip(now));
        strategy.is_enabled = false;
        assert!(!strategy.restricts_missing_ip(now));
        strategy.is_enabled = true;
        strategy.expire_at = Some(now);
        assert!(!strategy.restricts_missing_ip(now));
    }
}
/// One PostgreSQL statement provides both the strategy and its members.
#[derive(sqlx::FromRow)]
pub(crate) struct StrategySnapshot {
    ipv4_mode: String,
    ipv6_mode: String,
    ip_scope: String,
    is_enabled: bool,
    expire_at: Option<UtcDateTime>,
    pub(crate) remark: Option<String>,
    pub(crate) updated_at: Option<UtcDateTime>,
    pub(crate) whitelist: Vec<String>,
}

impl StrategySnapshot {
    pub(crate) fn policy(&self) -> AppResult<UserIpStrategyRecord> {
        Ok(UserIpStrategyRecord {
            ipv4_mode: IpMode::from_db_str(&self.ipv4_mode)?,
            ipv6_mode: IpMode::from_db_str(&self.ipv6_mode)?,
            ip_scope: IpScope::from_db_str(&self.ip_scope)?,
            is_enabled: self.is_enabled,
            expire_at: self.expire_at,
        })
    }
}

pub(crate) async fn load_strategy_snapshot(
    db: impl sqlx::PgExecutor<'_>,
    user_id: rhenium_core::UserId,
) -> AppResult<Option<StrategySnapshot>> {
    sqlx::query_as(
        "SELECT COALESCE(s.ipv4_mode, 'ALLOW_ALL') AS ipv4_mode,
                COALESCE(s.ipv6_mode, 'ALLOW_ALL') AS ipv6_mode, COALESCE(s.ip_scope, 'ALL') AS ip_scope,
                COALESCE(s.is_enabled, FALSE) AS is_enabled, s.expire_at, s.remark, s.updated_at,
                ARRAY(SELECT w.ip_cidr::text FROM user_ip_whitelist w
                      WHERE w.user_id = s.user_id ORDER BY w.id) AS whitelist
         FROM user_account u LEFT JOIN user_ip_strategy s ON s.user_id = u.id WHERE u.id = $1",
    ).bind(user_id).fetch_optional(db).await.map_err(AppError::internal)
}
