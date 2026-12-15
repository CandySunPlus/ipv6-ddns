# macOS 启动与首次登录评审

当前嵌入版只支持登录后的用户会话。没有接入系统屏幕共享，没有从公网到 VNC 的转发。以下是资料核对和离线测试结论，未进行系统设置、重启或真机验收。

| 机器状态 | 现有链路 | 判定依据 |
| --- | --- | --- |
| 用户已登录，随后锁屏 | 会话可能仍有画面。锁屏输入未获支持 | [单独的锁屏评审](MAC-LOCK.md)。锁屏时看到密码框无法证明首次登录前可用 |
| OS 正常启动到 loginwindow，无人登录 | 已安装的 DDNS 服务可按配置工作。没有启动桌面宿主、网关或恢复登录凭据的用户会话 | 重启后需确认尚未出现用户 Aqua 会话。退出登录、切换用户和重启分别记账 |
| FileVault 预启动 | 不运行本应用，不推断公网地址已同步，不提供解锁 | Apple 另有特定系统能力，见下文。不可将解锁后直接进入用户桌面的启动当成 loginwindow 验收 |

[Apple 启动生命周期](https://developer.apple.com/library/archive/documentation/MacOSX/Conceptual/BPSystemStartup/Chapters/Lifecycle.html) 和 [Service Management](https://developer.apple.com/documentation/servicemanagement/) 区分系统服务与用户代理。Apple 的[历史预登录代理文档](https://developer.apple.com/library/archive/documentation/MacOSX/Conceptual/BPSystemStartup/Chapters/CustomLogin.html)描述了特定场景显示自身窗口，并未授予采集或控制系统认证界面的权限。没有找到让现有普通用户宿主在无 GUI 用户时安全取得这些授权的依据。锁定版助手本身也不承担视频、身份认证或远控服务。

本项目的系统 plist 以 --service 启动 DDNS，声明用户限定的本地 Unix 套接字。用户 LaunchAgent 以 --tray 在 Aqua 启动。GUI 入口在初始化钥匙串前拒绝 root 和实际、有效 UID 不一致的进程。这个检查只限制身份，不能判断当前是否锁屏。保留原来的用户钥匙串、mTLS、口令、精确 IPv6 和 HTTPS 校验，不把任何恢复材料迁到系统域。

## 唯一待验的备用路线

仅当两台 Mac 已有受保护的私网连通、目标已获准启用[系统屏幕共享](https://support.apple.com/guide/mac-help/mh11848/mac)、访问用户受限且外网无法直达共享服务时，考虑用另一台 Mac 的[屏幕共享应用](https://support.apple.com/guide/mac-help/mh14066/mac)直连其私网主机名。使用系统账户认证，不保存密码。若已配置远程管理、无可信路径或设置未获授权，停止该项，不自动切换服务。不要启用通用 VNC 密码或公网端口，不将公网 DDNS 域名或浏览器网关当作私网通道。

优先测试标准模式。[高性能模式](https://support.apple.com/guide/mac-help/mchl1883115d/mac)要求 Apple 芯片及 macOS Sonoma 14 或更高版本，虚拟显示器不能证明物理控制台可用。Apple 的连接说明未保证目标版本在首次登录前可操作控制台。因此当前不新增启动按钮，也不把 Mac 客户端方案视为 iPhone 网页能力。

[Apple 的 FileVault 说明](https://support.apple.com/guide/security/sec8447f5049/web)另述 Apple 芯片、macOS 26 或更新系统、已开启远程登录且有网络时重启后的 SSH 解锁。这是独立的系统认证路径，不提供网页桌面。本项目排除预启动，未开启、接入或测试这一能力。

## 验收清单

- 离线运行 `python3 scripts/test-embedded-tools.py` 检查实际 plist 模板的合成替换，运行 `cargo test --locked --offline mac_gui_rejects_privileged_launch` 检查身份拒绝。原生构建后另跑已有的 produces_valid_launchd_plists 用例。离线测试不启动 launchd。
- 仅在另获授权、有本地接管人和回退条件的测试机记录两端系统版本、芯片、FileVault 阶段、私网可用性、共享模式。缺少条件标记未测，不修改安全策略来满足测试。
- 分别观察已登录锁屏、注销后、重启首次登录前。仅当本地观察者确认 OS 已正常到达 loginwindow 且没有登录用户时，才记录首次登录测试。机器停在预启动或已经自动进入用户会话则该项未测。
- 分别记录系统客户端认证、控制台画面、可控性、本人在系统界面亲自认证、会话接续以及 DDNS 应用登录后恢复。虚拟桌面、需现场同意、只有画面均不能判定成功。禁止录制键流或认证画面。
- 断开测试连接，核对未保存凭据、未遗留额外用户会话或新网络暴露。失败时由现场人员接管，保留原有配置。应用更新回退不等于撤销其他系统服务。
