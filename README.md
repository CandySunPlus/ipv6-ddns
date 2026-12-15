## 检查 TailRemote 更新

在仓库根目录运行 `python3 scripts/check-tailremote.py`（Windows 用 `py -3 scripts/check-tailremote.py`）。需要 Python 3.9+ 和 Git。工具在临时裸仓库比较当前锁、上游 main 和最新正式 vX.Y.Z 标签，显示各自 SHA、落后和领先提交数、对照链接以及各补丁是否可用。不会检出或运行候选代码，不会写本地工作树。详见 [升级和回退](upstream-patches/README.md)。

# IPv6 DDNS
macOS 与 Windows 可选 [自动申请、续签及导出 HTTPS 证书](AUTO-TLS.md)，默认关闭。

面向 Linux、Windows 和 macOS 的 Rust IPv6 DDNS 客户端，支持 **Cloudflare 和阿里云 DNS** 同步单条 AAAA 记录。Linux 使用真实终端 TUI 配置和独立 systemd 服务；Windows 使用服务和托盘窗口；macOS 使用 LaunchDaemon 和菜单栏界面。

## Linux 安装和使用

支持使用 systemd 的发行版，IPv6 检测依赖 iproute2（Debian / Ubuntu：`sudo apt install iproute2`）。下载对应架构的二进制，或在 Linux 上构建：

```sh
cargo build --locked --release
sudo target/release/ipv6-ddns install
sudo /usr/local/libexec/ipv6-ddns tui
```

发布目录中的 `ipv6-ddns-linux-aarch64` 与 `ipv6-ddns-linux-x86_64` 分别用于 ARM64 和 x86_64 Linux；直接用对应文件执行 `install` 即可。升级时再次执行新版二进制的 `install`，保留现有配置并重启服务。

`install` 安装并启动 `ipv6-ddns.service`，默认启用开机启动，**无需登录，也无需保持 TUI 打开**。TUI 的「服务」页也可显式安装、启动和停止服务；不会自动提权。

TUI 操作：

- `1`–`4`：切换状态、DNS 配置、IPv6、服务页面。
- `Tab` / `Shift+Tab` / `↑↓`：移动焦点；`←→`：切换服务商或地址策略。
- `Enter`：编辑字段或执行选中的操作；编辑时 `Esc` 取消、`Ctrl+U` 清空。
- `Space`：切换开机自动更新草稿；`Ctrl+S` 保存配置与自动启动设置，**不立即同步**。
- `F5`：只同步后台已保存的配置，不使用未保存草稿。
- `q` / `Ctrl+C`：退出 TUI，不停止后台服务。

界面使用终端默认背景；终端设置了透明背景时会保留透明效果。Token 和 Secret 隐藏显示，状态响应不返回凭据。修改设置时，仅同一已保存服务商的空凭据字段可以沿用旧值；更换阿里云 AccessKey ID 时必须同时填写新 Secret。

```sh
sudo /usr/local/libexec/ipv6-ddns status     # 不含凭据的 JSON 状态
sudo /usr/local/libexec/ipv6-ddns run        # 单次同步
sudo /usr/local/libexec/ipv6-ddns start
sudo /usr/local/libexec/ipv6-ddns stop
journalctl -u ipv6-ddns.service
sudo /usr/local/libexec/ipv6-ddns uninstall  # 停止并移除服务、配置和安装文件
```

安装位置：

- `/usr/local/libexec/ipv6-ddns`
- `/etc/systemd/system/ipv6-ddns.service`
- `/etc/ipv6-ddns/config.json`（root 所有，目录 `0700`、文件 `0600`）
- `/run/ipv6-ddns/control.sock`（仅 root 可访问）

后台每 5 分钟检查，失败后 1 分钟重试。关闭「开机自动更新」并保存后，不再随系统启动，周期同步停止，但当前后台进程仍可接收手动同步请求。地址选择排除临时、tentative、重复检测失败、deprecated 和首选寿命为零的地址；优先选择 IPv6 默认路由 metric 较小的接口。

