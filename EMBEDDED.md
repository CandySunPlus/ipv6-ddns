# 一个 IPv6 DDNS 应用远控当前桌面

这是 r3 测试版的构建和验收说明。安装介质为 macOS 单个 DMG 或 Windows x64 单个安装程序。用户只操作 IPv6 DDNS。录屏、输入和网关在登录用户的进程内运行，服务只负责原有 DDNS、证书及受权限限制的本地接口。没有新增登录项或常驻远控服务。

## Mac mini 首次验收和回退

1. 保留上一版正式签名应用和原有配置，确认本地可操作，并退出旧 TailRemote 与旧网关。不要删除现有客户端身份或重置 TCC。先核对下文的签名和公证结果，未经验证的中间文件请勿试装。
2. 将正式验证的应用放在 `/Applications/IPv6 DDNS.app`。用普通桌面用户打开，确认 DDNS 服务版本具备自动 HTTPS 和本地网关接口。旧服务若缺接口，需按原有流程升级。先确认已成功同步唯一 DNS-only AAAA 且服务器证书有效。不开远控时检查没有新监听。
3. 点击「开启远控」，确认后选择自己专用客户端 CA 的单张 PEM **公钥证书**。不要选择公共 CA、服务器链、私钥或手机 .p12。首次或迁移时按系统提示授权屏幕录制、辅助功能，必要时重新开启。两项拒绝均应停止。点击「停止等待」可随时取消。等待较久请检查域名、证书、旧进程和端口占用。
4. 打开「连接信息」，点「复制地址」。在装有该 CA 签发的独立客户端身份的 Safari 打开该 HTTPS 地址，按提示选择客户端证书。停止共享屏幕后，在本机点「显示本次口令」，在 Safari 手动输入，用完关闭口令窗口。默认每次手动开启重新生成，勿截图或放入链接。蜂窝网络需原生 IPv6，Stash 保持运行，目标域名 DIRECT，按需将自有域名加入 Fake IP 排除，例如 `+.example.test`。无需绑定手机源 IP。网关使用同一确切 IPv6 的 TCP 和 UDP 8443，仅使用既有授权网络环境，应用不改防火墙。
5. 验收视频、指针和键盘，用无客户端证书、错误口令分别验证拒绝。检查旧证续签后新连接使用新证。模拟地址失效、记录过期及 DNS 缓存仍指向旧地址时，检查网页与媒体均关闭。重新确认同一域名的新地址后可重连。关闭主窗口可能仅隐藏，明确点击「停止远控」或退出应用，核对连接断开且端口释放。
6. 回退时先撤销登录恢复、停止远控并完全退出新版，恢复备份的原签名应用及匹配的已安装服务版本，再按需恢复原独立网关。保留原配置和证书，不清理钥匙串、TCC 或 DNS。Windows 同样先退出，按原 DDNS 流程单独管理服务，卸载安装包仅移除界面和内置组件。

| 场景 | 范围 |
| --- | --- |
| 正常已登录桌面 | 本轮目标，需原生实测。Windows 使用普通权限，不操作 UAC 安全桌面。 |
| 已登录后锁屏 | 单独记录锁屏画面、输入限制、本人本地解锁后恢复情况。未验证，不承诺可解锁。 |
| 重启后首次 OS 登录 | 不支持。仅后台 DDNS 可先启动。无用户会话时没有捕获进程或网关。 |
| FileVault / BitLocker 预启动 | 不支持，不绕过启动保护。 |

## 组件和构建

构建机准备 Rust、Git、Python 3.12 独立环境、PyInstaller 6.18.0 和上游 gateway/requirements.txt 所列依赖。先取得全新上游副本，检出 [锁文件](upstream-patches/lock.json) 指定 SHA。构建脚本会应用全部补丁并校验最终 tree，每次使用新副本。Windows 检出需保持 LF（core.autocrlf=false）。开发目录 macOS 和 Windows 用 ~/Develop，WSL 用 ~/development。构建阶段不得提供签名或生产凭据。

- macOS 13+，使用与架构匹配的 Python、Xcode、xz、esbuild 0.28.2。执行 `bash scripts/build-embedded-macos.sh /path/to/pinned-checkout`。产出 dist/IPv6 DDNS.app 的待签名中间文件。上游 LaunchDaemon 和更新入口不随内置模式启动。
- Windows x64 使用 VS 2022 C++、Windows SDK、CMake、Inno Setup 6.3+（ISCC.exe 在 PATH）。执行 `./scripts/build-embedded-windows.ps1 -Upstream C:\path\to\pinned-checkout`。产出 dist/IPv6-DDNS-r3-x64.exe。固定安装到 Program Files 下的 IPv6 DDNS，Helpers 内为录屏组件、Web 资源和网关。安装程序需要写程序目录的权限，安装后不自动启动。Windows 代码签名尚未接入。
- 每次开启由用户进程建立匿名管道，首次生成 128 位口令，另在每次启动时独立生成两段进程间认证值。内置主机仅监听 127.0.0.1:17444，网关验证本次主机应答后才监听。网关只得到客户端 CA 公共证书、域名、认证值及本机 DDNS 工具路径，通过已有授权接口获取服务端证书对。DNS 凭据不传入。管道关闭即退出，默认不恢复。启动中的 CA 变更需停止后重新选择。
- 使用 `python3 scripts/check-tailremote.py` 自动对比 main 和最新稳定版并在临时索引试应用 01–08。07 维护内置启动和网关握手，08 增加无监听启动自检。冲突时按 [上游维护说明](upstream-patches/README.md) 重放、人工审核和测试。不得执行未经审核的候选提交或自动更新签名包。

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

