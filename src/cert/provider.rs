use super::*;
use crate::{Credentials, dns};
use serde_json::json;

const DENIED: &str = "请检查区域读取和 TXT 增删权限";
const BAD: &str = "DNS 响应不完整，已停止修改";
const DELEGATED: &str = "验证名存在委派或别名，未写入";
#[cfg(not(test))]
const CHECK: &str = "无法确认 DNS 委派或传播";
const CLEAN: &str = "TXT 清理失败，请核查记录和删除权限";

#[derive(Clone, Serialize, Deserialize)]
pub struct Record {
    provider: crate::Provider,
    domain: String,
    zone: String,
    id: String,
    value: String,
}

fn ident(v: &Value) -> Result<String, String> {
    v.as_str()
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 128
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
        .map(str::to_owned)
        .ok_or_else(|| BAD.into())
}

#[cfg(not(test))]
fn cf(
    agent: &ureq::Agent,
    token: &str,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> Result<Value, String> {
    let r = agent
        .request(
            method,
            &format!("https://api.cloudflare.com/client/v4{path}"),
        )
        .set("Authorization", &format!("Bearer {token}"))
        .set("Content-Type", "application/json");
    let (code, data) = dns::response(
        match body {
            Some(v) => r.send_string(&v.to_string()),
            None => r.call(),
        },
        "Cloudflare",
    )?;
    dns::cloudflare_response(code, data).map_err(|_| DENIED.into())
}

#[cfg(not(test))]
fn ali(
    agent: &ureq::Agent,
    id: &str,
    key: &str,
    action: &str,
    p: &[(&str, &str)],
) -> Result<Value, String> {
    dns::aliyun_request(
        agent,
        action,
        &p.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        id,
        key,
    )
    .map_err(|_| DENIED.into())
}

#[cfg(not(test))]
fn resolve(name: &str, kind: &str) -> Result<Vec<Value>, String> {
    let (code, v) = dns::response(
        dns::agent()
            .get("https://dns.google/resolve")
            .query("name", name)
            .query("type", kind)
            .call(),
        "DNS 检查",
    )?;
    if code != 200 || !matches!(v["Status"].as_u64(), Some(0 | 3)) || v["TC"] != false {
        return Err(CHECK.into());
    }
    let rows = match v.get("Answer") {
        None => vec![],
        Some(a) => a.as_array().ok_or(CHECK)?.clone(),
    };
    if rows.iter().any(|a| {
        a["name"].as_str().map(|n| n.trim_end_matches('.')) != Some(name)
            || !matches!(a["type"].as_u64(), Some(16))
    }) {
        return Err(DELEGATED.into());
    }
    Ok(rows)
}

pub fn propagated(domain: &str, value: &str) -> bool {
    resolve(&format!("_acme-challenge.{domain}"), "TXT").is_ok_and(|r| {
        r.iter().any(|a| {
            a["data"]
                .as_str()
                .is_some_and(|d| d.trim_matches('"') == value)
        })
    })
}

fn rr(name: &str, zone: &str) -> Result<String, String> {
    Ok(name
        .strip_suffix(&format!(".{zone}"))
        .ok_or(BAD)?
        .to_owned())
}

pub fn create(config: &Config, value: &str) -> Result<Record, String> {
    let domain = &config.settings.domain;
    let name = format!("_acme-challenge.{domain}");
    if name.len() > 253
        || value.len() != 43
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(BAD.into());
    }
    for kind in ["CNAME", "NS"] {
        if !resolve(&name, kind)?.is_empty() {
            return Err(DELEGATED.into());
        }
    }
    if resolve(&name, "TXT")?.iter().any(|r| {
        r["data"]
            .as_str()
            .is_some_and(|s| s.trim_matches('"') == value)
    }) {
        return Err("已有相同 TXT，拒绝接管".into());
    }
    let a = dns::agent();
    let mut suffix = domain.as_str();
    let (zone, id) = loop {
        match &config.credentials {
            Credentials::Cloudflare { token } => {
                let zones = cf(
                    &a,
                    token,
                    "GET",
                    &format!("/zones?name={suffix}&per_page=5"),
                    None,
                )?;
                match zones.as_array().ok_or(BAD)?.as_slice() {
                    [] => (),
                    [z] if z["name"] == suffix => {
                        let zone = ident(&z["id"])?;
                        let v = cf(
                            &a,
                            token,
                            "POST",
                            &format!("/zones/{zone}/dns_records"),
                            Some(
                                json!({"name":name,"type":"TXT","content":format!("\"{}\"",value),"ttl":120}),
                            ),
                        )?;
                        break (zone, ident(&v["id"])?);
                    }
                    _ => return Err(BAD.into()),
                }
            }
            Credentials::Aliyun {
                access_key_id: i,
                access_key_secret: k,
            } => {
                let v = ali(
                    &a,
                    i,
                    k,
                    "DescribeDomains",
                    &[("KeyWord", suffix), ("SearchMode", "EXACT")],
                )?;
                match v["Domains"]["Domain"].as_array().ok_or(BAD)?.as_slice() {
                    [] if v["TotalCount"] == 0 => (),
                    [z] if z["DomainName"] == suffix && v["TotalCount"] == 1 => {
                        let created = ali(
                            &a,
                            i,
                            k,
                            "AddDomainRecord",
                            &[
                                ("DomainName", suffix),
                                ("RR", &rr(&name, suffix)?),
                                ("Type", "TXT"),
                                ("Value", value),
                                ("TTL", "600"),
                                ("Line", "default"),
                            ],
                        )?;
                        break (suffix.to_owned(), ident(&created["RecordId"])?);
                    }
                    _ => return Err(BAD.into()),
                }
            }
        }
        suffix = suffix
            .split_once('.')
            .map(|(_, s)| s)
            .filter(|s| s.contains('.'))
            .ok_or(DENIED)?;
    };
    Ok(Record {
        domain: domain.clone(),
        provider: config.settings.provider,
        zone,
        id,
        value: value.to_string(),
    })
}

