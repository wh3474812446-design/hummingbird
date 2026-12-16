# Hummingbird 热插拔记忆 · 设计交接

**接手开发请先看[开发交接](app/HANDOFF.md)。** 本文保留截至 2026-12-15 的设计沿革、原型限制和资料位置。当前进度、待修问题和验证结果由开发交接维护。

## 设计依据

| 要查的内容 | 入口 |
| --- | --- |
| 产品目标与版本演进 | [项目说明](../README.md) · [设计 v0.13 版本记录](DESIGN.md) · [架构图](architecture.png) · [SVG 源文件](architecture.svg) |
| 为什么这样设计 | [主要取舍](DESIGN.md#L1117) · [验证结果](DESIGN.md#L1196) · [后果和代价](DESIGN.md#L1246) |
| 页面与数据规则 | [界面](DESIGN.md#L801) · [字段](DESIGN.md#L1698) · [程序校验](DESIGN.md#L1715) · [Agent 读写规范 v3.2](DESIGN.md#L1298) |
| 已定结论与后续事项 | [开发对照表第 20 节](开发对照表.md#20-设计决策)收录 15 组已定结论。[设计第 9 节](DESIGN.md#L1093)的 16 项后续事项另见[第 23 节](开发对照表.md#23-发布与后续)。 |

设计变更统一记录在 `DESIGN.md`，更新版本说明，涉及项目定位时同步 README。[桥接程序](app/bridge/src/rules.rs)在构建时会嵌入设计文档，运行时从附录 A 提取规范，修改规范时要核对工具返回内容。调整设计或原型行号后，复核开发对照表里的行号引用。

## 原型与评审

使用仓库内的[可点击原型](prototype/index.html)。[35 个画面索引](开发对照表.md#24-原型索引)集中维护截图、跳转地址和示例数据。用户要求不参考桌面上更早的 `~/Desktop/prototype/`。

截至设计交接，用户看过并确认的是 v0.10。第一轮评审原件在 `~/Desktop/Hummingbird 记忆产品原型评审｜发现的问题与改进建议.md`。后续调整及未采纳项见[设计取舍](DESIGN.md#L1117)，未定建议见[对照表中的范围说明](开发对照表.md#L593)。评审中的「这不准确」在后续版本对应删除。

### 演示限制

- 删除、批准、保存和撤销只关闭弹层，不修改数据。暂停读写可以切换。编辑时的「部分」下拉框不能操作。
- 搜索只按字面包含匹配。侧栏和菜单栏统计当天写入，App 按上次查看以来的写入计数。
- 导回的文件名、备份位置、接入页的开场读取次数和拒收数据均为固定示例。原型点击与布局结果见 [v0.13 验证记录](DESIGN.md#L1209)，应用验收另见[测试矩阵](app/tests/测试与验收矩阵.md)。

### 复现截图

2026-12-15 使用 Chrome 无头模式，设备缩放为 2。原型窗口 1120×750，输出 2240×1500，虚拟时间预算 1500 毫秒，隐藏滚动条。架构图窗口 1600×1064，输出 3200×2128。网址中的中文需要编码，图 35 的额外操作见画面索引。

当时用 Node 24 和 Chrome 调试接口验证页面，每个实例使用独立的 `--user-data-dir`，临时脚本未入库。更改示例数据后，按[设计第 10.2 节](DESIGN.md#L1196)复核规则，检查是否与附录 A 的示例句重复。

## 历史决定与资料

- 2026-12-13 的评审参考了四个项目。16 条建议中采纳 13 条、部分采纳 1 条，首版搁置 2 条。用户未采纳 O16「篇幅调低后只许变短」。v0.9 起采用三层记忆，早期方案见版本记录。
- 2026-12-14 至 15 日的界面以用户提供的 macOS 备忘录截图为准。条带图放大最近 12 个月、采纳建议不计反例、来源减少但条目仍有效时保留模型段落，均有[设计依据](DESIGN.md#L1117)。当时关于同句再次提及用户时省略主语或使用「自己」的建议尚未写入规范。
- 重要设计决定由用户确认。调研建议先讨论，确认后再修改设计。此前委托 Claude 处理的 v0.7、v0.8 最后一轮及 v0.9 的 16 条建议仅限当轮。修改原型、实现应用、提交和推送各按用户授权执行。仓库于 2026-12-13 公开，用户当时同意保留原交接中的本机环境信息及提交作者邮箱。
- 参考仓库位于 `~/Desktop/记忆层竞品分析/`，只读、不运行。对照版本为 nanoMuse `e618897`、Hindsight `fe2a6ddba`、mem0 `50d6f443`、腾讯团队版 `feat/server_team` 的 `8dd01fe`。腾讯个人版查 `origin/main`，旧 OpenMemory 查 `ea2ee075^`。文件位置见[设计参考](DESIGN.md#L1905)。

<details>
<summary>早期档案与会话索引</summary>

早期环境记录涉及 Codex 配置 `~/.codex/config.toml` 和 DeepSeek Harness 配置 `~/.dsh/profiles/desktop/cordis.patch.yml`。客户端版本和配置以验收时实测为准。

Git 历史从 v0.9 开始。此前的设计、交接、架构图、调研和规则提案曾移到 `~/.Trash/hummingbird-清理-2026-12-13/` 的 `archive/`、`research/`。旧图 `17-导入记忆列表.png` 曾移到 `~/.Trash/hummingbird-原型旧截图-2026-12-15/`。这些是当时的归档位置，未核实文件是否仍在。

前五次会话的历史记录目录为 `~/.claude/projects/-Users-ice-2102-Desktop-hummingbird/`。

- `35d2c4b4-f9ee-481d-81f5-01143047e2f2.jsonl`
- `bea7c61f-7b18-4762-ada8-a7574a356005.jsonl`
- `3818afc9-8d9f-4085-b9a4-bab0cdf71066.jsonl`
- `bd4bfce1-0a6b-438c-acf1-971a40ecdf60.jsonl`
- `18bbe35f-bb8f-4c77-a3a3-0742c4fa084d.jsonl`

</details>

## 补充参考

- **客户端接入**　[openai/codex #38162](https://github.com/openai/codex/issues/38162) · [Composio：给 DeepSeek Harness 接 MCP 服务](https://composio.dev/content/how-to-connect-mcp-servers-to-deepseek-harness)
- **存储与签名**　[Codex 沙盒能读哪些文件](https://dopbase.com/blog/codex-sandbox) · [macOS 27 的应用数据保护只覆盖苹果指定的 App](https://wojciechregula.blog/post/golden-gate-appdata-protection/) · [Signal 桌面版把数据库密钥改存钥匙串](https://www.bleepingcomputer.com/news/security/signal-downplays-encryption-key-flaw-fixes-it-after-x-drama/) · [不签名的 App 每次升级都弹钥匙串窗口](https://github.com/UCSLabs/mailcraft/issues/1982) · [自制证书签名后升级不再弹窗的实测](https://github.com/sunerpy/voltip/pull/29) · [SQLCipher 许可证](https://www.zetetic.net/sqlcipher/license/) · [SQLite3 Multiple Ciphers](https://github.com/utelle/SQLite3MultipleCiphers)
- **其他记忆服务**　[记忆类 MCP 服务对比](https://mnemoverse.com/docs/library/memory-mcp-servers-compared)
- **记忆投毒案例**　[SpAIware](https://embracethered.com/blog/posts/2024/chatgpt-macos-app-persistent-data-exfiltration/) · [Gemini 记忆投毒](https://embracethered.com/blog/posts/2025/gemini-memory-persistence-prompt-injection/)
