//! Public connection details and the deliberately separate secret view.
use super::{Session, Snapshot};
use std::sync::{Arc, Mutex, Weak};
use std::time::Instant;

#[cfg(target_os = "macos")]
#[path = "connection/mac.rs"]
mod native;
#[cfg(windows)]
#[path = "connection/windows.rs"]
mod native;

const TITLE: &str = "连接信息";
const HELP: &str = "在另一台设备的浏览器中打开此地址。请先安装客户端证书，并在提示时选择它。";
const WARNING: &str = "显示口令前请停止共享屏幕。请勿截图或分享口令。";
const COPY: &str = "复制地址";
const REVEAL: &str = "显示本次口令";
const CLOSE: &str = "关闭";

/// This is the only data sent to the address dialog. Each Session::start
/// allocates a new heartbeat, including when reusing a saved credential.
pub(super) struct Address {
    url: String,
    identity: Weak<Mutex<Option<Instant>>>,
}
impl Address {
    pub(super) fn for_session(session: &Session) -> Option<Self> {
        Self::new(&session.domain, Arc::downgrade(&session.last))
    }
    fn new(host: &str, identity: Weak<Mutex<Option<Instant>>>) -> Option<Self> {
        let domain = ipv6_ddns::dns_name(host).ok()?;
        if domain != host {
            return None;
        }
        Some(Self {
            url: format!("https://{domain}:8443/"),
            identity,
        })
    }
    pub(super) fn reveal(
        &self,
        current: Option<&mut Session>,
        snapshot: &Snapshot,
    ) -> Option<String> {
        let session = current?;
        if !self.identity.ptr_eq(&Arc::downgrade(&session.last))
            || session.status(snapshot) != Ok(true)
        {
            return None;
        }
        Some(session.token.clone())
    }
}

#[derive(PartialEq, Eq)]
enum Choice {
    Close,
    Reveal,
}

#[cfg(any(windows, target_os = "macos"))]
fn fresh_snapshot() -> Option<Snapshot> {
    #[cfg(target_os = "macos")]
    use crate::mac::service::client as status;
    #[cfg(windows)]
    use crate::win::service::remote_status as status;
    let reply = status(ipv6_ddns::Request::Status).ok()?;
    if reply.error.is_some() {
        return None;
    }
    Some(reply.snapshot)
}

#[cfg(any(windows, target_os = "macos"))]
pub(super) fn show(s: &Snapshot) {
    use super::SESSION;
    let address = SESSION.with_borrow_mut(|slot| {
        let session = slot.as_mut()?;
        if session.status(s) != Ok(true) {
            return None;
        }
        Address::for_session(session)
    });
    let Some(address) = address else { return };
    // Neither a RefCell borrow nor a token is held across the first modal.
    let result = present(
        &address,
        native::address,
        || {
            let snapshot = fresh_snapshot()?;
            SESSION.with_borrow_mut(|slot| address.reveal(slot.as_mut(), &snapshot))
        },
        native::secret,
    );
    if result.is_err() {
        rfd::MessageDialog::new()
            .set_title(TITLE)
            .set_description("当前连接已变化或暂不可用。请在可连接时重新打开连接信息。")
            .show();
    }
}

fn present(
    address: &Address,
    open: impl FnOnce(&Address) -> Choice,
    revalidate: impl FnOnce() -> Option<String>,
    display: impl FnOnce(&str),
) -> Result<(), ()> {
    if open(address) == Choice::Reveal {
        let value = revalidate().ok_or(())?;
        display(&value);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_and_reopened_dialog_never_request_secret() {
        let info = Address::new("host.example.test", Weak::new()).unwrap();
        let dummy = "mock-only-passcode";
        let public = |data: &Address| {
            assert_eq!(data.url, "https://host.example.test:8443/");
            for field in [&data.url[..], TITLE, HELP, WARNING, COPY, REVEAL, CLOSE] {
                assert!(!field.contains(dummy));
            }
            assert!(HELP.contains("客户端证书") && WARNING.contains("请勿截图"));
            Choice::Close
        };
        present(
            &info,
            public,
            || panic!("cancel must not fetch"),
            |_| panic!(),
        )
        .unwrap();
        let mut shown = false;
        present(
            &info,
            |_| Choice::Reveal,
            || Some(dummy.into()),
            |value| {
                assert!(value == dummy && !value.contains("https://"));
                shown = true;
            },
        )
        .unwrap();
        assert!(shown);
        present(&info, public, || panic!("must start hidden"), |_| panic!()).unwrap();
        assert!(present(&info, |_| Choice::Reveal, || None, |_| panic!()).is_err());
    }
    #[test]
    fn address_rejects_credentials_and_non_dns_input() {
        for host in [
            "a.example.test/?q",
            "a.example.test#fragment",
            "x@host.example.test",
            "host.example.test:443",
            "host.example.test\n",
        ] {
            assert!(Address::new(host, Weak::new()).is_none());
        }
    }
}