## 登录后自动恢复（默认关闭）

手动开启并确认「连接信息」可用后，展开设置，在「远程控制设置」中勾选「登录后自动开启远控」，二次确认后才会保存此域名、专用客户端 CA 公共证书和本次随机口令。macOS 使用登录用户钥匙串的通用密码项目，服务名为 com.ipv6ddns.app.desktop-resume.v1。Windows 使用当前用户 Credential Manager 的本机持久化通用凭据 IPv6DDNS/desktop-resume/v1，合计超过 2560 字节则不保存。登录账户本身必须可信，不防已能以该用户权限读取凭据的恶意软件。请勿把口令发给他人。

- 复用 DDNS 安装时已有的 macOS Aqua LaunchAgent 或 Windows 用户 Run 项。仅登录托盘启动参数 `--tray` 会自动尝试恢复。必须安装包含此逻辑的新托盘版本，旧版复制的可执行文件需要升级。普通前台启动可点「开启远控」。手动退出会断开，当前会话不做保活重启。
- 托盘隐藏时也等待有效证书、同域名和新的本机 AAAA 同步证明。开始前再读凭据确认未变。网关仍校验本地网卡、唯一 AAAA、TLS、客户端证书、会话握手和口令。启动失败、权限被撤销、存储不可读时不接受连接。没有新增端口或系统服务。
- 取消勾选「登录后自动开启远控」并确认后关闭当前连接并删除凭据。重新手动开启生成新口令，再按需开启登录恢复。更换 CA 时同样操作。若删除失败请在本机凭据管理工具确认删除，否则下次登录仍可能恢复。界面卸载服务会先清理，直接删除应用、卸载外壳安装包或命令行移除服务前须先撤销。
- 原生验收分开检查未开启的登录、启用后的手动退出与重新登录、不同本地账户、凭据被删除、证书失效、域名改变、旧口令拒绝和撤销后的再次登录。不能将手动传入托盘参数当成登录验收。

### 上游锁屏能力边界

