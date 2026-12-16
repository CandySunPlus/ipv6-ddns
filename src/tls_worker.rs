fn tick_tls(engine: &Shared, state: &mut Engine) {
    if state.tls_busy || state.tls_broken {
        return;
    }
    let Some(config) = state.config.as_ref().filter(|c| state.tls.due(c)).cloned() else {
        return;
    };
    let mut tls = state.tls.clone();
    state.tls_busy = true;
    let engine = Arc::clone(engine);
    thread::spawn(move || {
        tls.run(&config, platform::store_tls);
        let mut state = engine.lock().unwrap();
        state.tls = tls;
        state.tls_busy = false;
    });
}

impl Engine {
    fn tls_status(&self) -> ipv6_ddns::cert::Status {
        let mut s = ipv6_ddns::cert::Status::default();
        if self.config.as_ref().is_some_and(|c| c.settings.auto_tls) {
            s.message = "等待签发".into();
        } else {
            s.message = "HTTPS 自动签发已关闭".into();
        }
        if let Some(c) = &self.config {
            if self.tls.domain() == c.settings.domain {
                s = self.tls.status()
            }
            if self.tls_broken {
                s.activity = ipv6_ddns::cert::Activity::Unreadable;
                s.message = "无法读取证书存储".into()
            } else if self.tls_busy {
                s.activity = ipv6_ddns::cert::Activity::Busy;
                s.message = "正在处理证书或清理 TXT…".into()
            } else if !c.settings.auto_tls && !self.tls.pending() {
                s = Default::default();
                s.message = "HTTPS 自动签发已关闭".into()
            } else if s.message.is_empty() {
                s.message = "等待签发".into()
            }
        }
        s
    }
    fn tls_reply(&self, error: Option<String>, export: bool, public: bool) -> Reply {
        let mut reply = self.reply(error);
        if export || public {
            reply.tls_pair = self
                .config
                .as_ref()
                .filter(|c| c.settings.auto_tls)
                .and_then(|c| self.tls.pair(&c.settings.domain))
                .map(|p| if public { p.public() } else { p });
        }
        reply
    }
}

#[cfg(test)]
#[test]
fn status_never_exports_credentials() {
    let mut state = Engine::default();
    state.config = Some(Config {
        settings: serde_json::from_value(
            serde_json::json!({"auto_tls":true,"domain":"host.example.test"}),
        )
        .unwrap(),
        credentials: Credentials::Cloudflare {
            token: "mock-dns".into(),
        },
    });
    state.tls=ipv6_ddns::cert::State::load(Some(serde_json::to_vec(&serde_json::json!({
 "domain":"host.example.test","account":"mock-account","pair":{"chain":"mock-public","key":"mock-private"},"status":{"message":"ok","issued":1,"expires":now()+120,"next":now()+90},"failures":0})).unwrap())).unwrap();
    for (key, public) in [(false, false), (false, true), (true, false)] {
        let data = serde_json::to_string(&state.tls_reply(None, key, public)).unwrap();
        assert_eq!(data.contains("mock-private"), key);
        assert_eq!(data.contains("mock-public"), key || public);
        assert!(!data.contains("mock-account") && !data.contains("mock-dns"));
    }
    state.config.as_mut().unwrap().settings.auto_tls = false;
    assert!(state.tls_reply(None, true, false).tls_pair.is_none());
}
