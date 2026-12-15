//! Separate, service-owned ACME journal. Neither account nor DNS secrets enter Status.
mod provider;
mod summary;
use crate::Config;
use instant_acme::{
    Account, AuthorizationStatus, ChallengeType, Identifier, LetsEncrypt, NewAccount, NewOrder,
    OrderStatus, RetryPolicy,
};
use rustls::{
    RootCertStore,
    client::{WebPkiServerVerifier, danger::ServerCertVerifier},
    pki_types::{ServerName, UnixTime},
    sign::CertifiedKey,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use x509_parser::prelude::*;
const ACME: &str = "ACME 请求失败，检查网络、CAA 或签发限制";
const INVALID: &str = "证书链、域名、有效期或密钥校验失败";
const STORAGE: &str = "证书安全存储失败";
const CLEAN: &str = "TXT 清理失败，请核查记录和删除权限";
pub type Save = fn(&[u8]) -> Result<(), String>;
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Activity {
    #[default]
    Idle,
    Busy,
    Failed,
    Unreadable,
}

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub struct Status {
    #[serde(default)]
    pub activity: Activity,
    pub message: String,
    pub issued: u64,
    pub expires: u64,
    pub next: u64,
}
impl Status {
    pub fn dates(&self) -> String {
        let date = |t: u64| {
            if t == 0 {
                "—".into()
            } else {
                ::time::OffsetDateTime::from_unix_timestamp(t as i64)
                    .ok()
                    .and_then(|d| {
                        d.format(::time::macros::format_description!(
                            "[month]-[day] [hour]:[minute]"
                        ))
                        .ok()
                    })
                    .unwrap_or_default()
            }
        };
        format!(
            "UTC 签发 {}  到期 {}  下次 {}",
            date(self.issued),
            date(self.expires),
            date(self.next)
        )
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Pair {
    pub chain: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub key: String,
}
impl std::fmt::Debug for Pair {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("[protected TLS pair]")
    }
}
impl Pair {
    // A PEM reader can silently skip unrelated blocks. Only publish normalized certificates.
    fn normalize(&mut self) -> Result<(), String> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let mut pem = String::new();
        for item in rustls_pemfile::read_all(&mut self.chain.as_bytes()) {
            let rustls_pemfile::Item::X509Certificate(cert) = item.map_err(|_| INVALID)? else {
                return Err(INVALID.into());
            };
            parse_x509_certificate(&cert).map_err(|_| INVALID)?;
            pem.push_str("-----BEGIN CERTIFICATE-----\n");
            for line in STANDARD.encode(cert.as_ref()).as_bytes().chunks(64) {
                pem.push_str(std::str::from_utf8(line).map_err(|_| INVALID)?);
                pem.push('\n');
            }
            pem.push_str("-----END CERTIFICATE-----\n");
        }
        self.chain = pem;
        Ok(())
    }
    pub fn public(mut self) -> Self {
        self.key.clear();
        self
    }
    fn verify(&self, domain: &str, roots: RootCertStore) -> Result<(u64, u64), String> {
        let certs = rustls_pemfile::certs(&mut self.chain.as_bytes())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| INVALID)?;
        let key = rustls_pemfile::private_key(&mut self.key.as_bytes())
            .map_err(|_| INVALID)?
            .ok_or(INVALID)?;
        let provider = rustls::crypto::ring::default_provider();
        let ck = CertifiedKey::from_der(certs, key, &provider).map_err(|_| INVALID)?;
        ck.keys_match().map_err(|_| INVALID)?;
        let (leaf, rest) = ck.cert.split_first().ok_or(INVALID)?;
        let (_, parsed) = parse_x509_certificate(leaf).map_err(|_| INVALID)?;
        let san = parsed
            .subject_alternative_name()
            .map_err(|_| INVALID)?
            .ok_or(INVALID)?;
        if !matches!(san.value.general_names.as_slice(),[GeneralName::DNSName(n)] if *n==domain) {
            return Err(INVALID.into());
        }
        let name = ServerName::try_from(domain).map_err(|_| INVALID)?;
        WebPkiServerVerifier::builder_with_provider(roots.into(), provider.into())
            .build()
            .map_err(|_| INVALID)?
            .verify_server_cert(leaf, rest, &name, &[], UnixTime::now())
            .map_err(|_| INVALID)?;
        Ok((
            parsed.validity().not_before.timestamp() as u64,
            parsed.validity().not_after.timestamp() as u64,
        ))
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct State {
    domain: String,
    account: Option<Value>,
    pending: Option<provider::Record>,
    pair: Option<Pair>,
    status: Status,
    failures: u32,
    #[serde(default)]
    ari_poll: u64,
    #[serde(default)]
    ari: bool,
}
impl State {
    pub fn domain(&self) -> &str {
        &self.domain
    }
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }
    pub fn load(data: Option<Vec<u8>>) -> Result<Self, String> {
        data.map(|d| serde_json::from_slice(&d).map_err(|_| STORAGE.to_string()))
            .transpose()
            .map(Option::unwrap_or_default)
    }
    pub fn restore(data: Option<Vec<u8>>) -> Result<Self, String> {
        let mut s = Self::load(data)?;
        if let Some(pair) = s.pair.as_mut() {
            let roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
            if pair
                .normalize()
                .and_then(|_| pair.verify(&s.domain, roots))
                .ok()
                != Some((s.status.issued, s.status.expires))
            {
                s.pair = None;
                s.status.issued = 0;
                s.status.expires = 0;
                if s.failures == 0 {
                    s.status.next = 0;
                }
                s.status.message = "证书过期或无效，等待重新签发".into();
            }
        }
        Ok(s)
    }
    pub fn status(&self) -> Status {
        let mut status = self.status.clone();
        if self.failures > 0 {
            status.activity = Activity::Failed;
        }
        status
    }
    pub fn pair(&self, domain: &str) -> Option<Pair> {
        if self.domain == domain && now() >= self.status.issued && now() < self.status.expires {
            self.pair.clone()
        } else {
            None
        }
    }
    fn save(&self, save: Save) -> Result<(), String> {
        let data = serde_json::to_vec(self).map_err(|_| STORAGE)?;
        if data.len() > 24000 {
            return Err(STORAGE.into());
        }
        save(&data).map_err(|_| STORAGE.into())
    }
    pub fn due(&self, config: &Config) -> bool {
        self.due_at(config, now())
    }
    fn due_at(&self, c: &Config, t: u64) -> bool {
        (self.pending.is_some() || c.settings.auto_tls)
            && (self.domain != c.settings.domain
                || t >= self.status.next
                || (self.pair.is_some() && self.failures == 0 && t >= self.ari_poll))
    }
    fn publish(&mut self, mut pair: Pair, roots: RootCertStore, save: Save) -> Result<(), String> {
        pair.normalize()?;
        let (issued, expires) = pair.verify(&self.domain, roots)?;
        let next = renewal(issued, expires);
        if next <= now() {
            return Err(INVALID.into());
        }
        let mut staged = self.clone();
        staged.pair = Some(pair);
        staged.failures = 0;
        staged.ari = false;
        staged.ari_poll = 0;
        staged.status = Status {
            activity: Activity::Idle,
            issued,
            expires,
            next,
            message: "HTTPS 证书有效，将自动续签".into(),
        };
        staged.save(save)?;
        *self = staged;
        Ok(())
    }
    fn cleanup(&mut self, c: &Config, save: Save) -> Result<(), String> {
        if let Some(r) = &self.pending {
            r.remove(c).map_err(|_| CLEAN)?;
            self.pending = None;
            self.save(save)?;
        }
        Ok(())
    }
    pub fn run(&mut self, c: &Config, save: Save) {
        if self.domain == c.settings.domain
            && self.pair.is_some()
            && self.pending.is_none()
            && now() < self.status.next
            && self.failures == 0
        {
            self.ari_poll = now() + 21600;
            if let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                let _ = rt.block_on(async {
                    tokio::time::timeout(Duration::from_secs(30), self.refresh_ari()).await
                });
            }
            let _ = self.save(save);
            return;
        }
        self.attempt(
            c,
            save,
            RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned()),
            |s| {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|_| ACME)?;
                runtime.block_on(async {
                    tokio::time::timeout(Duration::from_secs(1100), s.issue(c, save))
                        .await
                        .map_err(|_| "签发超时")?
                })
            },
        );
    }
    fn attempt(
        &mut self,
        c: &Config,
        save: Save,
        roots: RootCertStore,
        issue: impl FnOnce(&mut Self) -> Result<Pair, String>,
    ) {
        if !self.due(c) {
            return;
        }
        if self.domain != c.settings.domain {
            self.domain = c.settings.domain.clone();
            self.pair = None;
            self.status = Status::default();
            self.failures = 0;
        }
        let result = (|| {
            self.cleanup(c, save)?;
            if !c.settings.auto_tls {
                return Ok(());
            }
            let result = issue(self);
            self.cleanup(c, save)?;
            self.publish(result?, roots, save)
        })();
        if let Err(e) = result {
            self.status.message = e;
            self.status.next = now() + (300u64 << self.failures.min(7)).min(21600);
            self.failures = self.failures.saturating_add(1);
            let _ = self.save(save);
        }
    }
    fn identifier(&self) -> Option<instant_acme::CertificateIdentifier<'static>> {
        let leaf = rustls_pemfile::certs(&mut self.pair.as_ref()?.chain.as_bytes())
            .next()?
            .ok()?;
        Some(
            instant_acme::CertificateIdentifier::try_from(&leaf)
                .ok()?
                .into_owned(),
        )
    }
    async fn refresh_ari(&mut self) -> Option<()> {
        let id = self.identifier()?;
        let account = Account::builder()
            .ok()?
            .from_credentials(serde_json::from_value(self.account.clone()?).ok()?)
            .await
            .ok()?;
        let (info, delay) = account.renewal_info(&id).await.ok()?;
        let window = info.suggested_window;
        let start = u64::try_from(window.start.unix_timestamp()).ok()?;
        let end = u64::try_from(window.end.unix_timestamp()).ok()?;
        let mut random = [0; 8];
        getrandom::getrandom(&mut random).ok()?;
        let selected = ari_time(
            now(),
            start,
            end,
            self.status.expires,
            u64::from_ne_bytes(random),
        )?;
        if !self.ari || !(start..end).contains(&self.status.next) || now() >= start {
            self.status.next = selected;
        }
        self.ari_poll = now() + delay.as_secs().clamp(60, 86400);
        self.status.message = "HTTPS 证书有效，按 CA 建议续签".into();
        self.ari = true;
        Some(())
    }
    async fn issue(&mut self, c: &Config, save: Save) -> Result<Pair, String> {
        let builder = Account::builder().map_err(|_| ACME)?;
        self.order(c, save, builder, LetsEncrypt::Production.url())
            .await
    }
    async fn order(
        &mut self,
        c: &Config,
        save: Save,
        builder: instant_acme::AccountBuilder,
        url: &str,
    ) -> Result<Pair, String> {
        let account = if let Some(v) = &self.account {
            builder
                .from_credentials(serde_json::from_value(v.clone()).map_err(|_| STORAGE)?)
                .await
                .map_err(|_| ACME)?
        } else {
            let (account, credentials) = builder
                .create(
                    &NewAccount {
                        contact: &[],
                        terms_of_service_agreed: true,
                        only_return_existing: false,
                    },
                    url.into(),
                    None,
                )
                .await
                .map_err(|_| ACME)?;
            self.account = Some(serde_json::to_value(credentials).map_err(|_| STORAGE)?);
            self.save(save)?;
            account
        };
        let names = [Identifier::Dns(self.domain.clone())];
        let mut request = NewOrder::new(&names);
        if self.ari
            && self.failures == 0
            && let Some(id) = self.identifier()
        {
            request = request.replaces(id);
        }
        let mut order = account.new_order(&request).await.map_err(|_| ACME)?;
        let mut auths = order.authorizations();
        while let Some(auth) = auths.next().await {
            let mut auth = auth.map_err(|_| ACME)?;
            if auth.identifier().to_string() != self.domain {
                return Err(INVALID.into());
            }
            match auth.status {
                AuthorizationStatus::Valid => continue,
                AuthorizationStatus::Pending => (),
                _ => return Err(ACME.into()),
            }
            if self.pending.is_some() {
                return Err(ACME.into());
            }
            let mut challenge = auth.challenge(ChallengeType::Dns01).ok_or(ACME)?;
            let value = challenge.key_authorization().dns_value();
            self.pending = Some(provider::create(c, &value)?);
            self.save(save)?;
            let mut propagated = false;
            for _ in 0..48 {
                #[cfg(not(test))]
                tokio::time::sleep(Duration::from_secs(15)).await;
                if provider::propagated(&self.domain, &value) {
                    propagated = true;
                    break;
                }
            }
            if !propagated {
                return Err("等待 TXT 传播超时".into());
            }
            challenge.set_ready().await.map_err(|_| ACME)?;
        }
        if order
            .poll_ready(&RetryPolicy::default())
            .await
            .map_err(|_| ACME)?
            != OrderStatus::Ready
        {
            return Err(ACME.into());
        }
        let key = order.finalize().await.map_err(|_| ACME)?;
        let chain = order
            .poll_certificate(&RetryPolicy::default())
            .await
            .map_err(|_| ACME)?;
        Ok(Pair { key, chain })
    }
}

