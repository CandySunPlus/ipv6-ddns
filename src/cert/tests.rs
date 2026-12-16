use super::*;
use crate::{Credentials, Provider};
use serde_json::json;

const HOST: &str = "host.example.test";
pub(super) fn config() -> Config {
    Config {
        settings: serde_json::from_value(json!({"domain":HOST,"auto_tls":true})).unwrap(),
        credentials: Credentials::Cloudflare {
            token: "fixture".into(),
        },
    }
}
fn issued() -> (Pair, RootCertStore) {
    let ca_key = rcgen::KeyPair::generate().unwrap();
    let mut params = rcgen::CertificateParams::default();
    params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    let ca = params.self_signed(&ca_key).unwrap();
    let issuer = rcgen::Issuer::new(params, ca_key);
    let key = rcgen::KeyPair::generate().unwrap();
    let mut params = rcgen::CertificateParams::new(vec![HOST.into()]).unwrap();
    params.not_before = ::time::OffsetDateTime::now_utc() - ::time::Duration::minutes(5);
    params.not_after = params.not_before + ::time::Duration::days(64);
    params.use_authority_key_identifier_extension = true;
    let cert = params.signed_by(&key, &issuer).unwrap();
    let mut roots = RootCertStore::empty();
    roots.add(ca.der().clone()).unwrap();
    (
        Pair {
            chain: cert.pem() + &ca.pem(),
            key: key.serialize_pem(),
        },
        roots,
    )
}
fn save(_: &[u8]) -> Result<(), String> {
    Ok(())
}
#[test]
fn renewal_clocks_and_reboot() {
    for days in [90, 64, 45] {
        let start = 1_700_000_000;
        let end = start + 86400 * days;
        let next = renewal(start, end);
        assert_eq!(next, start + days * 57600);
        let mut s = State {
            domain: HOST.into(),
            ..Default::default()
        };
        s.status.next = next;
        let restored = State::load(Some(serde_json::to_vec(&s).unwrap())).unwrap();
        assert!(!restored.due_at(&config(), next - 1));
        assert!(restored.due_at(&config(), next + 86400));
    }
    assert_eq!(ari_time(2, 10, 20, 25, 7), Some(17));
    assert_eq!(ari_time(22, 10, 20, 25, 7), Some(22));
    assert_eq!(ari_time(2, 10, 26, 25, 7), None);
}
#[test]
fn default_off_and_cancel() {
    let settings: crate::Settings = serde_json::from_value(json!({"domain":HOST})).unwrap();
    assert!(!settings.auto_tls);
    export(None, |_| panic!("created file"), || panic!("requested key")).unwrap();
}
#[test]
fn issue_retry_rotate_export() {
    let c = config();
    let mut s = State::default();
    let (first, roots) = issued();
    s.attempt(&c, save, roots, |_| Ok(first.clone()));
    let saved = s.pair(HOST).expect(&s.status.message);
    // rcgen uses CRLF on Windows. The published chain is normalized to LF.
    let first_chain = first.chain.replace("\r\n", "\n");
    assert_eq!(saved.chain, first_chain);
    let public = saved.clone().public();
    assert!(!serde_json::to_string(&public).unwrap().contains("PRIVATE"));
    assert!(s.identifier().is_some());
    let (info, leaf) = public.info().unwrap();
    assert!(info.contains(HOST));
    assert_eq!(leaf.matches("BEGIN CERTIFICATE").count(), 1);
    assert!(first_chain.starts_with(&leaf));
    assert_eq!(public.matching_key(saved).unwrap(), first.key);
    assert!(!format!("{first:?}").contains("PRIVATE"));
    assert!(
        !serde_json::to_string(&s.status())
            .unwrap()
            .contains("PRIVATE")
    );
    assert!(s.pair("other.example.test").is_none());
    s.ari_poll = s.status.next;
    s.attempt(&c, save, RootCertStore::empty(), |_| {
        panic!("duplicate order")
    });
    let (next, roots) = issued();
    let mut bad = next.clone();
    bad.key = first.key.clone();
    for (pair, write) in [
        (bad, save as Save),
        (next.clone(), (|_| Err("disk".into())) as Save),
    ] {
        s.status.next = 0;
        s.attempt(&c, write, roots.clone(), |_| Ok(pair));
        assert_eq!(s.pair(HOST).unwrap().chain, first_chain);
        assert_eq!(s.status().activity, Activity::Failed);
        assert!(s.status.next > now());
    }
    s.status.next = 0;
    s.attempt(&c, save, roots.clone(), |_| Ok(next.clone()));
    let saved = s.pair(HOST).unwrap();
    assert_eq!(saved.chain, next.chain.replace("\r\n", "\n"));
    assert_eq!(s.status().activity, Activity::Idle);
    assert!(public.matching_key(saved).is_err());
    let mut changed = c;
    changed.settings.domain = "other.example.test".into();
    s.attempt(&changed, save, roots, |_| Ok(next));
    assert!(s.pair(HOST).is_none() && s.pair(&changed.settings.domain).is_none());
}
#[test]
fn fresh_dns_failure_cleanup_and_denied() {
    let mut c = config();
    for provider in [Provider::Cloudflare, Provider::Aliyun] {
        c.settings.provider = provider;
        if provider == Provider::Aliyun {
            c.credentials = Credentials::Aliyun {
                access_key_id: "id".into(),
                access_key_secret: "fixture".into(),
            }
        }
        let mut s = State::default();
        provider::mock::reset(false);
        s.attempt(&c, save, RootCertStore::empty(), |s| {
            s.pending = Some(provider::create(&c, &"a".repeat(43))?);
            assert!(provider::propagated(HOST, &"a".repeat(43)));
            Err("模拟授权失败".into())
        });
        assert_eq!(s.status.message, "模拟授权失败");
        assert!(!s.pending());
        assert_eq!(provider::mock::removed(), 1);
        provider::mock::reset(true);
        s.status.next = 0;
        s.attempt(&c, save, RootCertStore::empty(), |_| {
            provider::create(&c, &"a".repeat(43))?;
            panic!("unauthorized")
        });
        assert!(s.status.message.contains("权限"));
        assert_eq!(provider::mock::removed(), 0);
        assert!(!s.due(&c));
    }
}

