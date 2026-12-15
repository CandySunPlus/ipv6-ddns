# TailRemote 版本管理

当前测试基线是 [4535e56](https://github.com/LewisOrton/tailremote/commit/4535e56e3175387865e29c54324155e3ea98a42e)，首次送签源码记录在 ipv6-ddns 提交 000ad6ae7d752caec9f1fe839b53d0aa555e9b60。尚无上一版已完成签名及验收的 pin，因此 previous 为空。v2.1.0 是比较基准，不视为已验收的回退包。

- 日常在 DDNS 仓库运行 `python3 scripts/check-tailremote.py`。候选按稳定三段数值标签选择，不含预发布。手动工作流 Check TailRemote upstream 不接触 Secrets 或 release 环境，待获准进入默认分支才会显示手动按钮。没有启用定时任务。
- 复现时用独立临时目录克隆 https://github.com/LewisOrton/tailremote.git，检出 lock.json 的 commit，再从 DDNS 根目录执行 `python3 scripts/check-tailremote.py --apply-locked /绝对路径/临时仓库`。此模式会修改该干净副本并校验 Git tree。失败时丢弃临时副本。
- 升级先审查 compare 链接，特别是权限、输入、鉴权、媒体、更新器、构建脚本和依赖锁。另建本地候选副本，逐个 git apply --index 主题补丁；冲突时查看失败的补丁名、文件和行号。只重生成相应主题，保持 01 传输、02 Mac、03 Windows、04 独立网关和测试、05 打包、06 DDNS 自动证书与网关换证分开。不要改动 DDNS 配置或传递凭据。
- 干净应用只证明补丁兼容。人工批准候选后，在无签名环境检查 DDNS cargo test --locked、TailRTC CTest、网页 node --test tests/*.test.mjs、网关回环测试、Mac 和 Windows 原生构建及权限回归。通过后才可提出试签专用候选锁，记录完整 SHA 和 git write-tree。签名另行审批，禁止将检查结果直接传入签名任务。核实两份 App 的 Team ID、指定要求、公证、装订及升级授权后才接受新锁，将原可用 commit、tree 和 DDNS 版本记录到 previous。
- 回退用记录的 DDNS 版本同时恢复锁、补丁、构建脚本和许可证，检查树哈希后重新走验证流程，或使用上一份已验证安装包。不要只把 commit 改回去。此次一次性分支签名不会因追加跟踪提交而重新执行。
