# macOS 启动与首次登录评审

当前嵌入版只支持登录后的用户会话。本轮不开展登录前控制。以下是资料核对和离线测试结论，未进行系统设置、重启或真机验收。

| 机器状态 | 现有链路 | 判定依据 |
| --- | --- | --- |
| 用户已登录，随后锁屏 | 会话可能仍有画面。锁屏输入未获支持 | [单独的锁屏评审](MAC-LOCK.md)。锁屏时看到密码框无法证明首次登录前可用 |
| OS 正常启动到 loginwindow，无人登录 | 已安装的 DDNS 服务可按配置工作。没有启动桌面宿主、网关或恢复登录凭据的用户会话 | 重启后需确认尚未出现用户 Aqua 会话。退出登录、切换用户和重启分别记账 |
| FileVault 预启动 | 不运行本应用，不推断公网地址已同步，不提供解锁 | Apple 另有特定系统能力，见下文。不可将解锁后直接进入用户桌面的启动当成 loginwindow 验收 |

[Apple 启动生命周期](https://developer.apple.com/library/archive/documentation/MacOSX/Conceptual/BPSystemStartup/Chapters/Lifecycle.html) 和 [Service Management](https://developer.apple.com/documentation/servicemanagement/) 区分系统服务与用户代理。Apple 的[历史预登录代理文档](https://developer.apple.com/library/archive/documentation/MacOSX/Conceptual/BPSystemStartup/Chapters/CustomLogin.html)描述了特定场景显示自身窗口，并未授予采集或控制系统认证界面的权限。没有找到让现有普通用户宿主在无 GUI 用户时安全取得这些授权的依据。锁定版助手本身也不承担视频、身份认证或远控服务。

本项目的系统 plist 以 --service 启动 DDNS，声明用户限定的本地 Unix 套接字。用户 LaunchAgent 以 --tray 在 Aqua 启动。GUI 入口在初始化钥匙串前拒绝 root 和实际、有效 UID 不一致的进程。这个检查只限制身份，不能判断当前是否锁屏。保留原来的用户钥匙串、mTLS、口令、精确 IPv6 和 HTTPS 校验，不把任何恢复材料迁到系统域。