## DNS 服务商与权限

三端都在设置中选择服务商并填写完整域名，支持根域名和多级子域名。旧版 Cloudflare 配置无需重新填写 Token；读取时自动识别，下一次保存使用新配置格式。切换服务商不会复用另一家的凭据。

### 阿里云 DNS

填写 RAM 用户的 **AccessKey ID** 和 **AccessKey Secret**，不要使用主账号密钥。所需操作：

- `alidns:DescribeDomains`：查询账户实际托管的精确域名，需要 `Resource: *`。
- `alidns:DescribeSubDomainRecords`：读取目标 AAAA。
- `alidns:AddDomainRecord`、`alidns:UpdateDomainRecord`：新增或修改目标记录；按官方支持的资源粒度限制到目标域名。

不需要删除记录权限。自动查找最长匹配的托管域名，不按最后两段猜测根域名，支持独立托管的子域名。只管理**默认解析线路**的单条 AAAA：缺失时创建，TTL 为 600 秒；已有记录只按需修改地址，保留 TTL。重复、停用、锁定或不完整的记录列表会报错，不会自动删除或启用记录。

HTTPS 请求使用 RPC HMAC-SHA1 签名，凭据和签名放在 POST 表单中，不放入 URL；错误不输出密钥或服务端原始报错内容。

