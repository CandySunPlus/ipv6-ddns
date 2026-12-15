# 本机只读核对

**建议先停在诊断阶段，不为本次验收购买开发者会员。** 目前没有找到同时满足独立锁屏证据、每次投递只到该锁屏、同一已认证连接以及单次管理员批准的免费公开路径。购买证书本身不能补齐这些证据。未安装测试，不推断系统必定拒绝某种签名。

## 最小真实检查

仅在已授权的开发 Mac 上，以普通登录用户运行。工具不扫描钥匙串、不签名、不修改服务或权限，不创建网络监听。请只指定已知的本地应用副本，无需安装任何东西。若缺少工具、应用或开发环境，在该项停止。

1. 在本目录用 Python 3 检查现有构建。第二个路径可省略。无需运行任何被检应用。

   ```sh
   python3 -IB inspect_mac.py "/Applications/IPv6 DDNS.app" --official "/Applications/TailRemote.app"
   ```

   严格验签与外部签名要求分开报告。只输出类别及布尔值，不输出签名人、Team ID、证书、路径或原始工具输出。若要对照 Apple Development，可指定一份已有的开发签名构建。不创建证书。没有这样的构建就记为未测。runtime_label、开发签名标签与 entitlement 仅为当前架构的静态线索。es_claim 不是 Apple 批准证明。两个签名即使同团队也不能互用助手。该检查不评估公证、安装位置可信性或运行中进程身份。

2. 可选用已有 Swift 环境，在本人本地桌面执行以下命令。30 次采样期间本人可以手动锁屏，采样结束后自行在本机解锁。工具不要求输入，不读取窗口、通知、键盘或密码。若系统休眠，采样可能延长。

   ```sh
   swift ConsoleCheck.swift
   ```

   只统计主控制台 UID 与进程用户相同、不同或取不到的次数。[Apple 的接口说明](https://developer.apple.com/documentation/systemconfiguration/scdynamicstorecopyconsoleuser%28_%3A_%3A_%3A%29)限定为主控制台，不能证明锁定状态或图形会话代次。全部相同也不构成授权。不同或未知应拒绝。工具不提供解锁判断。

## 证据和停止条件

| 项目 | Apple 或上游明确说明 | 本项目判断 |
| --- | --- | --- |
| SMAppService | [注册规则](https://developer.apple.com/documentation/servicemanagement/smappservice/register%28%29)要求管理员批准 LaunchDaemon。[Apple DTS 开发示例](https://developer.apple.com/forums/thread/802443)使用同一开发团队自动签名，未要求先公证分发 | 尚无只读接口能验证一份未注册的新助手实际会否注册、运行或获准投递。不要从独立版状态推断嵌入版批准 |
| Developer ID Application | [Developer ID](https://developer.apple.com/help/glossary/developer-id-certificate/)是会员的独立分发证书 | PeerTrust.swift 固定该证书类型、团队、角色和各架构 CDHash 是项目选择。没有证据表明 Apple 统一要求本机开发也用 Developer ID |
| Apple Development | [Apple 账户与 Personal Team](https://developer.apple.com/help/account/basics/about-your-developer-account)可用于受限的个人设备测试。[开发证书](https://developer.apple.com/help/account/certificates/certificates-overview/)与分发证书用途不同 | 不保证免费团队支持目标助手及受限资格。即使有 Apple 团队标识也不匹配当前分发证书要求。无需为验证本项开通会员 |
| 固定自签 | [Apple 签名指南](https://developer.apple.com/library/archive/documentation/Security/Conceptual/CodeSigningGuide/Procedures/Procedures.html)说明自签可验证自己定义的指定要求 | 验签通过不提供 Apple 团队身份。不能把助手的信任链换成自签或放宽库校验 |
| Endpoint Security | [锁定](https://developer.apple.com/documentation/endpointsecurity/es_event_lw_session_lock_t)与[解锁](https://developer.apple.com/documentation/endpointsecurity/es_event_lw_session_unlock_t)事件携带图形会话 ID。[客户端](https://developer.apple.com/documentation/endpointsecurity/es_new_client%28_%3A_%3A%29)要求专门 entitlement 和完全磁盘访问的 TCC 批准。[示例](https://developer.apple.com/documentation/endpointsecurity/monitoring-system-events-with-endpoint-security)要求单独申请资格 | 仅此 API 路线要求这些权限。不是所有锁屏助手的系统前提。即使已有资格，也仍需解决启动时状态、漏事件和投递瞬间目标切换。不要申请额外权限作试探 |
| 其他状态 | [Apple DTS 答复及追问](https://developer.apple.com/forums/thread/850327)说明受保护数据可用性关联密钥包，并不保证与图形锁屏同步 | 普通密码框、安全输入状态、非公开锁屏通知和私有字典字段都不能独立放行 |

锁定上游的 [build.sh](https://github.com/LewisOrton/tailremote/blob/4535e56e3175387865e29c54324155e3ea98a42e/macos/build.sh#L91-L122)包含开发签名与临时签名的构建分支。这不能证明服务注册会成功。[助手](https://github.com/LewisOrton/tailremote/blob/4535e56e3175387865e29c54324155e3ea98a42e/macos/Sources/TailRemote/Platform/PrivilegedInputDaemon.swift#L341-L369)核对调用者审计令牌与自身指定要求，[调用端](https://github.com/LewisOrton/tailremote/blob/4535e56e3175387865e29c54324155e3ea98a42e/macos/Sources/TailRemote/Platform/PlatformInput.swift#L151-L159)使用安全输入信号。二者并未向助手独立证明远端已授权的 DTLS 控制连接、锁定目标及投递瞬间归属。官方版成功和原型测试通过都不补足这一差距。

下一步需要平台层证据：有文档保证的即时锁屏判定及限定目标的投递语义，或 Apple 明确支持的等价机制。没有该证据就不进入注册测试。只读检查不会启用功能。
