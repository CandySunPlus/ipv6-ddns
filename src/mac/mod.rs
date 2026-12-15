mod network;
mod platform;
pub(crate) mod service;
mod shutdown;
#[path = "../tls_ui.rs"]
mod tls_ui;
mod ui;

use std::fmt::Display;

type Result<T, E = String> = std::result::Result<T, E>;

fn error(action: &str, err: impl Display) -> String {
    format!("{action}（{err}）")
}

pub fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some(mode @ ("--gateway-tls" | "--gateway-chain")) => {
            if !tls_ui::pipe() {
                std::process::exit(1)
            }
            let pair = service::client(if mode == "--gateway-chain" {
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
            let reply = service::client(ipv6_ddns::Request::Status)?;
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
        Some("--service") => service::run(),
        Some("--upgrade-admin") => platform::upgrade(args.get(1).map_or("", String::as_str)),
        Some("--install-admin") => platform::install(args.get(1).map_or("", String::as_str)),
        Some("--auto-on-admin") => platform::set_auto(true),
        Some("--auto-off-admin") => platform::set_auto(false),
        Some("--uninstall-admin") => platform::uninstall(),
        Some("--uninstall") => platform::elevate(&["--uninstall-admin"]),
        // Never enter the GUI or read login recovery credentials from a
        // system daemon, including an accidental root --tray invocation.
        _ if !crate::embedded::mac_gui_identity(platform::current_uid(), unsafe {
            libc::geteuid()
        }) =>
        {
            Err("请在普通用户登录后启动桌面应用。".into())
        }
        _ => ui::launch(args.iter().any(|arg| arg == "--tray")),
    };
    if let Err(message) = result {
        eprintln!("IPv6 DDNS：{message}");
        std::process::exit(1);
    }
}
