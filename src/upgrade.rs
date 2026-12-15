//! Replace only the installed executable. Leave settings, keys, owner,
//! launch configuration and service registration untouched.
use std::{fs, io, path::Path};

#[cfg(any(windows, target_os = "macos"))]
pub fn confirm() -> bool {
    use rfd::{MessageButtons, MessageDialog, MessageDialogResult};
    MessageDialog::new().set_title("升级 DDNS 后台").set_description(
        "将请求管理员权限，暂停同步并替换后台程序。保留原配置，不提交当前编辑内容。升级后请单独确认 HTTPS 条款并保存设置。"
    ).set_buttons(MessageButtons::OkCancel).show()==MessageDialogResult::Ok
}

pub fn replace(
    source: &Path,
    target: &Path,
    stop: impl Fn() -> Result<(), String>,
    start: impl Fn() -> Result<(), String>,
) -> Result<(), String> {
    let invalid = |_: io::Error| "无法检查后台程序路径。".to_string();
    let parent = target.parent().ok_or("无效后台路径")?;
    if !parent.symlink_metadata().map_err(invalid)?.is_dir()
        || !target.symlink_metadata().map_err(invalid)?.is_file()
        || source.canonicalize().map_err(invalid)? == target.canonicalize().map_err(invalid)?
    {
        return Err("请从新版 IPv6 DDNS 应用打开升级入口。".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        for p in [parent, target] {
            if p.symlink_metadata().map_err(invalid)?.file_attributes() & 0x400 != 0 {
                return Err("后台目录或程序含重解析点，已停止升级。".into());
            }
        }
    }
    let staged = target.with_extension("upgrade-new");
    let backup = target.with_extension("upgrade-old");
    let mut input = fs::File::open(source).map_err(invalid)?;
    let mut output =
        fs::File::create_new(&staged).map_err(|_| "无法创建临时程序，请检查安装目录。")?;
    let result = (|| {
        io::copy(&mut input, &mut output)
            .and_then(|_| output.sync_all())
            .map_err(|_| "暂存新版本失败。")?;
        drop(output);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&staged, fs::Permissions::from_mode(0o755)).map_err(invalid)?;
        }
        // A hard link reserves the backup name exclusively before any downtime.
        fs::hard_link(target, &backup).map_err(|_| "无法备份后台程序，已保留当前版本。")?;
        if let Err(e) = stop() {
            let _ = fs::remove_file(&backup);
            return Err(e);
        }
        if fs::rename(&staged, target).is_err() {
            let _ = fs::remove_file(&backup);
            start()?;
            return Err("无法替换程序，请先退出旧版托盘再试。".into());
        }
        if start().is_err() {
            if stop().is_err() || fs::rename(&backup, target).is_err() || start().is_err() {
                return Err("启动失败，不能确认旧版已恢复，请检查后台服务和安装目录。".into());
            }
            return Err("新版启动失败，已恢复原后台。".into());
        }
        fs::remove_file(&backup).map_err(|_| "已升级，但旧程序备份未清理。".to_owned())
    })();
    let _ = fs::remove_file(staged);
    result
}

#[cfg(test)]
#[test]
fn upgrade_preserves_configuration_and_rolls_back() {
    use std::cell::Cell;
    let dir = std::env::temp_dir().join(format!("ddns-upgrade-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let old = dir.join("service");
    let new = dir.join("app");
    let cfg = dir.join("settings");
    fs::write(&old, "old").unwrap();
    fs::write(&new, "new").unwrap();
    fs::write(&cfg, "unchanged").unwrap();
    assert!(replace(&new, &old, || Err("stop failed".into()), || panic!()).is_err());
    let count = Cell::new(0);
    assert!(
        replace(
            &new,
            &old,
            || Ok(()),
            || {
                count.set(count.get() + 1);
                if count.get() == 1 {
                    Err("failed".into())
                } else {
                    Ok(())
                }
            }
        )
        .is_err()
    );
    assert_eq!(fs::read_to_string(&old).unwrap(), "old");
    assert_eq!(count.get(), 2);
    replace(&new, &old, || Ok(()), || Ok(())).unwrap();
    assert_eq!(fs::read_to_string(&old).unwrap(), "new");
    assert_eq!(fs::read_to_string(&cfg).unwrap(), "unchanged");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
    fs::remove_dir_all(dir).unwrap();
}