impl Pair {
    pub fn info(&self) -> Result<(String, String), String> {
        let (_, pem) = parse_x509_pem(self.chain.as_bytes()).map_err(|_| INVALID)?;
        let cert = pem.parse_x509().map_err(|_| INVALID)?;
        let san = cert
            .subject_alternative_name()
            .map_err(|_| INVALID)?
            .ok_or(INVALID)?;
        let [GeneralName::DNSName(name)] = san.value.general_names.as_slice() else {
            return Err(INVALID.into());
        };
        let end = "-----END CERTIFICATE-----";
        let leaf = format!("{}{end}\n", self.chain.split_once(end).ok_or(INVALID)?.0);
        Ok((
            format!(
                "域名 / SAN  {name}\n签发机构  {}\n有效期  {} 至 {}\n序列号  {}\n导出的是快照，续签后请重新导出。",
                cert.issuer(),
                cert.validity().not_before,
                cert.validity().not_after,
                cert.raw_serial_as_string()
            ),
            leaf,
        ))
    }
    pub fn matching_key(&self, current: Pair) -> Result<String, String> {
        if self.chain != current.chain || current.key.is_empty() {
            return Err("证书已更换，请重新查看并导出。".into());
        }
        Ok(current.key)
    }
}
pub fn export(
    path: Option<&std::path::Path>,
    open: impl FnOnce(&std::path::Path) -> Result<std::fs::File, String>,
    get: impl FnOnce() -> Result<String, String>,
) -> Result<(), String> {
    use std::io::Write;
    if let Some(path) = path {
        let pem = get()?;
        let mut f = open(path)?;
        f.write_all(pem.as_bytes())
            .and_then(|_| f.sync_all())
            .map_err(|_| "导出失败，请删除未完成的副本。")?;
    }
    Ok(())
}

fn renewal(start: u64, end: u64) -> u64 {
    end - (end - start) / 3
}
fn ari_time(t: u64, start: u64, end: u64, expiry: u64, random: u64) -> Option<u64> {
    if start >= end || end > expiry {
        return None;
    }
    Some(if t >= start {
        t
    } else {
        start + random % (end - start)
    })
}
#[cfg(test)]
mod tests;
