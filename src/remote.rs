//! Read-only handoff for a separately installed user-session host.
//! This module opens no sockets, launches no processes and grants no desktop access.
use crate::{Candidate, Phase, Snapshot, dns_name, public_v6, select_address};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::net::Ipv6Addr;

/// This is a freshness deadline, NOT the authoritative record's DNS TTL.
/// An old AAAA cache must never extend a local publication's lifetime.
pub const MAX_AGE: u64 = 360;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Publication {
    pub schema: u8,
    pub domain: String,
    pub address: Ipv6Addr,
    pub confirmed_at: u64,
    pub expires_at: u64,
}

impl Publication {
    pub fn new(domain: &str, address: Ipv6Addr, now: u64, dns_only: bool) -> Option<Self> {
        if !dns_only || !public_v6(address) {
            return None;
        }
        Some(Self {
            schema: 1,
            domain: dns_name(domain).ok()?,
            address,
            confirmed_at: now,
            expires_at: now.checked_add(MAX_AGE)?,
        })
    }
}

/// The provider must explicitly confirm DNS-only; absent, malformed and orange
/// cloud metadata fail closed without changing the ordinary DDNS result.
pub fn cloudflare_dns_only(value: &Value, domain: &str, address: Ipv6Addr) -> bool {
    let record = match value.as_array().map(Vec::as_slice) {
        Some([record]) => record,
        Some(_) => return false,
        None => value,
    };
    record["name"].as_str() == Some(domain)
        && record["type"].as_str() == Some("AAAA")
        && record["content"]
            .as_str()
            .and_then(|ip| ip.parse::<Ipv6Addr>().ok())
            == Some(address)
        && record["proxied"].as_bool() == Some(false)
}

#[derive(Debug, Serialize)]
pub struct RemoteStatus<'a> {
    pub schema: u8,
    pub publication: Option<&'a Publication>,
    pub pre_login_supported: bool,
}

pub fn status<'a>(snapshot: &'a Snapshot, candidates: &[Candidate], now: u64) -> RemoteStatus<'a> {
    let publication = snapshot.remote_publication.as_ref().filter(|p| {
        p.schema == 1
            && matches!(snapshot.phase, Phase::Success | Phase::Running)
            && p.confirmed_at <= now
            && now < p.expires_at
            && p.expires_at.checked_sub(p.confirmed_at) == Some(MAX_AGE)
            && public_v6(p.address)
            && snapshot.address == Some(p.address)
            && snapshot.last_run == Some(p.confirmed_at)
            && snapshot.settings.as_ref().is_some_and(|settings| {
                settings.domain == p.domain
                    && select_address(&settings.address, candidates).ok() == Some(p.address)
            })
    });
    RemoteStatus {
        schema: 1,
        publication,

        pre_login_supported: false,
    }
}
