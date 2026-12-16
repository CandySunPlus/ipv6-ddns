use super::*;
use serde_json::json;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetActiveWindow;

#[derive(Default)]
pub(super) struct Fixture {
    pub request: Option<Request>,
    pub exports: Vec<&'static str>,
}

fn widget(hwnd: HWND, id: usize) -> HWND {
    unsafe { GetDlgItem(hwnd, (id + ID) as i32) }
}

fn click(hwnd: HWND, id: usize) {
    unsafe {
        SendMessageW(widget(hwnd, id), BM_CLICK, 0, 0);
    }
}

fn visible(hwnd: HWND, id: usize) -> bool {
    unsafe { IsWindowVisible(widget(hwnd, id)) != 0 }
}

fn reply(hwnd: HWND, wire: &serde_json::Value) {
    UI.with(|state| {
        let mut state = state.borrow_mut();
        let ui = state.as_mut().unwrap();
        ui.receive_reply(
            Work::Poll,
            Reply::desktop(&serde_json::to_vec(wire).unwrap()).unwrap(),
        );
        ui.render();
    });
    unsafe { UpdateWindow(hwnd) };
}

pub fn run_regression() -> Result<()> {
    let (hwnd, instance, icon) = create_main_window(w!("IPv6DDNS.CertificateRegression"))?;
    let mut ui = Ui::new(hwnd, instance, icon, true)?;
    ui.fixture = Some(Fixture::default());
    UI.with(|state| *state.borrow_mut() = Some(ui));
    unsafe {
        ShowWindow(hwnd, SW_SHOWNORMAL);
        SetActiveWindow(hwnd);
    }

    let now = ipv6_ddns::cert::now();
    let mut wire = json!({
        "snapshot": {
            "settings": {"domain": "host.example.test", "auto_tls": true,
                "address": {"Suffix": "::8023"}},
            "automatic": true, "phase": "Success", "message": "AAAA fixture",
            "address": "2606:4700::8023", "last_run": now,
            "tls_status": {"issued": now - 3600, "expires": now + 800000,
                "next": now + 20000, "message": "模拟证书"}
        },
        "error": null
    });
    reply(hwnd, &wire);
    assert!(get_text(widget(hwnd, HTTPS)).contains("有效"));
    assert!(get_text(widget(hwnd, DETAIL)).contains("AAAA fixture"));
    assert!(!visible(hwnd, SETTINGS));
    click(hwnd, TOGGLE);
    assert!(visible(hwnd, SETTINGS));
    assert_eq!(get_text(widget(hwnd, VIEW_CERT)), "升级后台…");
    assert_eq!(unsafe { IsWindowEnabled(widget(hwnd, SAVE_KEY)) }, 0);

    wire["snapshot"]["windows_backend_build"] = json!(BUILD);
    reply(hwnd, &wire);
    assert_eq!(get_text(widget(hwnd, HOST)), "host.example.test");
    assert_eq!(get_text(widget(hwnd, SUFFIX)), "::8023");
    assert_eq!(get_text(widget(hwnd, TLS_STATUS)), "模拟证书");
    assert!(!get_text(widget(hwnd, TLS_DATES)).is_empty());
    assert_eq!(
        unsafe { SendMessageW(widget(hwnd, AUTO), BM_GETCHECK, 0, 0) },
        1
    );
    assert!(visible(hwnd, TOKEN) && !visible(hwnd, ACCESS_SECRET));
    for id in [VIEW_CERT, SAVE_CHAIN, SAVE_KEY] {
        assert!(visible(hwnd, id));
        click(hwnd, id);
    }
    UI.with(|state| {
        let state = state.borrow();
        let fixture = state.as_ref().unwrap().fixture.as_ref().unwrap();
        assert_eq!(
            fixture.exports,
            ["server.crt", "fullchain.pem", "privkey.pem"]
        );
    });

    unsafe {
        SendMessageW(widget(hwnd, PROVIDER), CB_SETCURSEL, 1, 0);
        SendMessageW(
            hwnd,
            WM_COMMAND,
            (PROVIDER + ID) | ((CBN_SELCHANGE as usize) << 16),
            0,
        );
    }
    assert!(!visible(hwnd, TOKEN));
    assert!(visible(hwnd, ACCESS_ID) && visible(hwnd, ACCESS_SECRET));
    text(widget(hwnd, ACCESS_ID), "fixture-id");
    text(widget(hwnd, ACCESS_SECRET), "fixture-secret");
    let mut client = RECT::default();
    let mut save = RECT::default();
    unsafe {
        GetClientRect(hwnd, &mut client);
        GetWindowRect(widget(hwnd, SAVE), &mut save);
        MapWindowPoints(null_mut(), hwnd, (&raw mut save).cast::<POINT>(), 2);
    }
    assert!(save.bottom <= client.bottom);
    click(hwnd, AUTO_TLS);
    assert!(get_text(widget(hwnd, HTTPS)).contains("未保存更改"));
    reply(hwnd, &wire);
    assert!(get_text(widget(hwnd, HTTPS)).contains("未保存更改"));
    click(hwnd, SAVE);
    UI.with(|state| {
        let mut state = state.borrow_mut();
        let ui = state.as_mut().unwrap();
        let Some(Request::Save {
            settings,
            credentials,
            run,
        }) = ui.fixture.as_mut().unwrap().request.take()
        else {
            panic!("save did not submit the visible settings");
        };
        assert!(!settings.auto_tls && !run);
        assert_eq!(settings.domain, "host.example.test");
        assert_eq!(
            settings.address,
            AddressPolicy::Suffix(Ipv6Suffix::parse("::8023").unwrap())
        );
        assert_eq!(settings.provider, Provider::Aliyun);
        assert_eq!(
            credentials,
            Credentials::Aliyun {
                access_key_id: "fixture-id".into(),
                access_key_secret: "fixture-secret".into(),
            }
        );
    });
    click(hwnd, TOGGLE);
    assert!(!visible(hwnd, VIEW_CERT) && !visible(hwnd, SAVE));
    unsafe { DestroyWindow(hwnd) };
    UI.with(|state| state.borrow_mut().take());
    Ok(())
}
