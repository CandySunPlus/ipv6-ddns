//! A native modal dialog rather than MessageBox, whose Ctrl+C copies all text.
//! Only the public dialog contains an edit control or a Copy command.
use super::*;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::EM_SETSEL, Input::KeyboardAndMouse::GetActiveWindow, WindowsAndMessaging::*},
};
const URL_ID: u16 = 101;
const COPY_ID: u16 = 102;
const REVEAL_ID: u16 = 103;
const STATIC: u16 = 0x82;
const BUTTON: u16 = 0x80;
const EDIT: u16 = 0x81;

// Standard Win32 DLGTEMPLATE, in dialog units using the system dialog font.
// Each DLGITEMTEMPLATE starts on a DWORD boundary.
struct Template(Vec<u16>);
impl Template {
    fn string(&mut self, s: &str) {
        self.0.extend(s.encode_utf16().chain([0]));
    }
    fn style(&mut self, style: u32) {
        self.0.extend([style as u16, (style >> 16) as u16, 0, 0]);
    }
    fn new(title: &str, height: u16) -> Self {
        let mut t = Self(Vec::new());
        t.style(
            WS_POPUP
                | WS_CAPTION
                | WS_SYSMENU
                | DS_MODALFRAME as u32
                | DS_CENTER as u32
                | DS_SETFONT as u32,
        );
        t.0.extend([0, 0, 0, 300, height, 0, 0]);
        t.string(title);
        t.0.push(9);
        t.string("Segoe UI");
        t
    }
    fn item(&mut self, id: u16, class: u16, style: u32, rect: [u16; 4], text: &str) {
        self.0[4] += 1;
        if self.0.len() % 2 != 0 {
            self.0.push(0)
        }
        self.style(WS_CHILD | WS_VISIBLE | style);
        self.0.extend(rect);
        self.0.extend([id, 0xffff, class]);
        self.string(text);
        self.0.push(0);
    }
    fn run(mut self) -> isize {
        self.0.push(0);
        let words: Vec<u32> = self
            .0
            .chunks_exact(2)
            .map(|p| p[0] as u32 | ((p[1] as u32) << 16))
            .collect();
        // The template storage stays alive until the synchronous call returns.
        unsafe {
            DialogBoxIndirectParamW(
                GetModuleHandleW(std::ptr::null()),
                words.as_ptr().cast(),
                GetActiveWindow(),
                Some(dialog),
                0,
            )
        }
    }
}

unsafe extern "system" fn dialog(hwnd: HWND, msg: u32, wp: WPARAM, _: LPARAM) -> isize {
    unsafe {
        match msg {
            WM_INITDIALOG => return 1,
            WM_CLOSE => {
                EndDialog(hwnd, 0);
                return 1;
            }
            WM_COMMAND => match wp as u16 {
                COPY_ID if !GetDlgItem(hwnd, URL_ID as i32).is_null() => {
                    SendDlgItemMessageW(hwnd, URL_ID as i32, EM_SETSEL, 0, -1);
                    SendDlgItemMessageW(hwnd, URL_ID as i32, WM_COPY, 0, 0);
                    return 1;
                }
                REVEAL_ID if !GetDlgItem(hwnd, REVEAL_ID as i32).is_null() => {
                    EndDialog(hwnd, REVEAL_ID as isize);
                    return 1;
                }
                id if id == IDCANCEL as u16 || id == IDOK as u16 => {
                    EndDialog(hwnd, 0);
                    return 1;
                }
                _ => (),
            },
            _ => (),
        }
    }
    0
}

pub(super) fn address(info: &Address) -> Choice {
    let mut t = Template::new(TITLE, 134);
    t.item(
        IDCANCEL as u16,
        BUTTON,
        WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
        [233, 104, 55, 19],
        CLOSE,
    );
    t.item(
        URL_ID,
        EDIT,
        WS_TABSTOP | WS_BORDER | ES_READONLY as u32 | ES_AUTOHSCROLL as u32,
        [12, 11, 276, 18],
        &info.url,
    );
    t.item(0xffff, STATIC, 0, [12, 37, 276, 31], HELP);
    t.item(0xffff, STATIC, 0, [12, 72, 276, 28], WARNING);
    t.item(COPY_ID, BUTTON, WS_TABSTOP, [12, 104, 67, 19], COPY);
    t.item(REVEAL_ID, BUTTON, WS_TABSTOP, [132, 104, 94, 19], REVEAL);
    if t.run() == REVEAL_ID as isize {
        Choice::Reveal
    } else {
        Choice::Close
    }
}
pub(super) fn secret(value: &str) {
    let mut t = Template::new("本次口令", 91);
    t.item(0xffff, STATIC, 0, [12, 13, 276, 18], value);
    t.item(
        0xffff,
        STATIC,
        0,
        [12, 36, 276, 18],
        "请勿截图或分享，使用后请关闭。",
    );
    t.item(
        IDCANCEL as u16,
        BUTTON,
        WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
        [233, 61, 55, 19],
        CLOSE,
    );
    t.run();
}