// No sockets. The real instant-acme client generates the JWS, DNS value and CSR.
// This synthetic CA signs the CSR and forces a new authorization on every order.
struct Ca {
    issuer: std::sync::Arc<rcgen::Issuer<'static, rcgen::KeyPair>>,
    pem: String,
    leaf: std::sync::Arc<std::sync::Mutex<Option<String>>>,
}
impl instant_acme::HttpClient for Ca {
    fn request(
        &self,
        request: http::Request<instant_acme::BodyWrapper<bytes::Bytes>>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<instant_acme::BytesResponse, instant_acme::Error>,
                > + Send,
        >,
    > {
        use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
        use http_body_util::BodyExt;
        let issuer = self.issuer.clone();
        let pem = self.pem.clone();
        let saved = self.leaf.clone();
        Box::pin(async move {
            let (parts, body) = request.into_parts();
            assert_eq!(parts.uri.host(), Some("acme.invalid"));
            let path = parts.uri.path();
            let mut response = http::Response::builder().header("Replay-Nonce", "Zml4dHVyZQ");
            let bytes = body.collect().await.unwrap().to_bytes();
            let payload = || {
                let jws: Value = serde_json::from_slice(&bytes).unwrap();
                serde_json::from_slice::<Value>(
                    &B64.decode(jws["payload"].as_str().unwrap()).unwrap(),
                )
                .unwrap()
            };
            let mut leaf = saved.lock().unwrap();
            let order = |state: &str| json!({"status":state,"authorizations":["https://acme.invalid/auth"],"finalize":"https://acme.invalid/final","certificate":if state=="valid"{Some("https://acme.invalid/cert")}else{None}});
            let value = match path {
                "/directory" => {
                    json!({"newNonce":"https://acme.invalid/nonce","newAccount":"https://acme.invalid/account","newOrder":"https://acme.invalid/new"})
                }
                "/nonce" => json!({}),
                "/account" => {
                    let v = payload();
                    assert!(v.get("contact").is_none() || v["contact"] == json!([]));
                    assert_eq!(v["termsOfServiceAgreed"], true);
                    response = response
                        .status(201)
                        .header("Location", "https://acme.invalid/user");
                    json!({"status":"valid"})
                }
                "/new" => {
                    assert_eq!(
                        payload()["identifiers"],
                        json!([{"type":"dns","value":HOST}])
                    );
                    response = response
                        .status(201)
                        .header("Location", "https://acme.invalid/order");
                    order("pending")
                }
                "/auth" => {
                    json!({"status":"pending","identifier":{"type":"dns","value":HOST},"challenges":[{"type":"dns-01","url":"https://acme.invalid/dns","token":"c3ludGhldGlj","status":"pending"}]})
                }
                "/dns" => {
                    json!({"type":"dns-01","url":"https://acme.invalid/dns","status":"valid"})
                }
                "/order" => order(if leaf.is_some() { "valid" } else { "ready" }),
                "/final" => {
                    let der = B64.decode(payload()["csr"].as_str().unwrap()).unwrap();
                    let csr =
                        rcgen::CertificateSigningRequestParams::from_der(&der.into()).unwrap();
                    *leaf = Some(csr.signed_by(&issuer).unwrap().pem() + &pem);
                    order("valid")
                }
                "/cert" => Value::Null,
                _ => panic!("unexpected mock resource"),
            };
            let body = if path == "/cert" {
                leaf.take().unwrap()
            } else {
                value.to_string()
            };
            Ok(response
                .body(http_body_util::Full::new(bytes::Bytes::from(body)))
                .unwrap()
                .into())
        })
    }
}
#[test]
fn acme_client_two_fresh_authorizations() {
    let c = config();
    let key = rcgen::KeyPair::generate().unwrap();
    let mut params = rcgen::CertificateParams::default();
    params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    let cert = params.self_signed(&key).unwrap();
    let issuer = std::sync::Arc::new(rcgen::Issuer::new(params, key));
    let mut roots = RootCertStore::empty();
    roots.add(cert.der().clone()).unwrap();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let mut s = State::default();
    let mut previous = String::new();
    for _ in 0..2 {
        provider::mock::reset(false);
        let ca = Ca {
            issuer: issuer.clone(),
            pem: cert.pem(),
            leaf: Default::default(),
        };
        s.status.next = 0;
        s.attempt(&c, save, roots.clone(), |s| {
            rt.block_on(s.order(
                &c,
                save,
                Account::builder_with_http(Box::new(ca)),
                "https://acme.invalid/directory",
            ))
        });
        assert_eq!(s.failures, 0, "{}", s.status.message);
        let chain = s.pair(HOST).unwrap().chain;
        assert_ne!(chain, previous);
        previous = chain;
        assert_eq!(provider::mock::removed(), 1);
        s = State::load(Some(serde_json::to_vec(&s).unwrap())).unwrap();
    }
}

#[test]
fn snapshot_files_match_and_refuse_overwrite() {
    use std::fs;
    let (pair, roots) = issued();
    let public = pair.clone().public();
    let (_, leaf) = public.info().unwrap();
    let mut random = [0u8; 16];
    getrandom::getrandom(&mut random).unwrap();
    let dir = std::env::temp_dir().join(format!("ddns-test-{:x}", u128::from_le_bytes(random)));
    let builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        let mut builder = builder;
        builder.mode(0o700).create(&dir).unwrap();
    }
    #[cfg(not(unix))]
    builder.create(&dir).unwrap();
    let create = |path: &std::path::Path| fs::File::create_new(path).map_err(|_| "exists".into());
    let key_path = dir.join("privkey.pem");
    export(Some(&dir.join("server.crt")), create, || Ok(leaf.clone())).unwrap();
    export(Some(&dir.join("fullchain.pem")), create, || {
        Ok(public.chain.clone())
    })
    .unwrap();
    export(Some(&key_path), create, || {
        public.matching_key(pair.clone())
    })
    .unwrap();
    assert!(export(Some(&key_path), create, || Ok(String::new())).is_err());
    let saved = Pair {
        key: fs::read_to_string(&key_path).unwrap(),
        chain: fs::read_to_string(dir.join("fullchain.pem")).unwrap(),
    };
    assert!(saved.verify(HOST, roots).is_ok());
    assert_eq!(
        saved.info().unwrap().1,
        fs::read_to_string(dir.join("server.crt")).unwrap()
    );
    assert!(!saved.chain.contains("PRIVATE"));
    fs::remove_dir_all(dir).unwrap();
}
