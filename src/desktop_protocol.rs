use crate::{Reply, Snapshot};
use serde_json::Value;

/// Derived from the wire before serde defaults fill in absent values.
/// Never persisted or accepted from the peer as a capability flag.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TlsProtocol {
    #[default]
    Unknown,
    Legacy,
    Current,
}

impl Reply {
    pub fn desktop(data: &[u8]) -> Result<Self, String> {
        let invalid = || "无法读取服务响应。".to_owned();
        let raw: Value = serde_json::from_slice(data).map_err(|_| invalid())?;
        let s = raw.get("snapshot").ok_or_else(invalid)?;
        let settings = s.get("settings");
        let status = s.get("tls_status");
        let flag = settings.and_then(|v| v.get("auto_tls"));
        let protocol = if status.is_some_and(Value::is_object)
            && (flag.is_some_and(Value::is_boolean) || settings.is_some_and(Value::is_null))
        {
            TlsProtocol::Current
        } else if status.is_none()
            && flag.is_none()
            && raw.get("error").is_some_and(Value::is_null)
            && settings.is_some_and(|v| v.is_object() || v.is_null())
        {
            TlsProtocol::Legacy
        } else {
            TlsProtocol::Unknown
        };
        let mut reply: Self = serde_json::from_value(raw).map_err(|_| invalid())?;
        reply.snapshot.tls_protocol = protocol;
        Ok(reply)
    }
}

impl Snapshot {
    pub fn saved_tls(&self) -> bool {
        self.settings.as_ref().is_some_and(|c| c.auto_tls)
    }
    /// Refresh clean forms on a poll. Never discard a pending user decision.
    pub fn tls_draft_after(&self, draft: bool, next: &Self) -> bool {
        if draft == self.saved_tls() && next.tls_protocol == TlsProtocol::Current {
            next.saved_tls()
        } else {
            draft
        }
    }
    pub fn desktop_https(
        &self,
        online: bool,
        draft: bool,
        at: u64,
        local: impl Fn(u64) -> String,
    ) -> String {
        if !online || self.tls_protocol == TlsProtocol::Unknown {
            return "HTTPS 证书  状态未知".into();
        }
        if self.tls_protocol == TlsProtocol::Legacy {
            return "HTTPS 证书  后台需升级 · 请展开设置".into();
        }
        if draft != self.saved_tls() {
            return format!(
                "HTTPS 证书  未保存更改 · 后台{}",
                if self.saved_tls() {
                    "已开启"
                } else {
                    "未开启"
                }
            );
        }
        self.https_summary(true, at, local)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn example() -> Value {
        json!({"snapshot":{"settings":{"domain":"host.example.test"},"phase":"Success","automatic":true,"address":"2001:db8::1","last_run":10,"message":"AAAA OK"},"error":null})
    }
    fn decode(raw: &Value) -> Snapshot {
        Reply::desktop(&serde_json::to_vec(raw).unwrap())
            .unwrap()
            .snapshot
    }
    fn line(s: &Snapshot, online: bool, draft: bool) -> String {
        s.desktop_https(online, draft, 100, |_| String::new())
    }
    #[test]
    fn legacy_aaaa_success_is_not_https_off() {
        let s = decode(&example());
        assert_eq!(s.phase, crate::Phase::Success);
        assert_eq!(s.address.unwrap().to_string(), "2001:db8::1");
        assert!(line(&s, true, false).contains("后台需升级"));
        assert!(line(&s, false, false).contains("状态未知"));
        assert!(Reply::desktop(b"{}").is_err());
        let mut raw = example();
        raw["error"] = json!("failure");
        assert_eq!(decode(&raw).tls_protocol, TlsProtocol::Unknown);
        raw["error"] = Value::Null;
        raw["snapshot"]["settings"]["auto_tls"] = json!(false);
        assert_eq!(decode(&raw).tls_protocol, TlsProtocol::Unknown);
    }
    #[test]
    fn only_acknowledged_tls_settings_are_effective() {
        let mut raw = example();
        raw["snapshot"]["tls_status"] = json!(crate::cert::Status::default());
        raw["snapshot"]["settings"]["auto_tls"] = json!(false);
        let s = decode(&raw);
        assert_eq!(line(&s, true, false), "HTTPS 证书  未开启");
        assert!(line(&s, true, true).contains("未保存更改 · 后台未开启"));
        assert!(!s.saved_tls());
        let mut settings = s.settings.clone().unwrap();
        settings.auto_tls = true;
        let save = crate::Request::Save {
            settings,
            credentials: crate::Credentials::Cloudflare {
                token: String::new(),
            },
            run: false,
        };
        let wire = serde_json::to_vec(&save).unwrap();
        let crate::Request::Save { settings, run, .. } = serde_json::from_slice(&wire).unwrap()
        else {
            panic!()
        };
        assert!(settings.auto_tls && !run);
        assert!(s.tls_draft_after(true, &decode(&raw)));
        assert!(!s.saved_tls());
        raw["snapshot"]["settings"] = json!(settings);
        assert!(s.tls_draft_after(false, &decode(&raw)));
        let s = decode(&raw);
        assert!(line(&s, true, true).contains("等待签发"));
        assert!(line(&s, true, false).contains("未保存更改 · 后台已开启"));
        assert!(line(&s, false, true).contains("状态未知"));
        assert!(json!(s).get("tls_protocol").is_none());
    }
}
