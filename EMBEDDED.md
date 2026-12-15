# 一个 IPv6 DDNS 应用远控当前桌面

这是 r3 测试版的构建和验收说明。安装介质为 macOS 单个 DMG 或 Windows x64 单个安装程序。用户只操作 IPv6 DDNS。录屏、输入和网关在登录用户的进程内运行，服务只负责原有 DDNS、证书及受权限限制的本地接口。没有新增登录项或常驻远控服务。

## Mac mini 首次验收和回退

1. 保留上一版正式签名应用和原有配置，确认本地可操作，并退出旧 TailRemote 与旧网关。不要删除现有客户端身份或重置 TCC。先核对下文的签名和公证结果，未经验证的中间文件请勿试装。
2. 将正式验证的应用放在 `/Applications/IPv6 DDNS.app`。用普通桌面用户打开，确认 DDNS 服务版本具备自动 HTTPS 和本地网关接口。旧服务若缺接口，需按原有流程升级。先确认已成功同步唯一 DNS-only AAAA 且服务器证书有效。不开远控时检查没有新监听。
3. 点击「开启远控」，确认后选择自己专用客户端 CA 的单张 PEM **公钥证书**。不要选择公共 CA、服务器链、私钥或手机 .p12。首次或迁移时按系统提示授权屏幕录制、辅助功能，必要时重新开启。两项拒绝均应停止。点击「等待中 · 停止」可随时取消。等待较久请检查域名、证书、旧进程和端口占用。
4. 「入口」可用后，在装有该 CA 签发的独立客户端身份的 Safari 打开所示 HTTPS 地址，单独输入本次口令。每次启动重新生成，勿截图或放入链接。蜂窝网络需原生 IPv6，Stash 保持运行，目标域名 DIRECT，按需将自有域名加入 Fake IP 排除，例如 `+.example.test`。无需绑定手机源 IP。网关使用同一确切 IPv6 的 TCP 和 UDP 8443，仅使用既有授权网络环境，应用不改防火墙。
5. 验收视频、指针和键盘，用无客户端证书、错误口令分别验证拒绝。检查旧证续签后新连接使用新证。模拟地址失效、记录过期及 DNS 缓存仍指向旧地址时，检查网页与媒体均关闭。重新确认同一域名的新地址后可重连。关闭主窗口可能仅隐藏，明确点击「停止远控」或退出应用，核对连接断开且端口释放。
6. 回退时先停止远控并完全退出新版，恢复备份的原签名应用及匹配的已安装服务版本，再按需恢复原独立网关。保留原配置和证书，不清理钥匙串、TCC 或 DNS。Windows 同样先退出，按原 DDNS 流程单独管理服务，卸载安装包仅移除界面和内置组件。

| 场景 | 范围 |
| --- | --- |
| 正常已登录桌面 | 本轮目标，需原生实测。Windows 使用普通权限，不操作 UAC 安全桌面。 |
| 已登录后锁屏 | 单独记录锁屏画面、输入限制、本人本地解锁后恢复情况。未验证，不承诺可解锁。 |
| 重启后首次 OS 登录 | 不支持。仅后台 DDNS 可先启动。无用户会话时无捕获进程、网关或保存的远控口令。 |
| FileVault / BitLocker 预启动 | 不支持，不绕过启动保护。 |

## 组件和构建

构建机准备 Rust、Git、Python 3.12 独立环境、PyInstaller 6.18.0 和上游 gateway/requirements.txt 所列依赖。先取得全新上游副本，检出 [锁文件](upstream-patches/lock.json) 指定 SHA。构建脚本会应用全部补丁并校验最终 tree，每次使用新副本。Windows 检出需保持 LF（core.autocrlf=false）。开发目录 macOS 和 Windows 用 ~/Develop，WSL 用 ~/development。构建阶段不得提供签名或生产凭据。

