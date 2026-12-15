mod diagnostics;
mod network;
pub(crate) mod platform;
pub(crate) mod service;
#[path = "../tls_ui.rs"]
mod tls_ui;
mod ui;

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr::null_mut;

use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};

const NAME: &str = "IPv6DDNS";

type Result<T> = std::result::Result<T, String>;

fn wide(value: impl AsRef<OsStr>) -> Vec<u16> {
    value.as_ref().encode_wide().chain([0]).collect()
}

unsafe fn from_wide(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let length = (0..).take_while(|i| unsafe { *ptr.add(*i) != 0 }).count();
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(ptr, length) })
}

fn error(action: &str, err: impl std::fmt::Display) -> String {
    format!("{action}（{err}）")
}

fn last_error(action: &str) -> String {
    error(action, std::io::Error::last_os_error())
}

fn win_code(code: u32, action: &str) -> Result<()> {
    if code == 0 {
        Ok(())
    } else {
        Err(error(
            action,
            std::io::Error::from_raw_os_error(code as i32),
        ))
    }
}

pub fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some(mode @ ("--gateway-tls" | "--gateway-chain")) => {
            if !tls_ui::pipe() {
                std::process::exit(1)
            }
            let pair = service::remote_status(if mode == "--gateway-chain" {
                ipv6_ddns::Request::PublicTls
            } else {
                ipv6_ddns::Request::GatewayTls
            })
            .ok()
            .and_then(|r| r.tls_pair);
            if !pair.is_some_and(|p| serde_json::to_writer(std::io::stdout().lock(), &p).is_ok()) {
                std::process::exit(1)
            }
            return;
        }
        Some("--remote-status") => (|| -> Result<()> {
            let reply = service::remote_status(ipv6_ddns::Request::Status)?;
            if let Some(message) = reply.error {
                return Err(message);
            }
            let candidates = network::candidates()?;
            let status = ipv6_ddns::remote::status(
                &reply.snapshot,
                &candidates,
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(|_| "系统时间无效。".to_string())?
                    .as_secs(),
            );
            println!(
                "{}",
                serde_json::to_string(&status).map_err(|_| "无法编码远控状态。".to_string())?
            );
            Ok(())
        })(),
        Some("--service") => {
            if service::dispatch().is_err() {
                std::process::exit(1);
            }
            return;
        }
        Some("--upgrade-admin") => platform::upgrade(args.get(1).map_or("", String::as_str)),
        Some("--install-admin") => platform::install(args.get(1).map_or("", String::as_str)),
        Some("--auto-on-admin") => platform::set_auto(true),
        Some("--auto-off-admin") => platform::set_auto(false),
        Some("--uninstall-admin") => platform::uninstall(),
        Some("--uninstall") => platform::elevate("--uninstall-admin", None),
        _ => ui::launch(args.iter().any(|arg| arg == "--tray")),
    };
    if let Err(message) = result {
        if args.first().is_some_and(|arg| arg == "--remote-status") {
            std::process::exit(1);
        }
        unsafe {
            MessageBoxW(
                null_mut(),
                wide(message).as_ptr(),
                wide("IPv6 DDNS").as_ptr(),
                MB_ICONERROR,
            )
        };
        std::process::exit(1);
    }
}