impl Record {
    fn matches(&self, v: &Value) -> bool {
        let name = format!("_acme-challenge.{}", self.domain);
        match self.provider {
            crate::Provider::Cloudflare => {
                v["id"] == self.id
                    && v["name"] == name
                    && v["type"] == "TXT"
                    && v["content"]
                        .as_str()
                        .is_some_and(|s| s == self.value || s == format!("\"{}\"", self.value))
            }
            crate::Provider::Aliyun => {
                v["RecordId"] == self.id
                    && v["DomainName"] == self.zone
                    && rr(&name, &self.zone).is_ok_and(|r| v["RR"] == r)
                    && v["Type"] == "TXT"
                    && v["Value"] == self.value
                    && v["Line"] == "default"
            }
        }
    }
    pub fn remove(&self, config: &Config) -> Result<(), String> {
        if config.settings.provider != self.provider {
            return Err(CLEAN.into());
        }
        let a = dns::agent();
        match &config.credentials {
            Credentials::Cloudflare { token } => {
                let path = format!("/zones/{}/dns_records/{}", self.zone, self.id);
                let row = cf(&a, token, "GET", &path, None)?;
                if !self.matches(&row) {
                    return Err(CLEAN.into());
                }
                if cf(&a, token, "DELETE", &path, None)?["id"] != self.id {
                    return Err(CLEAN.into());
                }
            }
            Credentials::Aliyun {
                access_key_id: i,
                access_key_secret: k,
            } => {
                let p = [("RecordId", self.id.as_str())];
                let row = ali(&a, i, k, "DescribeDomainRecordInfo", &p)?;
                if !self.matches(&row) {
                    return Err(CLEAN.into());
                }
                if ali(&a, i, k, "DeleteDomainRecord", &p)?["RecordId"] != self.id {
                    return Err(CLEAN.into());
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
use mock::{ali, cf, resolve};
#[cfg(test)]
pub(super) mod mock {
    use super::*;
    use std::cell::RefCell;
    #[derive(Default)]
    struct Dns {
        denied: bool,
        row: Option<Value>,
        removed: usize,
    }
    thread_local! {static DNS:RefCell<Dns>=RefCell::new(Dns::default());}
    pub fn reset(denied: bool) {
        DNS.with_borrow_mut(|d| {
            *d = Dns {
                denied,
                ..Default::default()
            }
        })
    }
    pub fn removed() -> usize {
        DNS.with_borrow(|d| d.removed)
    }
    pub fn resolve(_: &str, kind: &str) -> Result<Vec<Value>, String> {
        Ok(DNS.with_borrow(|d| {
            if kind == "TXT"
                && let Some(row) = d.row.as_ref()
            {
                vec![json!({"data":row.get("content").unwrap_or(&row["Value"])})]
            } else {
                vec![]
            }
        }))
    }
    pub fn cf(
        _: &ureq::Agent,
        _: &str,
        m: &str,
        path: &str,
        body: Option<Value>,
    ) -> Result<Value, String> {
        DNS.with_borrow_mut(|d| match m {
            "GET" if path.starts_with("/zones?") => {
                Ok(json!([{"name":"host.example.test","id":"zone"}]))
            }
            "POST" if d.denied => Err(DENIED.into()),
            "POST" => {
                let mut v = body.unwrap();
                assert_eq!(v["type"], "TXT");
                v["id"] = json!("created");
                d.row = Some(v.clone());
                Ok(v)
            }
            "GET" => Ok(d.row.clone().unwrap()),
            "DELETE" => {
                assert!(path.ends_with("/created"));
                d.removed += 1;
                Ok(d.row.take().unwrap())
            }
            _ => panic!(),
        })
    }
    pub fn ali(
        _: &ureq::Agent,
        _: &str,
        _: &str,
        action: &str,
        p: &[(&str, &str)],
    ) -> Result<Value, String> {
        DNS.with_borrow_mut(|d| match action {
            "DescribeDomains" => Ok(
                json!({"Domains":{"Domain":[{"DomainName":"host.example.test"}]},"TotalCount":1}),
            ),
            "AddDomainRecord" if d.denied => Err(DENIED.into()),
            "AddDomainRecord" => {
                let mut v = json!({"RecordId":"created"});
                for (k, val) in p {
                    v[*k] = json!(val)
                }
                assert_eq!(v["Type"], "TXT");
                d.row = Some(v.clone());
                Ok(v)
            }
            "DescribeDomainRecordInfo" => Ok(d.row.clone().unwrap()),
            "DeleteDomainRecord" => {
                assert_eq!(p, [("RecordId", "created")]);
                d.removed += 1;
                Ok(d.row.take().unwrap())
            }
            _ => panic!(),
        })
    }
    #[test]
    fn changed_record_preserved() {
        reset(false);
        let c = super::super::tests::config();
        let record = create(&c, &"a".repeat(43)).unwrap();
        DNS.with_borrow_mut(|d| d.row.as_mut().unwrap()["content"] = json!("other"));
        assert!(record.remove(&c).is_err());
        assert_eq!(removed(), 0);
    }
}
