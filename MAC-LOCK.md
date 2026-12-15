# Mac 已登录后锁屏输入评审

**当前结论：仅离线原型。** 不提供「允许锁屏输入」开关，没有可注册的锁屏助手。桌面远控、登录后自动恢复、DDNS 系统服务保持原有权限。远程能看到画面不能证明可以输入。不要在远控网页中试填真实系统密码。

[Swift 离线原型及复现说明](prototypes/lock-input/README.md)覆盖现有网关和上游口令校验、短时窗口以及模拟助手计数。正式构建不包含原型。

## 真机对照及范围

用户反馈，独立公证版 TailRemote v2.1.0 在本人批准 Remote Unlock 后，已登录会话锁屏可由已认证客户端手动解锁。完全注销后该版连接中断。此处只记录对照结果，不代表嵌入版已通过，不开展登录窗口开发。未记录设备标识或认证信息。

核对 [v2.1.0](https://github.com/LewisOrton/tailremote/blob/b553371740ef42e4b035d7133d76ef01510dd582/macos/Sources/TailRemote/Platform/PrivilegedInputDaemon.swift) 与锁定上游版本，输入助手的 Git blob 均为 `6b86f4a0479adb7274882a4ee83199d2d1bd8368`。相同源码不意味着签名、指定要求、系统批准或 TCC 授权可移植。现有官方助手必须保持独立。

## 为什么不能直接接上上游

基于 [4535e56 的进程与 IPC](https://github.com/LewisOrton/tailremote/blob/4535e56e3175387865e29c54324155e3ea98a42e/macos/Sources/TailRemote/Platform/PrivilegedInputDaemon.swift#L288-L429) 和 [启动配置](https://github.com/LewisOrton/tailremote/blob/4535e56e3175387865e29c54324155e3ea98a42e/macos/Packaging/com.reddawn.tailremote.daemon.plist) 逐项核对。

- 上游以同一可执行文件启动 daemon，RunAtLoad 和 KeepAlive 均开启。接入时用审计令牌及自身指定要求检查进程。调用方提交会话标识和显示器，助手没有把它们独立绑定到前台控制台用户、当前审计会话及获准控制的远端连接。即使签名正确也不能证明本次操作已授权。嵌入版的匿名启动管道也不证明父进程身份。
- 安全输入可能发生在普通桌面。其开启、关闭都不能证明控制台已锁定。Apple DTS 也明确区分[受保护数据可用性与锁屏](https://developer.apple.com/forums/thread/850327)。Apple Endpoint Security 提供会话锁定与解锁事件，获取资格和连续性限制见原型说明。未确认普通应用有覆盖目标系统和快速用户切换的可靠即时判据。不能把通知、屏保、进程名或私有字典值当成授权。
- 本地固定自签没有可用于此方案的 Apple 团队信任链。未验证系统是否接受这一身份注册，不能断言所有自签都会被系统拒绝。本项目不允许用它授权高权限组件。Apple Development 可研究受控开发签名，不等于满足发布策略。独立分发采用同团队 [Developer ID Application](https://developer.apple.com/documentation/xcode/creating-distribution-signed-code-for-the-mac)、严格运行时、公证和指定要求。网关本地测试例外不得传递给其他进程。

## 本次可复现的隔离

补丁 09 只在 DDNS_EMBEDDED 构建排除上游注册、客户端及 daemon 实现，保留补丁 07 的安全输入拒绝和非 root 启动限制。上游独立构建保持原有路径。嵌入构建遇到残留 Library 中止，换干净副本重建。按 upstream-patches/README.md 在干净副本应用锁定系列，运行以下离线检查。

```sh
python3 scripts/test-embedded-tools.py
python3 scripts/test-sign-helpers.py
cargo test --offline --locked
```

模拟包分别在三层放入 Library、在外层声明特权程序、在宿主混入上游 IPC 或注册标记，均应拒绝。二进制字符串只是回归提示，无法证明代码身份。合成包模拟 lipo，未执行 Swift、签名、服务管理或输入。回退时整体恢复 DDNS 提交 b2fe0ba 对应的补丁系列及锁，不单改 tree。此版本没有需要管理员卸载的锁屏组件，禁止顺手移除独立 TailRemote 或 DDNS 服务。

## 最小候选及后续验收门槛（未实现）

1. 先由 Apple 支持的机制可靠确认当前已登录用户、前台审计会话和锁定状态，证明可在该系统版本合法送达输入。无法确认则停在此处。要求独立的受信本机授权方验证远端认证和控制许可，禁止信任网关传来的布尔值、会话字符串或本地任意启动的同签名宿主。
2. 未来独立开关默认关，和登录恢复分开。说明权限后由管理员明确批准 [SMAppService](https://developer.apple.com/documentation/servicemanagement/smappservice/register%28%29)。待批准、拒绝、状态未知均不可用。按需唤醒独立最小助手，无网络、无脚本或命令、无密钥、无通用数据接口。双向 IPC 固定审核过的角色、版本、签名要求、受保护安装位置和实际连接审计身份。拒绝同团队不同程序、旧版本、同名副本、调试权限及库校验例外。
3. 只允许绑定本次远端连接、本次锁定和控制台的短时授权。每次操作重新检查，断连、撤权、切用户、解锁、退出、超时或证据缺失即撤销并丢弃排队事件。重新连接或再次锁定不得复用旧授权。不接受粘贴、文本批量提交、宏或重试。禁止记录输入、凭据、屏幕或事件内容。
4. 仅在另获授权的隔离机用合成账号验证上述正反例，含普通密码框、只读连接、快速切换和后台失联。管理员撤销先在应用停止并废止所有授权，再执行系统注销注册，核对状态及连接关闭。若注销失败，保持拒绝并提示管理员在系统设置「通用 → 登录项与扩展」停用对应后台项，核实停止后再回退。移除应用和关闭登录恢复均不能代替撤销。
