# 已登录 macOS 会话的锁屏输入授权原型

本目录只运行离线夹具。不会注册 SMAppService、监听端口、创建系统事件或读取用户凭据。应用、安装包和正式签名脚本不包含此目录。不要输入真实密码。测试唯一可传递的事件是无载荷的 Swift 枚举值，模拟助手只计数。

## 复现

需要本地 TailRemote Git 对象库（包含锁定 commit 即可）、Swift 6、Python 3.11+、OpenSSL 3 及网关依赖 aiohttp、cryptography。在本目录执行以下命令，参数为本地仓库路径。

```sh
python3 -B run.py /path/to/local/tailremote
```

运行器在本目录忽略的 .work 内复制 Git 对象、应用 DDNS 的完整锁定补丁系列、核对 tree 后才编译和导入。临时随机测试身份只写入私有临时子目录，正常退出时清理。不要提交 .work。主机侧的随机测试口令和桥接值只经本地匿名管道传入。测试不使用公网地址、真实设备或生产配置。已在 Linux Swift 6.1.2、Python 3.12、aiohttp 3.14.5、cryptography 51.0.1 上运行，未用 macOS SDK 编译。

## 哪些代码实际运行

| 环节 | 测过的代码 | 仍模拟的部分 |
| --- | --- | --- |
| 客户端身份 | 锁定版 direct.tls，TLS 1.3 双向握手及加密请求，拒绝缺失或不受信任的客户端 | MemoryBIO 内存传输，没有浏览器、网络接口或 HTTP 解析器 |
| 会话口令 | direct.Gateway.handle 的来源限制、桥接头、Cookie、offer 与候选改写。运行器从锁定版 Server.swift 和 DirectNetwork.swift 提取并编译原有口令比较、失败限速、Cookie 验证和来源比较函数 | Swift HTTP 和配置适配器、合成 SDP、媒体连接回调。没有运行整个 macOS 宿主或真实 WebRTC |
| 控制许可 | 成功 offer 后才建立独立 Channel，额外要求系统批准、本地用户同意、受信进程、可控制状态和同一控制台的锁定证据 | 本地观察值、签名验证、连接对象、时钟与批准状态为测试注入。上游 cookie 本身不能赋予锁屏输入权 |
| 投递 | Window.swift 每次校验后同步调用 MockHelper.accept。正例计数从 0 到 2，网关关闭后仍为 2 | 无 IPC、无 HID、无键值。Approval.swift 的 macOS 分支只转换 SMAppService.Status，Linux 不编译该分支 |

会话绑定使用对象身份，同时核对 UID、审计会话、图形会话和单次锁定代次。测试额外限定同一 TLS 连接并检查重连。现实浏览器会复用或更换 HTTP 连接，正式实现还需把已批准的 offer 与实际已建立的 DTLS/SCTP 控制通道绑定，不能把网页连接、IP 或 Cookie 误当作该通道。原型一次授权最多 15 秒、128 次探针，证据最多 250 毫秒，属于测试参数。超时在投递时检查。退出、切换、解锁、证据中断及撤销直接废止授权，重新锁定不会恢复。普通安全输入框始终不能产生锁定证据。

八组测试覆盖正向链、缺证及错证、错误口令及限速、错误桥接值、来源和 Cookie、相同客户端新连接、缺任一授权、切换后切回、过期边界、撤销、重连、回放、模拟助手失败及证据缺失。模拟输入只能由同进程测试驱动，不能把 Fixture.swift 的标准输入命令解释器接到生产服务。

## 真实接入的前置条件

- [SMAppService.register](https://developer.apple.com/documentation/servicemanagement/smappservice/register%28%29) 要求 LaunchDaemon 由管理员批准。[enabled](https://developer.apple.com/documentation/servicemanagement/smappservice/status-swift.enum/enabled) 只代表有资格运行。不能代替逐次验证调用方和控制会话。应沿用上游注册机制，保留补丁 09 对旧助手的隔离。未来只有通过评审的最小按需助手可以接收请求，不复用原上游常驻服务。
- Apple 提供 [lock](https://developer.apple.com/documentation/endpointsecurity/es_event_lw_session_lock_t) 和 [unlock](https://developer.apple.com/documentation/endpointsecurity/es_event_lw_session_unlock_t) 事件及 graphical_session_id。它们是变化通知。启动时已锁、观察中断、事件丢失、用户切换或缺少即时可靠的状态复核均应拒绝。不能定时刷新旧事件的时间戳充当新证据。仍需证明观察与实际投递间不会把输入送到解锁后的桌面。
- [es_new_client](https://developer.apple.com/documentation/endpointsecurity/es_new_client%28_%3A_%3A%29) 明确要求 Apple 授予 Endpoint Security entitlement。[Apple 示例](https://developer.apple.com/documentation/endpointsecurity/monitoring-system-events-with-endpoint-security)还涉及额外隐私授权。此路径权限成本高，未申请或启用。安全输入信号、普通通知及保护数据可用性都不能独立证明锁定。未找到已验证的低权限替代。
- 本轮没有验证真实 IPC、TCC、系统是否允许合法事件到达锁屏。签名通过也不能证明这几项。未来只能由独立可信方校验真实身份、前台会话和同一连接的控制授权，助手不得接受网络端自行声明的状态。

## 免费测试签名单独评审

本机无特权的离线测试不要求 Developer ID。Apple 文档没有把 Developer ID 列为所有本机 SMAppService 注册的统一前提，本轮没有在机器上试注册。Apple Development 能否用于具体开发构建取决于团队、授权和配置文件。固定自签不能提供 Apple 团队信任链，两者均不会自动授予 Endpoint Security 资格。单独钉住测试叶证书仍不能证明设备当前锁定或本次会话获准。免费方案仅限本目录的无特权模拟，未批准真实助手注册。独立分发沿用 [Developer ID Application](https://developer.apple.com/documentation/xcode/creating-distribution-signed-code-for-the-mac)、同团队指定要求、严格运行时与公证。绝不继承网关的本地库校验例外。

## 未来验收（须另行授权）

先在隔离机用合成身份复验签名、管理员拒绝和撤销，随后仅以计数探针检查实际控制通道断开、快速用户切换、锁定与解锁交界、普通密码框及丢事件。不能可靠证明目标时停止。确认合规后才可分开评审真实输入交付。用户本人只在系统认证界面输入，禁止记录键流、剪贴板、回放、截图或第三方接收。撤销与回退见 [独立评审](../../MAC-LOCK.md)。本轮不测试首次登录前场景。
