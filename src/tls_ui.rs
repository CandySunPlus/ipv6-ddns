use ipv6_ddns::{
    Request,
    cert::{self, Pair},
};
use rfd::{FileDialog, MessageButtons, MessageDialog, MessageDialogResult};
use std::{fs::File, path::Path};
const DENY: &str = "无法安全创建新文件，请选择本机支持访问控制的磁盘和未使用的文件名。";

#[cfg(unix)]
fn create(path: &Path) -> Result<File, String> {
    use std::os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt},
    };
    unsafe extern "C" {
        fn acl_get_fd(fd: i32) -> *mut libc::c_void;
        fn acl_free(p: *mut libc::c_void) -> i32;
        fn acl_get_entry(p: *mut libc::c_void, id: i32, e: *mut *mut libc::c_void) -> i32;
    }
    let f = File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|_| DENY)?;
    let m = f.metadata().map_err(|_| DENY)?;
    unsafe {
        let mut fs = std::mem::zeroed();
        if m.uid() != libc::geteuid()
            || m.mode() & 0o777 != 0o600
            || libc::fstatfs(f.as_raw_fd(), &mut fs) != 0
            || fs.f_flags & libc::MNT_LOCAL as u32 == 0
        {
            return Err(DENY.into());
        }
        let acl = acl_get_fd(f.as_raw_fd());
        if !acl.is_null() {
            let mut entry = std::ptr::null_mut();
            let found = acl_get_entry(acl, 0, &mut entry);
            acl_free(acl);
            if found == 0 {
                return Err(DENY.into());
            }
        } else if std::io::Error::last_os_error().raw_os_error() != Some(libc::ENOENT) {
            return Err(DENY.into());
        }
    }
    Ok(f)
}
#[cfg(windows)]
fn create(path: &Path) -> Result<File, String> {
    use super::{platform, wide};
    use std::{os::windows::io::FromRawHandle, ptr::null_mut};
    use windows_sys::Win32::{
        Foundation::*, Security::SECURITY_ATTRIBUTES, Storage::FileSystem::*,
    };
    let sid = platform::current_sid()?;
    let sd = platform::descriptor(&format!("D:P(A;;FA;;;{sid})"))?;
    let sa = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as _,
        lpSecurityDescriptor: sd.0,
        bInheritHandle: 0,
    };
    let name = wide(path);
    unsafe {
        let mut root = [0u16; 1024];
        if GetVolumePathNameW(name.as_ptr(), root.as_mut_ptr(), 1024) == 0
            || GetDriveTypeW(root.as_ptr()) != 3
        {
            return Err(DENY.into());
        }
        let h = CreateFileW(
            name.as_ptr(),
            GENERIC_WRITE | FILE_READ_ATTRIBUTES,
            0,
            &sa,
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL,
            null_mut(),
        );
        if h == INVALID_HANDLE_VALUE {
            return Err(DENY.into());
        }
        let f = File::from_raw_handle(h);
        // Resolve junctions from the open handle. Require a local volume GUID, which SMB lacks.
        let mut resolved = [0u16; 1024];
        let length = GetFinalPathNameByHandleW(h, resolved.as_mut_ptr(), 1024, VOLUME_NAME_GUID);
        if length == 0
            || length >= 1024
            || !String::from_utf16_lossy(&resolved[..length as usize]).starts_with(r"\\?\Volume{")
        {
            return Err(DENY.into());
        }
        let mut flags = 0;
        if GetVolumeInformationByHandleW(
            h,
            null_mut(),
            0,
            null_mut(),
            null_mut(),
            &mut flags,
            null_mut(),
            0,
        ) == 0
            || flags & 8 == 0
        {
            return Err(DENY.into());
        }
        Ok(f)
    }
}
fn request(req: Request) -> Result<Pair, String> {
    super::service::client(req)?
        .tls_pair
        .ok_or_else(|| "暂无有效的自动签发证书，请检查签发状态。".into())
}
pub fn show(name: &str) {
    if let Err(e) = show_inner(name) {
        MessageDialog::new()
            .set_title("HTTPS 证书")
            .set_description(e)
            .show();
    }
}
fn show_inner(name: &str) -> Result<(), String> {
    let pair = request(Request::PublicTls)?;
    let (info, leaf) = pair.info()?;
    let dialog = MessageDialog::new().set_title("当前 HTTPS 服务器证书");
    let secret = name == "privkey.pem";
    let hint = match name {
        "server.crt" => "确定后选择路径，保存 PEM 格式的叶证书。",
        "fullchain.pem" => "确定后选择路径，保存叶证书与中间证书链。",
        "privkey.pem" => "私钥将以明文保存，泄露可导致冒用服务器。请避开共享和同步目录。确定导出？",
        _ => return Err(DENY.into()),
    };
    if dialog
        .set_description(format!("{info}\n\n{name}\n{hint}"))
        .set_buttons(MessageButtons::OkCancel)
        .show()
        != MessageDialogResult::Ok
    {
        return Ok(());
    }
    let path = FileDialog::new()
        .set_title("保存证书快照（不覆盖）")
        .set_file_name(name)
        .save_file();
    cert::export(path.as_deref(), create, || {
        if secret {
            return pair.matching_key(request(Request::CertificateKey)?);
        }
        if pair.chain != request(Request::PublicTls)?.chain {
            return Err("证书已更换，请重新查看。".into());
        }
        Ok(if name == "server.crt" {
            leaf
        } else {
            pair.chain
        })
    })
}

#[cfg(all(test, windows))]
#[test]
fn export_creates_a_new_local_file_without_overwriting() {
    let path = std::env::temp_dir().join(format!("ddns-export-fixture-{}.pem", std::process::id()));
    cert::export(Some(&path), create, || Ok("fixture PEM".into())).unwrap();
    let result = cert::export(Some(&path), create, || Ok("replacement".into()));
    let written = std::fs::read_to_string(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(written, "fixture PEM");
    assert!(result.is_err());
}