- macOS 13+，使用与架构匹配的 Python、Xcode、xz、esbuild 0.28.2。执行 `bash scripts/build-embedded-macos.sh /path/to/pinned-checkout`。产出 dist/IPv6 DDNS.app 的待签名中间文件。上游 LaunchDaemon 和更新入口不随内置模式启动。
- Windows x64 使用 VS 2022 C++、Windows SDK、CMake、Inno Setup 6.3+（ISCC.exe 在 PATH）。执行 `./scripts/build-embedded-windows.ps1 -Upstream C:\path\to\pinned-checkout`。产出 dist/IPv6-DDNS-r3-x64.exe。固定安装到 Program Files 下的 IPv6 DDNS，Helpers 内为录屏组件、Web 资源和网关。安装程序需要写程序目录的权限，安装后不自动启动。Windows 代码签名尚未接入。
- 每次开启由用户进程建立匿名管道，独立生成 128 位口令和两段进程间认证值。内置主机仅监听 127.0.0.1:17444，网关验证本次主机应答后才监听。网关只得到客户端 CA 公共证书、域名、认证值及本机 DDNS 工具路径，通过已有授权接口获取服务端证书对。DNS 凭据不传入。管道关闭即退出，重启不会自动恢复远控。启动中的 CA 变更需停止后重新选择。
- 使用 `python3 scripts/check-tailremote.py` 自动对比 main 和最新稳定版并在临时索引试应用 01–07。07 单独维护内置启动和网关握手。冲突时按 [上游维护说明](upstream-patches/README.md) 重放、人工审核和测试。不得执行未经审核的候选提交或自动更新签名包。

### macOS 放行前检查

仅在独立、受保护的签名任务中，对已审核、校验摘要且保留内部符号链接的构建产物使用 `DDNS_EMBEDDED=1 bash scripts/sign-macos.sh "dist/IPv6 DDNS.app"`。沿用原 Developer ID Application 团队及同一指定要求。先签网关内动态库和框架，再签各 helper 和外层应用，最后公证、装订应用及 DMG。现有 r2 工作流没有自动切换。模拟命令测试 `python3 scripts/test-sign-helpers.py` 不构成实际签发。分发前还需审核打包的 Python 依赖、许可和架构。

| 位置（相对应用） | 固定标识 |
| --- | --- |
| 外层应用 | com.ipv6ddns.app |
| Contents/Helpers/TailRemote.app | com.reddawn.tailremote |
| Contents/Helpers/DDNSGateway.app | com.ipv6ddns.gateway |

对三项分别执行 `codesign --verify --deep --strict`、`codesign -dv --verbose=4`、`codesign -dr -` 并指定路径。检查标识、原 Team ID、Developer ID 证书要求、时间戳和 hardened runtime。外层及 DMG 用 `xcrun stapler validate`，外层再用 `spctl --assess --type execute`。录屏和辅助功能调用在嵌套 TailRemote 中，系统权限归属可能受启动链影响。先验收独立版迁移，再做同路径 r3 到下一签名版升级，分别记录系统认定的负责进程与是否重授。

## 多设备入口设计

| 方式 | 适用范围和约束 |
| --- | --- |
| Safari 收藏夹 | 先采用此方案。每台一条名称与 HTTPS 地址，可仅保存在本机，也可用现有 iCloud Safari 同步。开启同步意味着 Apple 账户可见相应元数据。 |
| 签名二维码清单 | 后续可离线导入版本、设备名、精确 HTTPS 地址、签发与过期时间及递增序号。首次当面核对签名公钥指纹，拒绝过期、回放、未知签名、含用户信息、查询参数或片段的地址。用户确认差异后保存。 |
| 独立客户端 | 将来可选。设备本地生成密钥，经当面配对后按接收设备分别加密清单，支持离线交换、撤销和冲突确认。同步存储仅接触密文。 |

三种方案均不需要项目中心账户或媒体中继。列表不包含 Token、Cookie、私钥或客户端身份。每台客户端独立配置 mTLS，服务端证书、iPhone 身份和 Apple 代码签名相互独立。未开发 iOS 客户端或二维码导入。
