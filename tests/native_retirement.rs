// Run the launchd state machine against synthetic responses even on Linux.
#[path = "../src/mac/shutdown.rs"]
mod shutdown;

use ipv6_ddns::{AddressPolicy, Config, Credentials, Ipv6Suffix, Request, Snapshot};
use serde_json::json;

#[test]
fn legacy_preference_is_inert_in_storage_and_ipc() {
    for enabled in [true, false] {
        let settings = json!({
            "domain":"host.example.test",
            "address":{"Suffix":"::8023"},
            "prefer_ddns_source":enabled,
            "auto_tls":true
        });
        let old = json!({"settings":settings,"token":"fixture"});
        let config: Config = serde_json::from_value(old).unwrap();
        assert!(config.settings.auto_tls);
        assert_eq!(
            config.settings.address,
            AddressPolicy::Suffix(Ipv6Suffix::parse("::8023").unwrap())
        );
        assert_eq!(
            config.credentials,
            Credentials::Cloudflare {
                token: "fixture".into()
            }
        );
        let saved = serde_json::to_value(&config).unwrap();
        assert!(saved["settings"].get("prefer_ddns_source").is_none());
        assert_eq!(serde_json::from_value::<Config>(saved).unwrap(), config);
        let request: Request = serde_json::from_value(json!({"Save":{
            "settings":settings,"credentials":{"provider":"cloudflare","token":""},"run":false
        }}))
        .unwrap();
        let Request::Save {
            settings,
            credentials,
            run,
        } = request
        else {
            panic!()
        };
        assert!(!run);
        assert_eq!(
            Config::updated(settings, credentials, Some(&config)).unwrap(),
            config
        );
    }
    let mut old = serde_json::to_value(Snapshot::default()).unwrap();
    old["source_preference_error"] = json!("obsolete");
    let snapshot: Snapshot = serde_json::from_value(old).unwrap();
    assert!(
        serde_json::to_value(snapshot)
            .unwrap()
            .get("source_preference_error")
            .is_none()
    );
}

#[test]
fn native_services_have_no_lifetime_writer_or_periodic_reconciler() {
    // Guard the native code on hosts that cannot link either platform SDK.
    for source in [
        include_str!("../src/mac/service.rs"),
        include_str!("../src/win/service.rs"),
        include_str!("../src/mac/network.rs"),
        include_str!("../src/win/network.rs"),
        include_str!("../src/mac/mod.rs"),
        include_str!("../src/win/mod.rs"),
    ] {
        for removed in [
            "source_preference",
            "prefer_ddns_source",
            "reconcile_source",
            "source_due",
            "SetUnicastIpAddressEntry",
            "SIOCAIFADDR_IN6",
            "set_preferred(",
        ] {
            assert!(
                !source.contains(removed),
                "unexpected native write path: {removed}"
            );
        }
    }
}
