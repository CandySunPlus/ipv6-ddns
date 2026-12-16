// Older daemons kept rollback information only in process memory. Ask launchd
// to stop the named job while its exit status can still be inspected. Never
// signal a PID parsed from text or try to reconstruct address lifetimes.
const FAILED: &str = "无法确认旧版后台服务正常退出。请退出旧版托盘并检查服务状态。";

fn field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .filter_map(|line| line.trim().split_once(" = "))
        .find_map(|(name, value)| (name == key).then_some(value))
}

pub(super) fn stop_loaded(
    initial: &str,
    terminate: impl FnOnce() -> Result<(), String>,
    mut poll: impl FnMut() -> Result<String, String>,
) -> Result<(), String> {
    let Some(pid) = field(initial, "pid") else {
        // A dormant socket-activated job has no in-memory changes to undo.
        return match field(initial, "state") {
            Some("not running" | "waiting" | "exited") => Ok(()),
            _ => Err(FAILED.into()),
        };
    };
    if !pid.parse::<u32>().is_ok_and(|p| p > 1) {
        return Err(FAILED.into());
    }
    terminate()?;
    for _ in 0..100 {
        let text = poll()?;
        match field(&text, "pid") {
            Some(current) if current == pid => continue,
            None if matches!(
                field(&text, "state"),
                Some("not running" | "waiting" | "exited")
            ) && field(&text, "last exit code") == Some("0") =>
            {
                return Ok(());
            }
            _ => return Err(FAILED.into()),
        }
    }
    Err("等待旧版后台服务正常退出超时，未替换或删除文件。".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    const RUNNING: &str = "state = running\n pid = 42\nlast exit code = 0";
    #[test]
    fn wait_for_old_process_before_removal() {
        let mut responses = [RUNNING, "state = not running\nlast exit code = 0"].into_iter();
        let mut signalled = false;
        stop_loaded(
            RUNNING,
            || {
                signalled = true;
                Ok(())
            },
            || Ok(responses.next().unwrap().into()),
        )
        .unwrap();
        assert!(signalled && responses.next().is_none());
        stop_loaded("state = not running", || panic!(), || panic!()).unwrap();
    }
    #[test]
    fn reject_restart_failure_unknown_status_or_timeout() {
        for text in [
            "pid = 43",
            "state = not running\nlast exit code = 1",
            "state = exited",
            "",
            RUNNING,
        ] {
            assert!(stop_loaded(RUNNING, || Ok(()), || Ok(text.into())).is_err());
        }
        assert!(stop_loaded(RUNNING, || Err("denied".into()), || panic!()).is_err());
        assert!(stop_loaded("state = running", || panic!(), || panic!()).is_err());
    }
}