- [DescribeDomains / RAM 权限](https://www.alibabacloud.com/help/en/dns/api-alidns-2015-01-09-describedomains)
- [DescribeSubDomainRecords](https://www.alibabacloud.com/help/en/dns/api-alidns-2015-01-09-describesubdomainrecords)
- [AddDomainRecord](https://www.alibabacloud.com/help/en/dns/api-alidns-2015-01-09-adddomainrecord)
- [UpdateDomainRecord](https://www.alibabacloud.com/help/en/dns/api-alidns-2015-01-09-updatedomainrecord)

### Cloudflare

填写 API Token，授予目标 Zone 的 **Zone → Zone → Read** 和 **Zone → DNS → Edit** 权限。新建记录为仅 DNS、TTL Auto；已有记录保留代理等其它属性，按需更新地址和 TTL。同名多条 AAAA 会报错。

## Windows 安装和使用

1. 打开 `dist/IPv6-DDNS.exe`，点击「安装服务」，在 Windows 授权窗口确认。安装后服务默认随系统启动，当前账户登录后会出现托盘图标。
2. 点击「展开设置」，选择 Cloudflare 或阿里云 DNS，填写完整域名（例如 `home.example.com`）及对应凭据；权限见上文。
3. 默认使用手动配置或稳定自动配置的公网 IPv6。要指定地址后缀，勾选「按 IPv6 后缀筛选」，输入末尾的一段或多段十六进制，例如 `::8023` 或 `::abcd:1234`。匹配时忽略大小写和每段的前导零。两种方式都跳过临时地址。
4. 点击「保存设置」保存配置；「立即运行」始终只使用已保存配置，不会保存未提交的编辑。状态区显示同步结果、最近运行和下次检查时间。Token / Secret 留空只会沿用同一服务商已保存的值。
5. 若希望 Windows 的出站连接也优先使用 DDNS 地址，勾选「优先使用 DDNS IPv6 作为源地址」并保存。此选项默认关闭，使用服务本次启动后、当前配置最近一次成功同步的 AAAA 地址。若还未同步成功，可点击「立即运行」。

取消勾选「开机自动更新」后，Windows 服务改为按需启动，定时同步停止，「立即运行」仍可使用。更改开机设置需要 Windows 管理员授权。关闭窗口会收进托盘，右键可以退出托盘。

后台每 5 分钟重新读取网卡地址并检查一次，失败后 1 分钟重试。多个地址符合条件时优先使用 Windows IPv6 接口跃点数较低的网卡，同一优先级下优先使用手动配置的地址。

开启源地址优先后，服务每 15 秒检查一次。只要已同步的地址仍是可用的首选地址，服务就将同网卡、同 `/64` 内其他首选公网 IPv6 的首选期设为 0，保留地址及其剩余有效期。这个设置只影响新建且未显式绑定源地址的连接，其他网卡、前缀或 VPN 仍由 Windows 决定。关闭开机自动更新后，正在运行的服务仍会维护源地址优先。取消勾选并保存、目标失效或服务正常停止时，会尝试恢复未被网络刷新覆盖的首选期。

Windows 托盘诊断日志保存在 `%LOCALAPPDATA%\IPv6DDNS\Logs\tray.log`。记录程序启动和退出、窗口和托盘操作、休眠和唤醒通知、后台请求失败或耗时过长、界面响应超时及恢复；运行中每 5 分钟写入一次响应正常的心跳。界面卡住时，独立监测线程会记录当时的处理阶段。日志不记录域名、IPv6、Token、请求内容或异常载荷，单个文件约 1 MiB，保留两份轮转备份（`tray.log.1`、`tray.log.2`）。文件时间使用本机时间。日志用于定位问题，不会自动结束或重启进程。

Windows 修改 IPv6 首选期需要管理员权限，新安装的 DDNS 服务以 LocalSystem 运行。若已安装旧版，先退出旧版托盘，在管理员 PowerShell 中停止服务，再用新版替换 `%ProgramFiles%\IPv6DDNS\IPv6-DDNS.exe`。将服务账户改为 LocalSystem，再启动服务。升级会保留已保存的配置。

```powershell
Stop-Service IPv6DDNS
# 将新版 IPv6-DDNS.exe 复制到 Program Files 中的安装目录
sc.exe config IPv6DDNS obj= LocalSystem
Start-Service IPv6DDNS
```

Cloudflare 与阿里云的记录创建、TTL 和冲突处理见「DNS 服务商与权限」。

- [Cloudflare Token 创建说明](https://developers.cloudflare.com/fundamentals/api/get-started/create-token/)
- [Cloudflare AAAA 记录接口](https://developers.cloudflare.com/api/resources/dns/subresources/records/)

## macOS 安装和使用

1. 双击 `dist/IPv6 DDNS.app`（或运行 `dist/IPv6-DDNS`）。它是菜单栏应用，不会出现在 Dock 中；点击菜单栏的网络图标选择「打开 IPv6 DDNS」，然后点击「安装服务」。在系统授权窗口确认后，应用会安装后台守护进程，并注册登录时启动的菜单栏程序。
2. 点击「展开设置」，选择 Cloudflare 或阿里云 DNS，填写完整域名（例如 `home.example.com`）及对应凭据；权限见上文。
3. 默认使用手动配置或稳定自动配置（SLAAC）的公网 IPv6。要指定地址后缀，勾选「按 IPv6 后缀筛选」，输入末尾的一段或多段十六进制，例如 `::8023` 或 `::abcd:1234`。匹配时忽略大小写和每段的前导零。两种方式都跳过临时地址。
4. 点击「保存设置」保存配置；「立即运行」始终只使用已保存配置，不会保存未提交的编辑。窗口显示同步结果、最近运行和下次检查时间。Token / Secret 留空只会沿用同一服务商已保存的值。
5. 若希望 Mac 的出站连接也优先使用 DDNS 地址，勾选「优先使用 DDNS IPv6 作为源地址」并保存。它默认关闭；启用后使用当前配置最近一次成功同步的 AAAA 地址。若服务本次启动后还未同步成功，可点击「立即运行」。

后台守护进程由 `com.ipv6ddns.daemon` LaunchDaemon 管理，以 root 身份随系统启动，**不要求用户登录**。菜单栏程序由 `com.ipv6ddns.tray` LaunchAgent 在用户登录后启动；关闭窗口只会隐藏窗口，可从菜单栏重新打开。两者通过 `/var/run/ipv6ddns.sock` 通信，只有安装时使用的用户账户可以访问。

取消勾选「开机自动更新」后，LaunchDaemon 不再随系统启动；打开菜单栏界面或点击「立即运行」时按需启动，定时同步停止。「立即运行」仍可使用。更改开机设置需要系统管理员授权。

后台每 5 分钟重新读取网卡地址并检查一次，失败后 1 分钟重试。多个地址符合条件时优先使用路由度量较低的网卡，同一优先级下优先使用手动配置的地址。两种 DNS 服务商的记录处理与 Windows / Linux 版相同。

源地址优先开启后，守护进程每 15 秒复查。只有当 AAAA 地址仍在本机网卡上、有效且可作为首选地址时，才把同网卡、同 `/64` 内其他首选公网 IPv6 的首选期（preferred lifetime）设为 0，保留地址及其剩余有效期。路由器通告可能重新设定首选期，守护进程会在下一轮重新应用。此开关独立于自动同步：关闭「开机自动更新」不会停用当前运行中的源地址优先。

这会影响本机各应用**新建、未显式绑定源地址**的 IPv6 连接；不会迁移现有连接，也不保证其他网卡、前缀或 VPN 的流量使用该地址。取消勾选并保存、目标不可用，或守护进程正常退出时，会尝试恢复本次进程修改且尚未被网络刷新覆盖的首选期。

安装位置：

- `/Library/PrivilegedHelperTools/IPv6-DDNS`
- `/Library/LaunchDaemons/com.ipv6ddns.daemon.plist`
- `/Library/Application Support/IPv6DDNS/`（配置和安装账户，仅 root 可读）
- `~/Library/LaunchAgents/com.ipv6ddns.tray.plist`

### 从已安装的 macOS 旧版升级

仅替换 `.app` 不会更新已安装的守护进程。先在菜单栏退出旧版托盘（不要卸载），然后在项目目录执行：

```sh
sudo "dist/IPv6 DDNS.app/Contents/MacOS/IPv6-DDNS" --install-admin "$(id -u)"
```

再打开新版 `.app`。安装器会清理旧控制通道并重新注册后台服务，不会删除域名或凭据；新界面与后台程序需要一起升级。安装器默认启用开机自动更新，如不需要可在升级后的设置中关闭。


## 构建 macOS 版

需要 macOS、Xcode Command Line Tools 和 Rust 工具链。界面使用 AppKit；后台 HTTPS 使用 rustls。打包脚本使用 macOS 自带的 `codesign`（用于 ad-hoc 签名）和 `hdiutil`。

```sh
./scripts/package-macos.sh
open "dist/IPv6 DDNS 0.1.0.dmg"
```

脚本会执行 release 构建、生成 `dist/IPv6 DDNS.app` 并用 ad-hoc 签名，再打包出 `dist/IPv6 DDNS <版本>.dmg`。版本号取自 `assets/macos/Info.plist` 的 `CFBundleShortVersionString`。DMG 里是应用本身和指向 `/Applications` 的快捷方式，拖进去即可安装；只包含构建机架构（Apple Silicon 上为 arm64）。

应用使用 ad-hoc 签名且未公证，拷到其他 Mac 首次打开会被 Gatekeeper 拦截：右键点应用选「打开」，或在「系统设置 → 隐私与安全性」中允许。

只想要裸可执行文件时：

```sh
cargo test --locked
cargo build --locked --release
mkdir -p dist
cp target/release/ipv6-ddns dist/IPv6-DDNS
```

`.app` 是启动和安装入口。安装后，后台守护进程和登录时的菜单栏程序都使用 `/Library/PrivilegedHelperTools/IPv6-DDNS`，因此可以把 `.app` 移到「应用程序」或删除；菜单栏图标和配置不受影响。

## 卸载 macOS 版

打开窗口，点击「展开设置」→「卸载服务…」，确认后批准系统管理员授权。卸载会停止并移除 LaunchDaemon、LaunchAgent、保存的配置和安装文件。也可以运行 `dist/IPv6-DDNS --uninstall`（保留了裸二进制时）。卸载后当前菜单栏程序会退出。

## 在 WSL 中构建 Windows 版

需要 Rust、Windows GNU 目标，以及 WSL 内的 `x86_64-w64-mingw32-gcc` 和 `x86_64-w64-mingw32-windres`。下面的命令在项目目录运行。

```sh
rustup target add x86_64-pc-windows-gnu
cargo test --locked
cargo build --locked --release --target x86_64-pc-windows-gnu
mkdir -p dist
cp target/x86_64-pc-windows-gnu/release/ipv6-ddns.exe dist/IPv6-DDNS.exe
```

## 卸载 Windows 版

打开窗口，选择「展开设置」→「卸载服务…」，确认后批准 Windows 管理员授权。卸载会移除 Windows 服务、保存的配置和登录启动项，并在下次重启时删除安装文件。也可以退出托盘后运行 `dist/IPv6-DDNS.exe --uninstall`。

## 界面决策

已确认采用紧凑原生桌面窗口和键盘操作的透明背景 Linux TUI。桌面版的 IPv6 后缀标签与输入框同行垂直居中。交互原型统一保留在 `prototypes/`，不参与正式构建；所有操作仅在内存中模拟，不调用 DNS 或控制系统服务，请勿输入真实密钥。

在项目目录运行桌面界面原型：

```sh
python3 prototypes/preview-ui.py
```

打开输出的本地地址，可切换 macOS / Windows 和 A、B、C 三种布局；Linux 页面提供真实终端原型的启动命令。

终端原型直接运行：

```sh
python3 prototypes/tui.py
```

## 独立 IPv6 远控实验版

macOS 和 Windows 的 --remote-status 只读现有本地服务状态并重查本机网卡。publication 为空时不得开放公网。默认没有公网监听器，启动应用或安装 DDNS 服务不会启动网关。配套源码由 upstream-patches/lock.json 锁定的 LewisOrton/tailremote 提交及主题补丁组成，使用及限制见补丁中的 gateway/README.md。TailRemote 及网关独立安装，不能控制首次登录界面。

## macOS 发布签名与升级验收

旧的 ad hoc 打包已移除。scripts/package-macos.sh 默认要求正式签名和公证，--stage-only 仅供无凭据的构建阶段生成中间文件，不能分发。工作流 .github/workflows/macos.yml 仅在目标仓库首次创建 test/ipv6-r2-macos-sign 分支时触发，构建与签名在不同临时运行器，生成两份 DMG，不创建 Release。签名使用 release 环境并遵守已有分支限制和审批规则。在该环境安全导入原 Developer ID Application 的 MACOS_CERT_P12（base64）、MACOS_CERT_PASSWORD、固定 APPLE_TEAM_ID、APPLE_ID、APPLE_APP_PASSWORD。不要向聊天或仓库提交私钥。签名脚本只查临时钥匙串，匹配证书必须唯一，验证 Team ID、Developer ID 证书链要求和标识符，开启 hardened runtime 和时间戳，公证并装订 App 与 DMG。新增未审查嵌套 Mach-O 时停止，未来需逐一锁定其标识并由内向外签名。

固定安装 /Applications/IPv6 DDNS.app（com.ipv6ddns.app）和 /Applications/TailRemote.app（com.reddawn.tailremote）。DDNS 守护程序是同一可执行文件复制到 /Library/PrivilegedHelperTools/IPv6-DDNS。TailRemote 的 com.reddawn.tailremote.daemon 是启动标签，使用同一个 Contents/MacOS/TailRemote 二进制。真正申请录屏和辅助功能权限的是 TailRemote。不要用另一个团队的上游更新覆盖此构建。

验收需使用已授权的正式 Mac。升级前后分别对上述 App 执行 codesign -dv --verbose=4、codesign -dr - 和 codesign --verify --deep --strict，核对标识、团队及指定要求。在原路径覆盖升级，重启应用，用已授权会话实际验证屏幕画面和可撤销输入，并确认系统隐私设置中没有重复授权请求。首次安装仍需授权，旧版临时签名、原团队不同、新 helper 或系统策略变化均可能需要再次授权。锁屏、注销与冷启动首次登录必须分开记录。
