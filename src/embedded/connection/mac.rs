use super::*;
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSAlert, NSAlertSecondButtonReturn, NSAlertThirdButtonReturn, NSPasteboard,
    NSPasteboardTypeString, NSTextField,
};
use objc2_foundation::NSString;

pub(super) fn address(info: &Address) -> Choice {
    let mtm = MainThreadMarker::new().expect("main thread");
    let mut copy_status = "";
    loop {
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(TITLE));
        alert.setInformativeText(&NSString::from_str(&format!(
            "{}\n{copy_status}\n{HELP}\n\n{WARNING}",
            info.url
        )));
        for label in [CLOSE, COPY, REVEAL] {
            alert.addButtonWithTitle(&NSString::from_str(label));
        }
        let answer = alert.runModal();
        if answer == NSAlertThirdButtonReturn {
            return Choice::Reveal;
        }
        if answer != NSAlertSecondButtonReturn {
            return Choice::Close;
        }
        let pasteboard = NSPasteboard::generalPasteboard();
        pasteboard.clearContents();
        copy_status = if pasteboard.setString_forType(&NSString::from_str(&info.url), unsafe {
            NSPasteboardTypeString
        }) {
            "地址已复制。\n"
        } else {
            "复制失败，请重试。\n"
        };
    }
}

pub(super) fn secret(value: &str) {
    let mtm = MainThreadMarker::new().expect("main thread");
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str("本次口令"));
    alert.setInformativeText(&NSString::from_str("请勿截图或分享，使用后请关闭。"));
    let label = NSTextField::labelWithString(&NSString::from_str(value), mtm);
    label.setSelectable(false);
    label.sizeToFit();
    alert.setAccessoryView(Some(&label));
    alert.addButtonWithTitle(&NSString::from_str(CLOSE));
    alert.runModal();
    label.setStringValue(&NSString::from_str(""));
}
