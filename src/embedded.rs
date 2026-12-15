//! The desktop UI owns both unprivileged processes. No service-side launcher.
#![cfg_attr(target_os = "linux", allow(dead_code))]
mod connection;

// A process privilege check only. It cannot prove login or lock state.
#[cfg(any(target_os = "macos", test))]
pub fn mac_gui_identity(uid: u32, effective: u32) -> bool {
    uid != 0 && uid == effective
}

#[test]
fn mac_gui_rejects_privileged_launch() {
    assert!(mac_gui_identity(501, 501));
    for (real, effective) in [(0, 0), (0, 501), (501, 0), (501, 502)] {
        assert!(!mac_gui_identity(real, effective));
    }
}

use ipv6_ddns::Snapshot;
#[cfg(any(windows, target_os = "macos"))]
use std::path::PathBuf;
use std::{
    cell::RefCell,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

struct Worker(Child);
impl Drop for Worker {
    fn drop(&mut self) {
        self.0.stdin.take();
        for _ in 0..10 {
            if matches!(self.0.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(Duration::from_millis(15));
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn worker(path: &Path, data: &[u8], status: bool) -> std::io::Result<Worker> {
    let mut cmd = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.arg("--ddns-session")
        .current_dir(path.parent().unwrap())
        .stdin(Stdio::piped())
        .stderr(Stdio::null())
        .stdout(if status {
            Stdio::piped()
        } else {
            Stdio::null()
        });
    let mut child = Worker(cmd.spawn()?);
    let pipe = child.0.stdin.as_mut().unwrap();
    pipe.write_all(data)?;
    pipe.write_all(b"\n")?;
    Ok(child)
}

struct Session {
    gateway: Worker,
    host: Worker,
    domain: String,
    token: String,
    ca: String,
    last: Arc<Mutex<Option<Instant>>>,
}
impl Session {
    fn start(
        host: &Path,
        gateway: &Path,
        ddns: &Path,
        domain: String,
        ca: String,
        previous: Option<String>,
    ) -> Result<Self, &'static str> {
        if ca.len() > 8192
            || ca.matches("-----BEGIN").count() != 1
            || ca.contains("PRIVATE")
            || !ca.trim().starts_with("-----BEGIN CERTIFICATE-----")
        {
            return Err("请选择单张客户端 CA 公共证书（PEM），不能含私钥。");
        }
        let mut bytes = [0; 48];
        getrandom::getrandom(&mut bytes).map_err(|_| "无法创建会话")?;
        let mut secret: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        if let Some(token) = previous {
            if token.len() != 32 || !token.bytes().all(|v| v.is_ascii_hexdigit()) {
                return Err("无效口令");
            }
            secret.replace_range(..32, &token);
        }
        let cfg = serde_json::to_vec(&serde_json::json!({
            "ddns": ddns, "domain": domain, "ca": ca,
            "bridge": &secret[32..64], "proof": &secret[64..]
        }))
        .map_err(|_| "无法初始化网关")?;
        let host = worker(host, secret.as_bytes(), false)
            .map_err(|_| "无法启动内置远控，请检查安装路径。")?;
        let mut gateway =
            worker(gateway, &cfg, true).map_err(|_| "无法启动内置网关，请检查安装路径。")?;
        let reader = BufReader::new(gateway.0.stdout.take().unwrap());
        let last = Arc::new(Mutex::new(None));
        let signal = last.clone();
        thread::spawn(move || {
            for line in reader.lines().map_while(Result::ok) {
                *signal.lock().unwrap() = (line == "READY").then(Instant::now);
            }
            *signal.lock().unwrap() = None;
        });
        Ok(Self {
            gateway,
            host,
            domain,
            token: secret[..32].into(),
            ca,
            last,
        })
    }
    fn ready(&self) -> bool {
        self.last
            .lock()
            .unwrap()
            .is_some_and(|t| t.elapsed() < Duration::from_secs(6))
    }
    fn status(&mut self, s: &Snapshot) -> Result<bool, &'static str> {
        match self.host.0.try_wait() {
            Ok(None) => (),
            Ok(Some(e)) if e.code() == Some(41) => return Err("需授权录屏"),
            Ok(Some(e)) if e.code() == Some(42) => return Err("需授权控制"),
            _ => return Err("远控已退出"),
        }
        if !matches!(self.gateway.0.try_wait(), Ok(None)) {
            return Err("网关已退出");
        }
        if !s
            .settings
            .as_ref()
            .is_some_and(|v| v.auto_tls && v.domain == self.domain)
        {
            return Err("配置已变");
        }
        Ok(self.ready() && valid(s, &self.domain))
    }
}

fn valid(s: &Snapshot, domain: &str) -> bool {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    s.tls_status.issued > 0
        && s.tls_status.issued <= now
        && now < s.tls_status.expires
        && s.remote_publication.as_ref().is_some_and(|p| {
            p.domain == domain
                && p.confirmed_at <= now
                && now < p.expires_at
                && Some(p.address) == s.address
        })
}

// Only a validated public certificate survives a failed manual launch. Never
// retain the path, session token or bridge secrets in this retry slot.
struct RetryCa {
    domain: String,
    pem: String,
    since: Instant,
}
impl RetryCa {
    fn new(domain: &str, ca: &str) -> Option<Self> {
        let raw = ca
            .trim()
            .strip_prefix("-----BEGIN CERTIFICATE-----")?
            .strip_suffix("-----END CERTIFICATE-----")?;
        use base64::{Engine, engine::general_purpose::STANDARD};
        let body: String = raw.split_ascii_whitespace().collect();
        let der = STANDARD.decode(&body).ok()?;
        let (rest, cert) = x509_parser::parse_x509_certificate(&der).ok()?;
        if !rest.is_empty() || !cert.is_ca() {
            return None;
        }
        Some(Self {
            domain: domain.into(),
            pem: ca.into(),
            since: Instant::now(),
        })
    }
    fn matches(&self, s: &Snapshot) -> bool {
        self.since.elapsed() < Duration::from_secs(600)
            && s.settings
                .as_ref()
                .is_some_and(|cfg| cfg.auto_tls && cfg.domain == self.domain)
    }
}
thread_local! {static RETRY:RefCell<Option<RetryCa>>=const{RefCell::new(None)};}

thread_local! {
 static SESSION: RefCell<Option<Session>>=const {RefCell::new(None)};
 static LABEL: RefCell<&'static str>=const {RefCell::new("未开启")};
}
#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    domain: String,
    ca: String,
    token: String,
}
impl Profile {
    fn decode(bytes: &[u8]) -> Result<Self, ()> {
        let p: Self = serde_json::from_slice(bytes).map_err(|_| ())?;
        if p.token.len() != 32
            || !p.token.bytes().all(|v| v.is_ascii_hexdigit())
            || ipv6_ddns::dns_name(&p.domain).as_deref() != Ok(p.domain.as_str())
        {
            return Err(());
        }
        Ok(p)
    }
    fn can_start(&self, s: &Snapshot) -> bool {
        s.settings
            .as_ref()
            .is_some_and(|v| v.auto_tls && v.domain == self.domain)
            && valid(s, &self.domain)
    }
}
#[derive(Default)]
enum Recovery {
    #[default]
    Off,
    Waiting(Profile),
    Saved,
    Unavailable,
}
thread_local! {static RECOVERY:RefCell<Recovery>=const{RefCell::new(Recovery::Off)};}
pub fn monitoring() -> bool {
    RECOVERY.with_borrow(|r| matches!(r, Recovery::Waiting(_)))
        || SESSION.with_borrow(Option::is_some)
}
pub const RECOVERY_TITLE: &str = "登录后自动开启远控";
pub const RECOVERY_HINT: &str = "需要先登录本机；不支持远程登录或开机前控制。";

pub struct Panel {
    pub status: &'static str,
    pub action: &'static str,
    pub live: bool,
    pub restore: bool,

    pub recovery_hint: &'static str,
}
fn panel(status: &'static str, running: bool, live: bool, recovery: &Recovery) -> Panel {
    let waiting = matches!(recovery, Recovery::Waiting(_));
    let restore = matches!(recovery, Recovery::Saved | Recovery::Waiting(_));
    Panel {
        status: if live {
            "可连接"
        } else if running {
            "正在启动"
        } else if waiting {
            "等待验证"
        } else {
            status
        },
        action: if running || waiting {
            "停止远控"
        } else {
            "开启远控"
        },
        live,
        restore,
        recovery_hint: if matches!(recovery, Recovery::Unavailable) {
            "恢复凭据不可读，请检查系统凭据存储或点此清理。"
        } else {
            RECOVERY_HINT
        },
    }
}

impl Recovery {
    fn from_storage(login: bool, result: Result<Option<Profile>, ()>) -> Self {
        match result {
            Ok(None) => Self::Off,
            Ok(Some(p)) if login => Self::Waiting(p),
            Ok(Some(_)) => Self::Saved,
            Err(_) => Self::Unavailable,
        }
    }
    fn take_ready(&mut self, s: &Snapshot) -> Option<Profile> {
        let Self::Waiting(p) = self else { return None };
        if !p.can_start(s) {
            return None;
        }
        let profile = p.clone();
        *self = Self::Saved;
        Some(profile)
    }
}
#[cfg(any(windows, target_os = "macos"))]
fn read_profile() -> Result<Option<Profile>, ()> {
    crate::resume_vault::read().and_then(|v| v.map(|b| Profile::decode(&b)).transpose())
}
#[cfg(any(windows, target_os = "macos"))]
pub fn initialize(login: bool) {
    RECOVERY.set(Recovery::from_storage(login, read_profile()));
}
#[cfg(any(windows, target_os = "macos"))]
fn resume(s: &Snapshot) {
    let profile = RECOVERY.with_borrow_mut(|r| r.take_ready(s));
    let Some(p) = profile else { return };
    // A stored credential may have been revoked while waiting for fresh DNS.
    let current = read_profile();
    if current.as_ref().ok().and_then(Option::as_ref) != Some(&p) {
        RECOVERY.set(Recovery::from_storage(false, current));
        LABEL.set("凭据已变");
        return;
    }
    if let (Some((host, gate)), Ok(ddns)) = (paths(), std::env::current_exe())
        && let Ok(session) = Session::start(&host, &gate, &ddns, p.domain, p.ca, Some(p.token))
    {
        SESSION.set(Some(session));
    } else {
        LABEL.set("组件启动失败")
    }
}
#[cfg(any(windows, target_os = "macos"))]
pub fn recovery(s: &Snapshot) {
    use rfd::{MessageButtons, MessageDialog, MessageDialogResult};
    let dialog = || MessageDialog::new().set_title("登录后自动恢复远控");
    let confirm = |message: &str| {
        dialog()
            .set_description(message)
            .set_buttons(MessageButtons::OkCancel)
            .show()
            == MessageDialogResult::Ok
    };
    if !RECOVERY.with_borrow(|r| matches!(r, Recovery::Off)) {
        if !confirm("停止本机当前远控并删除保存的恢复凭据？下次重新开启将生成新口令。")
        {
            return;
        }
        SESSION.take();
        RECOVERY.set(Recovery::Unavailable);
        if crate::resume_vault::remove().is_ok() {
            RECOVERY.set(Recovery::Off);
            LABEL.set("未开启");
        } else {
            dialog()
                .set_description(
                    "远控已停止，但凭据删除失败。下次登录仍可能恢复，请检查本机凭据存储并重试。",
                )
                .show();
        }
        return;
    }
    if !state(s).live {
        dialog()
            .set_description("请先手动开启远控，确认连接正常后再启用登录恢复。")
            .show();
        return;
    }
    let Some(profile) = SESSION.with_borrow(|slot| {
        slot.as_ref().map(|x| Profile {
            domain: x.domain.clone(),
            ca: x.ca.clone(),
            token: x.token.clone(),
        })
    }) else {
        return;
    };
    if !confirm(&format!(
        "仅在此用户登录后，为 {} 自动恢复当前桌面远控？本次口令、域名及客户端 CA 将保存在本机钥匙串或凭据管理器。每次仍验证 HTTPS、AAAA 和客户端证书。退出仅中断本次连接，取消勾选可关闭并撤销口令。",
        profile.domain
    )) {
        return;
    }
    if !SESSION.with_borrow(|slot| {
        slot.as_ref()
            .is_some_and(|x| x.ready() && x.token == profile.token)
    }) {
        return;
    }
    if serde_json::to_vec(&profile).is_ok_and(|mut b| crate::resume_vault::add(&mut b).is_ok()) {
        RECOVERY.set(Recovery::Saved);
    } else {
        dialog()
            .set_description("无法保存恢复凭据。请检查钥匙串权限或凭据大小。")
            .show();
        initialize(false)
    }
}

pub fn state(s: &Snapshot) -> Panel {
    #[cfg(any(windows, target_os = "macos"))]
    resume(s);
    let (running, live) = SESSION.with_borrow_mut(|slot| {
        if let Some(session) = slot {
            match session.status(s) {
                Ok(live) => return (true, live),
                Err(reason) => {
                    *slot = None;
                    LABEL.set(reason)
                }
            }
        }
        (false, false)
    });
    RETRY.with_borrow_mut(|slot| {
        if live || slot.as_ref().is_some_and(|ca| !ca.matches(s)) {
            *slot = None
        }
    });
    RECOVERY.with_borrow(|r| panel(LABEL.with_borrow(|v| *v), running, live, r))
}

#[cfg(test)]
#[test]
fn remote_panel_states() {
    let off = panel("未开启", false, false, &Recovery::Off);
    assert_eq!(
        (off.action, off.status, off.live, off.restore),
        ("开启远控", "未开启", false, false)
    );
    let starting = panel("", true, false, &Recovery::Off);
    assert_eq!(
        (starting.status, starting.action, starting.live),
        ("正在启动", "停止远控", false)
    );
    let ready = panel("", true, true, &Recovery::Saved);
    assert!(ready.live && ready.restore);
    assert_eq!(ready.status, "可连接");
    let failed = panel("需授权录屏", false, false, &Recovery::Saved);
    assert_eq!(
        (failed.status, failed.action, failed.live),
        ("需授权录屏", "开启远控", false)
    );
    let waiting = panel(
        "",
        false,
        false,
        &Recovery::Waiting(Profile {
            ca: String::new(),
            domain: String::new(),
            token: String::new(),
        }),
    );
    assert_eq!((waiting.action, waiting.live), ("停止远控", false));
    assert!(waiting.restore);
}

#[cfg(target_os = "macos")]
fn paths() -> Option<(PathBuf, PathBuf)> {
    let helpers = PathBuf::from("/Applications/IPv6 DDNS.app/Contents/Helpers");
    Some((
        helpers.join("TailRemote.app/Contents/MacOS/TailRemote"),
        helpers.join("DDNSGateway.app/Contents/MacOS/DDNSGateway"),
    ))
}
#[cfg(windows)]
fn paths() -> Option<(PathBuf, PathBuf)> {
    let helpers = crate::win::platform::installed_path()
        .ok()?
        .parent()?
        .parent()?
        .join("IPv6 DDNS")
        .join("Helpers");
    Some((
        helpers.join("TailRemote.exe"),
        helpers.join("DDNSGateway/DDNSGateway.exe"),
    ))
}

#[cfg(any(windows, target_os = "macos"))]
pub fn action(s: &Snapshot, entry: bool) {
    use rfd::{FileDialog, MessageButtons, MessageDialog, MessageDialogResult};
    let dialog = || MessageDialog::new().set_title("IPv6 DDNS · 当前桌面远控");
    if entry {
        connection::show(s);
        return;
    }
    if SESSION.with_borrow(Option::is_none)
        && RECOVERY.with_borrow(|r| matches!(r, Recovery::Saved))
    {
        initialize(true);
        resume(s);
        return;
    }
    if !RECOVERY.with_borrow(|r| matches!(r, Recovery::Off)) {
        recovery(s);
        return;
    }
    LABEL.set("未开启");
    if SESSION.take().is_some() {
        RETRY.take();
        return;
    }
    let Some(settings) = s
        .settings
        .as_ref()
        .filter(|v| v.auto_tls && valid(s, &v.domain))
    else {
        dialog()
            .set_description("请先开启 HTTPS 自动签发，等待证书有效且 DNS-only AAAA 同步成功。")
            .show();
        return;
    };
    let (Some((host, gate)), Ok(ddns)) = (paths(), std::env::current_exe()) else {
        return;
    };
    if !host.is_file() || !gate.is_file() {
        dialog()
            .set_description("请安装含远控组件的完整 IPv6 DDNS 到默认路径。")
            .show();
        return;
    }
    let retry = RETRY.take().filter(|ca| ca.matches(s));
    let mut prompt = format!(
        "允许持有受信客户端证书和本次口令的人查看及控制当前桌面？\n仅在 {} 对应的已同步 IPv6 上监听 TCP/UDP 8443。不会更改防火墙。\n退出应用或停止远控即断开。",
        settings.domain
    );
    let cached = if retry.is_some() {
        prompt.push_str(
            "\n\n使用本次选择的客户端 CA 重试？\n选“是”重试，选“否”更换证书，取消将清除本次选择。",
        );
        match dialog()
            .set_description(prompt)
            .set_buttons(MessageButtons::YesNoCancel)
            .show()
        {
            MessageDialogResult::Yes => retry,
            MessageDialogResult::No => None,
            _ => return,
        }
    } else {
        prompt.push_str("\n继续后请选择可信客户端 CA 公共证书。");
        if dialog()
            .set_description(prompt)
            .set_buttons(MessageButtons::OkCancel)
            .show()
            != MessageDialogResult::Ok
        {
            return;
        }
        None
    };
    let selection = if let Some(ca) = cached {
        ca
    } else {
        let Some(path) = FileDialog::new()
            .add_filter("客户端 CA 公共证书", &["pem", "crt"])
            .pick_file()
        else {
            return;
        };
        use std::io::Read;
        let mut ca = String::new();
        if std::fs::File::open(path)
            .and_then(|f| f.take(8193).read_to_string(&mut ca))
            .is_err()
            || ca.len() > 8192
        {
            dialog()
                .set_description("无法读取证书，或证书超过 8 KiB。")
                .show();
            return;
        }
        let Some(valid) = RetryCa::new(&settings.domain, &ca) else {
            dialog()
                .set_description("请选择一张 PEM 格式的客户端 CA 公共证书，不要附带私钥。")
                .show();
            return;
        };
        valid
    };
    let ca = selection.pem.clone();
    RETRY.set(Some(selection));
    match Session::start(&host, &gate, &ddns, settings.domain.clone(), ca, None) {
        Ok(session) => SESSION.set(Some(session)),
        Err(message) => {
            LABEL.set("组件或证书错误");
            dialog().set_description(message).show();
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn pipe_session() {
    use std::os::unix::fs::PermissionsExt;
    let root = std::env::temp_dir().join(format!("ddns-pipe-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let run = |name: &str, check: &str| {
        let path = root.join(name);
        std::fs::write(&path,format!("#!/bin/sh\n[ \"$1\" = --ddns-session ] || exit 1\nread -r line\n{check}\nread -r end\ntouch {name}.closed\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        path
    };
    let host = run("host", "[ \"${#line}\" = 96 ] || exit 1");
    let gate = run(
        "gate",
        "case $line in *token*) exit 1;; *proof*) echo READY;; esac",
    );
    let start = |ca: &str| {
        Session::start(
            &host,
            &gate,
            &host,
            "host.example.test".into(),
            ca.into(),
            None,
        )
    };
    assert!(start("PRIVATE").is_err());
    let mut session = start("-----BEGIN CERTIFICATE-----").unwrap();
    for _ in 0..100 {
        if session.ready() {
            break;
        }
        thread::sleep(Duration::from_millis(10))
    }
    assert!(session.ready());
    assert_eq!(session.token.len(), 32);
    assert!(session.status(&Snapshot::default()).is_err());
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let address = "2001:db8::1".parse().unwrap();
    let mut s = Snapshot {
        settings: Some(
            serde_json::from_value(
                serde_json::json!({"auto_tls":true,"domain":"host.example.test"}),
            )
            .unwrap(),
        ),
        address: Some(address),
        remote_publication: Some(ipv6_ddns::remote::Publication {
            schema: 1,
            domain: session.domain.clone(),
            address,
            confirmed_at: now,
            expires_at: now + 120,
        }),
        ..Snapshot::default()
    };
    assert_eq!(session.status(&s), Ok(false));
    s.tls_status.issued = now - 30;
    s.tls_status.expires = now + 3600;
    assert_eq!(session.status(&s), Ok(true));
    let dialog = connection::Address::for_session(&session).unwrap();
    assert!(dialog.reveal(None, &s).is_none());
    assert!(
        dialog
            .reveal(Some(&mut session), &s)
            .is_some_and(|v| v == session.token)
    );
    s.address = None;
    assert!(dialog.reveal(Some(&mut session), &s).is_none());
    assert_eq!(session.status(&s), Ok(false));
    s.settings.as_mut().unwrap().domain = "changed.example.test".into();
    assert!(session.status(&s).is_err());
    let p = Profile {
        domain: session.domain.clone(),
        ca: session.ca.clone(),
        token: session.token.clone(),
    };
    let saved = serde_json::to_vec(&p).unwrap();
    let p = Profile::decode(&saved).unwrap();
    assert!(!p.can_start(&s));
    s.address = Some(address);
    assert!(!p.can_start(&s));
    s.settings.as_mut().unwrap().domain = p.domain.clone();
    assert!(p.can_start(&s));
    assert!(
        Recovery::from_storage(true, Ok(None))
            .take_ready(&s)
            .is_none()
    );
    assert!(
        Recovery::from_storage(true, Err(()))
            .take_ready(&s)
            .is_none()
    );
    assert!(
        Recovery::from_storage(false, Ok(Some(p.clone())))
            .take_ready(&s)
            .is_none()
    );
    let mut login = Recovery::from_storage(true, Ok(Some(p.clone())));
    assert!(login.take_ready(&Snapshot::default()).is_none());
    assert!(login.take_ready(&s).is_some());
    assert!(login.take_ready(&s).is_none());
    s.settings.as_mut().unwrap().auto_tls = false;
    assert!(!p.can_start(&s));
    assert!(Profile::decode(b"{}").is_err());
    drop(session);
    let mut restored =
        Session::start(&host, &gate, &host, p.domain, p.ca, Some(p.token.clone())).unwrap();
    assert!(restored.token == p.token);
    // New process pair on the same domain, even with the same saved passcode.
    s.settings.as_mut().unwrap().auto_tls = true;
    for _ in 0..100 {
        if restored.ready() {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(restored.status(&s), Ok(true));
    assert!(dialog.reveal(Some(&mut restored), &s).is_none());
    let second = connection::Address::for_session(&restored).unwrap();
    restored.host.0.kill().unwrap();
    restored.host.0.wait().unwrap();
    assert!(second.reveal(Some(&mut restored), &s).is_none());
    drop(restored);
    let mut rotated = start("-----BEGIN CERTIFICATE-----").unwrap();
    assert!(rotated.token != p.token);
    assert!(dialog.reveal(Some(&mut rotated), &s).is_none());
    drop(rotated);
    for name in ["gate.closed", "host.closed"] {
        assert!(root.join(name).is_file())
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(any(windows, target_os = "macos"))]
pub fn stop_before_uninstall() -> bool {
    SESSION.take();
    RECOVERY.set(Recovery::Unavailable);
    if crate::resume_vault::remove().is_ok() {
        RECOVERY.set(Recovery::Off);
        true
    } else {
        rfd::MessageDialog::new()
            .set_title("卸载已取消")
            .set_description("未能确认已删除远控恢复凭据。请检查本机凭据存储再重试。")
            .show();
        false
    }
}

#[cfg(test)]
#[test]
fn retry_holds_one_public_ca_for_one_domain_only() {
    let mut params = rcgen::CertificateParams::new(vec![]).unwrap();
    params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    let pem = params
        .self_signed(&rcgen::KeyPair::generate().unwrap())
        .unwrap()
        .pem();
    let domain = "host.example.test";
    let mut ca = RetryCa::new(domain, &pem).unwrap();
    assert!(RetryCa::new(domain, &format!("{pem}{pem}")).is_none());
    assert!(RetryCa::new(domain, &format!("{pem}extra")).is_none());
    let mut s = Snapshot {
        settings: Some(
            serde_json::from_value(serde_json::json!({"domain":domain,"auto_tls":true})).unwrap(),
        ),
        ..Default::default()
    };
    assert!(ca.matches(&s));
    ca.since = Instant::now() - Duration::from_secs(601);
    assert!(!ca.matches(&s));
    ca.since = Instant::now();
    s.settings.as_mut().unwrap().domain = "changed.example.test".into();
    RETRY.set(Some(ca));
    assert!(!state(&s).live);
    assert!(RETRY.take().is_none());
}
