use super::Activity;
use crate::Snapshot;

impl Snapshot {
    /// A single local-time line, independent of AAAA status and diagnostic text.
    pub fn https_summary(&self, ready: bool, at: u64, local: impl Fn(u64) -> String) -> String {
        let s = &self.tls_status;
        let enabled = self.settings.as_ref().is_some_and(|cfg| cfg.auto_tls);
        let valid = s.issued != 0 && s.issued <= at && at < s.expires;
        let expired = s.expires != 0 && at >= s.expires;
        let retry = |reason: &str| {
            if s.next > at {
                format!("{reason} · 本地 {} 重试", local(s.next))
            } else {
                format!("{reason} · 等待重试")
            }
        };
        let state = if !ready {
            "状态未知".into()
        } else if !enabled {
            "未开启".into()
        } else if s.activity == Activity::Unreadable {
            "证书存储不可读".into()
        } else if valid {
            let label = match s.activity {
                Activity::Failed => "续签失败，旧证仍有效",
                Activity::Busy => "处理中，当前证书有效",
                _ if s.expires - at <= 7 * 86400 => "即将到期",
                _ => "有效",
            };
            format!("{label} · 本地 {} 到期", local(s.expires))
        } else if s.activity == Activity::Busy {
            if expired {
                "已过期，处理中".into()
            } else {
                "正在处理，暂无有效证书".into()
            }
        } else if s.activity == Activity::Failed {
            retry(if expired {
                "已过期，续签失败"
            } else {
                "签发失败，暂无有效证书"
            })
        } else if expired {
            "已过期，等待重新签发".into()
        } else if s.expires != 0 {
            "证书尚未生效".into()
        } else {
            "等待签发".into()
        };
        format!("HTTPS 证书  {state}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Phase, cert::Status};
    #[test]
    fn compact_line_uses_saved_settings_and_local_time_only() {
        let mut s = Snapshot {
            phase: Phase::Failed,
            message: "AAAA failure".into(),
            ..Default::default()
        };
        let show = |s: &Snapshot| s.https_summary(true, 100, |stamp| format!("local-{stamp}"));
        assert!(show(&s).contains("未开启"));
        s.settings = Some(
            serde_json::from_str(r#"{"domain":"host.example.test","auto_tls":true}"#).unwrap(),
        );
        assert!(show(&s).contains("等待签发"));
        s.tls_status = Status {
            message: "sensitive fixture".into(),
            issued: 12,
            expires: 900000,
            next: 700000,
            ..Default::default()
        };
        assert_eq!(show(&s), "HTTPS 证书  有效 · 本地 local-900000 到期");
        s.tls_status.expires = 110;
        assert!(show(&s).contains("即将到期"));
        s.tls_status.activity = Activity::Failed;
        assert!(show(&s).contains("续签失败，旧证仍有效"));
        s.tls_status.expires = 100;
        assert!(show(&s).contains("已过期，续签失败 · 本地 local-700000 重试"));
        s.tls_status.expires = 0;
        assert!(show(&s).contains("签发失败，暂无有效证书"));
        s.tls_status.activity = Activity::Busy;
        assert!(show(&s).contains("正在处理"));
        s.tls_status.activity = Activity::Unreadable;
        assert!(show(&s).contains("存储不可读"));
        assert_eq!(
            s.https_summary(false, 100, |_| panic!()),
            "HTTPS 证书  状态未知"
        );
        s.settings.as_mut().unwrap().auto_tls = false;
        assert!(show(&s).contains("未开启"));
    }
}
