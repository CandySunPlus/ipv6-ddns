mod network;
mod platform;
pub(crate) mod service;
mod shutdown;
#[path = "../tls_ui.rs"]
mod tls_ui;
pub(crate) mod ui;

use std::fmt::Display;

type Result<T, E = String> = std::result::Result<T, E>;

fn error(action: &str, err: impl Display) -> String {
    format!("{action}（{err}）")
}

pub fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("--service") => service::run(),
        Some("--upgrade-admin") => platform::upgrade(args.get(1).map_or("", String::as_str)),
        Some("--install-admin") => platform::install(args.get(1).map_or("", String::as_str)),
        Some("--auto-on-admin") => platform::set_auto(true),
        Some("--auto-off-admin") => platform::set_auto(false),
        Some("--uninstall-admin") => platform::uninstall(),
        Some("--uninstall") => platform::elevate(&["--uninstall-admin"]),
        None | Some("--tray")
            if platform::current_uid() != 0
                && platform::current_uid() == unsafe { libc::geteuid() } =>
        {
            ui::launch(!args.is_empty())
        }
        None | Some("--tray") => Err("请在普通用户登录后启动桌面应用。".into()),
        _ => Err("不支持的启动参数。".into()),
    };
    if let Err(message) = result {
        eprintln!("IPv6 DDNS：{message}");
        std::process::exit(1);
    }
}
