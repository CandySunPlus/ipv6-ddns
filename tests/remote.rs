use ipv6_ddns::{remote::*, *};
use serde_json::json;
use std::net::Ipv6Addr;
fn ip() -> Ipv6Addr {
    "2606:4700:1234::8023".parse().unwrap()
}
fn fixture() -> (Snapshot, Vec<Candidate>) {
    let snapshot = Snapshot {
        settings: Some(serde_json::from_value(json!({"domain":"home.example.com"})).unwrap()),
        phase: Phase::Success,
        address: Some(ip()),
        last_run: Some(1000),
        remote_publication: Publication::new("home.example.com", ip(), 1000, true),
        ..Default::default()
    };
    let candidates = vec![Candidate {
        address: ip(),
        kind: AddressKind::Stable,
        metric: 1,
        preferred_lifetime: 10000,
    }];
    (snapshot, candidates)
}
#[test]
fn publication_tracks_success_and_local_identity() {
    let (mut s, mut c) = fixture();
    assert!(status(&s, &c, 1001).publication.is_some());
    assert!(status(&s, &c, 999).publication.is_none());
    assert!(status(&s, &c, 1360).publication.is_none());
    assert!(status(&s, &[], 1001).publication.is_none());
    c[0].preferred_lifetime = 0;
    assert!(status(&s, &c, 1001).publication.is_none());
    c[0].preferred_lifetime = 100;
    c[0].kind = AddressKind::Temporary;
    assert!(status(&s, &c, 1001).publication.is_none());
    c[0].kind = AddressKind::Stable;
    s.settings.as_mut().unwrap().domain = "other.example.com".into();
    assert!(status(&s, &c, 1001).publication.is_none());
    s.settings.as_mut().unwrap().domain = "home.example.com".into();
    s.phase = Phase::Failed;
    assert!(status(&s, &c, 1001).publication.is_none());
    s.phase = Phase::Running;
    assert!(status(&s, &c, 1001).publication.is_some());
    assert!(status(&s, &c, 1360).publication.is_none());
}
#[test]
fn legacy_and_restart_have_no_publication_or_capability() {
    let s: Snapshot = serde_json::from_value(json!({"settings":null,"automatic":false,"phase":"Idle","message":"","address":null,"last_run":null,"next_run":null})).unwrap();
    let value = serde_json::to_value(status(&s, &[], 1000)).unwrap();
    assert_eq!(value["publication"], Value::Null);

    assert_eq!(value["pre_login_supported"], false);
    for secret in ["credentials", "token", "access_key_secret"] {
        assert!(!value.to_string().contains(secret));
    }
}
use serde_json::Value;
#[test]
fn cloudflare_requires_explicit_exact_dns_only_confirmation() {
    let mut record =
        json!({"name":"home.example.com","type":"AAAA","content":ip().to_string(),"proxied":false});
    assert!(cloudflare_dns_only(&record, "home.example.com", ip()));
    assert!(cloudflare_dns_only(
        &json!([record.clone()]),
        "home.example.com",
        ip()
    ));
    assert!(!cloudflare_dns_only(
        &json!([record.clone(), record.clone()]),
        "home.example.com",
        ip()
    ));
    for v in [json!(true), json!(null), json!("false")] {
        record["proxied"] = v;
        assert!(!cloudflare_dns_only(&record, "home.example.com", ip()));
    }
    record["proxied"] = json!(false);
    record["content"] = json!("2606:4700:1234::abcd");
    assert!(!cloudflare_dns_only(&record, "home.example.com", ip()));
    assert!(Publication::new("home.example.com", ip(), 1000, false).is_none());
    assert!(Publication::new("home.example.com", "::1".parse().unwrap(), 1000, true).is_none());
}
#[test]
fn cannot_extend_a_lease_or_reuse_after_address_rotation() {
    let (mut s, c) = fixture();
    s.remote_publication.as_mut().unwrap().expires_at += 1;
    assert!(status(&s, &c, 1001).publication.is_none());
    s.remote_publication = Publication::new("home.example.com", ip(), 1000, true);
    s.address = Some("2606:4700:1234::abcd".parse().unwrap());
    assert!(status(&s, &c, 1001).publication.is_none());
}