锁定版本的 [macOS PrivilegedInputDaemon](https://github.com/LewisOrton/tailremote/blob/4535e56e3175387865e29c54324155e3ea98a42e/macos/Sources/TailRemote/Platform/PrivilegedInputDaemon.swift) 通过 SMAppService 注册系统输入辅助进程。上游已有用户会话的 PlatformInput 在安全输入状态下转发输入。辅助进程本身不提供登录窗口的视频采集、网页或认证。r3 不注册它，安全输入时停止转发。

上游 [Windows Service](https://github.com/LewisOrton/tailremote/blob/4535e56e3175387865e29c54324155e3ea98a42e/windows/host/Service.cpp) 在活动控制台会话启动持服务令牌的主机，配合安全桌面采集支持锁屏和 UAC。r3 的主机和网关拒绝提升权限，不使用该服务。以上源码不能证明重启后首次登录窗口可用。

## 本地原生检查与测试签名

在干净的本机测试构建环境依次运行 `cargo test --locked`、`python3 scripts/test-embedded-tools.py`、`python3 scripts/test-sign-helpers.py` 和前述平台构建脚本。构建环境不要注入生产凭据。脚本实际调用 Swift 或 MSVC 后检查可执行文件架构、Web 文件、冻结运行库、嵌套身份和越界符号链接。Windows 加 `-StageOnly` 可保留单独的 dist/stage-* 目录，跳过 ISCC。macOS 只生成待签名目录。阶段检查失败时丢弃该目录。此分支未添加自动构建触发器。

若有已获准使用的独立本地测试代码签名身份，可在 macOS 普通用户下运行下列命令，参数分别指向专用测试钥匙串、公开 DER 证书和预先核实的 SHA-256（无冒号）。没有测试身份时停在未签名检查。

```sh
python3 -I scripts/local-sign-macos.py --test-keychain "$TEST_KEYCHAIN" \
  --test-cert-der "$PUBLIC_DER" --sha256 "$PUBLIC_FINGERPRINT"
```

脚本只签 dist 下的临时副本，拒绝 root、CI、指纹不符和 Developer ID 身份。由内向外签名，逐项验证叶证书与指定要求。不会导入证书、添加信任、上传、安装或启动。自签与正式版的指定要求不同，不能据此判断正式版 TCC 升级结果。若系统拒绝签名、验证或启动，请停止测试，勿绕过 Gatekeeper 或重置权限。

## Safari 书签验收

```sh
python3 scripts/safari-bookmarks.py devices.html --device 书房 mac.example.test --device 客厅 pc.example.test
```

仅传入公开显示名和 DNS 名，脚本不读取本机设置。保留首个同域名条目，不覆盖已有文件。用 AirDrop 将 HTML 存到「文件」，按 Apple 的 [iPhone](https://support.apple.com/en-mn/guide/iphone/iph63846804e/ios) 或 [iPad](https://support.apple.com/en-lamr/guide/ipad/ipadb9c87d5c/ipados) 说明在 Safari 导入时只选择书签。先在隔离测试账户检查文件格式是否接受、文件夹和中文名称是否保留、链接是否保留 HTTPS 与 8443、二次导入是否重复。示例域名仅供结构测试。实际打开自有域名仍须独立的 mTLS 身份和口令。尚未实测系统导入行为。

### 网关启动自检和本地自签限制

签名验证成功仍可能在加载 Python 时失败。没有 Apple Team ID 的自签叶证书即使一致，也不能建立 hardened runtime 所需的同团队关系。优先使用正常签名及默认库验证。使用新锁文件重新构建后，本地签名脚本会在验签后用空输入、隔离环境运行下列自检。仅退出码 0 且输出单行 `DDNSGateway self-test OK` 才通过。

```sh
"$APP/Contents/Helpers/DDNSGateway.app/Contents/MacOS/DDNSGateway" --self-test
```

该入口载入 Python、应用、aiohttp 原生解析器、cryptography 与 TLS，不读用户配置或密钥，不启动桌面、不监听。旧版没有这个入口，`--help` 退出码 1 不能用于判断加载成功。正式签名阶段不运行待签应用，请在不含签名凭据的独立验收环境验证。

仅在专用本机自签测试副本复现 dyld 团队不匹配时，本地签名脚本可显式追加 `--local-gateway-compat`。该选项只给网关入口容许加载非同团队库的例外，保持 runtime 和其余组件的库验证，并回读核验权限。它降低该测试网关抵抗动态库替换的能力。只用于可信、目录权限受控的隔离测试，勿放入生产凭据，勿分发或作为正式签名输入。默认关闭，不自动重试，不改变系统信任、Gatekeeper 或 TCC。没有 Developer ID 的本地结果不能证明正式签名可用。

首次手动开启时，选中的单张客户端 CA 公共证书仅在内存中供同域名重试，最长 10 分钟。按系统提示授权后再次点「开启远控」，可复用、更换或取消。就绪、主动停止、取消、换域名或退出会清除重试选择。不会自动重启或为此保留口令。明确勾选登录恢复的凭据仍按上文单独管理。

## 连接信息原生验收（macOS 和 Windows 分别执行）

仅在隔离测试环境使用合成域名、客户端身份和测试口令。默认窗口仍含设备域名，分享截图前请遮挡。主动显示的口令可被截屏。

1. 剪贴板先放测试文本。从可连接的主卡片打开「连接信息」，核对地址、客户端证书说明和截图警告，确认没有口令。直接关闭，剪贴板和会话不变。
2. 重新打开，点「复制地址」，粘贴到本地纯文本编辑器，应只有类似 `https://host.example.test:8443/` 的地址，无账号、参数或片段。检查长域名及显示缩放下按钮可用。
3. 点「显示本次口令」，地址窗口关闭，单独显示 32 位测试口令。尝试 ⌘C 或 Ctrl+C，剪贴板仍为地址。关闭再打开「连接信息」应重新隐藏口令。检查状态、错误、日志、书签均无口令。
4. 保持地址窗口打开，在测试夹具中分别模拟网关退出、同域名会话替换、后台不可达和地址失效。点「显示本次口令」应只提示连接变化或暂不可用，不显示新旧口令。

## 主窗两行布局验收

运行 `cargo test --locked stable_columns_at_native_scales` 检查两端的控件矩形、100% 至 200% 五档缩放、折叠高度及展开后的设置起点。两行共用左右各 16 个逻辑单位的边距，右侧主按钮宽 112，次按钮在左侧相距 10。状态列固定，隐藏「连接信息」时保留空位。

原生复核时，在合成会话中分别展开、收起设置，切换未开启、正在启动、可连接及长中文失败提示。核对「远程控制」与设置按钮左缘、「开启远控」或「停止远控」与「立即运行」右缘，确认次按钮只在可连接时显示，标题和状态垂直居中，长文单行省略，不遮挡按钮。macOS 悬停可查看完整状态。顶部 DDNS 和 HTTPS 行应保持原位。静态测试不覆盖系统主题、字体及按钮阴影的实际绘制。

锁屏输入评审、打包隔离测试及撤销条件见 [Mac 锁屏输入](MAC-LOCK.md)。

首次登录前与预启动暂不开发，范围见 [Mac 启动评审](MAC-LOGINWINDOW.md)。
