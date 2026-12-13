# 交接：Hummingbird 热插拔记忆（memory-interface）

> 最后更新：2026-12-13，Claude Code。第四次会话：对比了腾讯、mem0、Hindsight、nanoMuse 四家，和用户逐轮对齐，把设计升到 v0.9 定稿；清理了过时文件；建了 GitHub 私有仓库。
>
> 用途：让接手的人或 Agent（Claude Code、Codex、DeepSeek Harness 等）不用翻聊天记录就能接着做。
>
> 注意：本文件含本机环境信息和协作约定。仓库公开前请删除，或移出仓库。

## 目标

设计 Hummingbird 的第一款产品"热插拔记忆"：一款像备忘录、带个人终生时间线的本地 App，只存关于用户本人的记忆，分三层：

- **记录**：时间线（Agent 写的关于用户的日记）、人生阶段、身边的人（只由用户建）
- **画像**：从记录里提取的"关于你"，一条一句，用户在这里看、改
- **心智模型**：画像整理出的一份固定篇幅的"关于你"，Agent 平时只读这一层

任何 Agent 经用户批准后，都通过同一套公开接口（MCP）读写这份记忆。

## 状态

- **阶段**：设计阶段，**没有任何代码**。用户要求先设计、不写代码，这一要求仍然有效
- **设计**：`DESIGN.md` v0.9，2026-12-13 用户确认定稿。第 9 节列出 16 项待细化或待办，其余都已定
- **仓库**：GitHub 私有仓库 `wh3474812446-design/hummingbird`，2026-12-13 第一次提交并推送。之后每次提交、推送都要用户另行授权；公开仓库要用户明确同意

## 历次会话做了什么

1. **2026-12-10**：通读项目、核对参考链接；写出设计草案；五轮 grilling 定了定位、许可证、结构、反馈、写入、导入、接入与授权、界面方向、第一版范围和发布（v0.3）
2. **2026-12-11**：定存储和接入方式（v0.4）、写入规范（v0.5）；调研 nanoMuse 后按用户要求大改，简化成"时间线 + 短句"（v0.6）
3. **2026-12-12、13**：只读研究腾讯、mem0、Hindsight，写成三方调研报告；加上画像（v0.7）；和用户逐轮对齐，把记忆分成记录和画像（v0.8）
4. **2026-12-13（本次）**：
   - 四家对比，以及和 Hindsight 的逐项对比（采集、整理、分层）
   - 用户定了：在画像上加一层心智模型，Agent 平时只读它；心智模型照 Hindsight 做增量更新；抽取规则和增长控制照搬 Hindsight，冲突处改写
   - 时间线写入规则出了 A/B/C/D 四个方案，用户选 A 并要求收紧：分"这一次"和"一贯"；"这一次"要 3 个不同日子才进画像；去掉"初步"；时间线显示成日记
   - 用户定了：第一版不做私密；时间复核只在"整理一下"时做
   - 从四家参考项目里找了 16 条优化建议，用户授权由 Claude 逐条定：采纳 13 条、部分采纳 1 条、第一版不做 2 条，其中 O16（篇幅调低后只许变短）用户没采纳
   - 写成 v0.9，重画架构图，同步 README
   - 清理：v0.6–v0.8 的旧版设计、交接、README 和架构图，三方调研报告，合并完的规则提案，都移进了废纸篓（见"注意事项"）
   - 建 GitHub 私有仓库并推送

## 关键决定（摘要，以 `DESIGN.md` 为准）

- **定位**：长期产品，永远开源，不商业化，记忆归使用者个人所有。App 用 AGPL-3.0，接口规范和数据格式用 Apache-2.0，不设 CLA
- **App 自身**：不接大模型，不收集数据，不主动联网（唯一例外是"检查更新"，第一次启动时问用户）
- **分工**：语言判断交给接入的 Agent；比较、计算、校验、汇总、留痕交给 App
- **三层**：时间线 → 画像 → 心智模型。用户只改画像；心智模型是生成的，依据一变就先隐掉再重写
- **写时间线**：当场写明说的事，完成任务时写反馈和结果；6 类；偏好、决定、反馈分"这一次"和"一贯"；只挡寒暄、过程、项目内容这类噪音
- **抽取进画像**：照 Hindsight 观察合并（一时还是长期、无关/重复/改变/终结）；"这一次"要 3 个不同日子；"一贯"和明说一次就够；一批最多新建 5 条
- **心智模型**：4 节由 App 原样搬运，4 节由 Agent 写；每节写明回答的问题；每段挂依据；增量更新；写满约 2200 字，不随画像增长；留历史版本
- **读**：平时只读心智模型；不够细时带查询查画像当前条目；时间线只在用户明说时查
- **有时效的内容**：不写不带日期的相对时间；到期由程序隐掉；复核只在"整理一下"时做
- **授权**：第一版只分读、写，不分私密。代价是身边的人和健康注意事项对所有授权 Agent 可见，用户已接受
- **接入**：只接本机 Agent，通过 MCP；第一次连上要用户批准；App 发令牌并核对程序；出错一律拒绝；第一版不做钩子

## 下一步（建议顺序）

1. **画原型**（第 9 节第 2 项）：日记式的时间线、"关于你"、心智模型、身边的人。动手前先问用户要静态图还是能点击的 HTML
2. **写验收脚本**（第 3 项）：第 8 节的 12 个场景、附录 A.11 的 43 道题、附录 C.17 的必须为 0 的用例
3. **实测**（第 4 项）：Codex 和 DeepSeek Harness 是否把服务说明交给模型；Agent 能不能分清"这一次"和"一贯"、会不会按回执做完三步
4. **初版关键词表和格式规则**（第 5 项），先拿真实句子过一遍误报
5. **按真实数据调数字**（第 14 项）：3 个不同日子、180 天、一批新建 5 条、各节篇幅
6. **等第一版稳定后再议**：加密、签名、公开仓库、远程接入、私密分级、钩子等（第 9 节）

每做完一项，回写 `DESIGN.md`：升一个版本号，并在开头写清这次改了什么。

## 产出物位置

| 文件 | 内容 |
| --- | --- |
| `memory-interface/DESIGN.md` | 设计 v0.9 定稿，**设计内容只以这份为准**。附录 A 是给 Agent 的读写规范 v3.0，附录 C 是程序校验细则，附录 D 是心智模型样例 |
| `memory-interface/architecture.svg`、`architecture.png` | v0.9 架构图（PNG 是 3200×2128，用无头 Chrome 从 SVG 渲染） |
| `memory-interface/HANDOFF.md` | 本文件 |
| `README.md`（仓库根目录） | 项目愿景和路线图，已同步到 v0.9。DESIGN 改到 README 写到的内容时，要一起改 |
| `.gitignore`（仓库根目录） | 忽略 `.DS_Store` 和 Office 锁文件 |
| `desktop-agent/`、`mobile-agent/`、`hardware/` | 空目录，git 不跟踪 |
| `~/Desktop/记忆层竞品分析/` 下的 nanoMuse、TencentDB-Agent-Memory、mem0、hindsight | 参考项目源码，只读（见"本机环境"） |

## 需要的权限（协作约定）

- **写代码**：用户明确说"写代码""开始实现"之前，不写应用代码。原型也要先问
- **git 与发布**：仓库已建为私有。之后每次提交、推送都要用户授权；不公开仓库，除非用户明确同意
- **花钱**：不做任何花钱的事，包括苹果开发者计划、域名等
- **设计决定**：产品方向、技术栈、架构、数据模型、核心交互这类重要决定，先给出选项和推荐，由用户拍板。用户几次授权由 Claude 定（v0.7、v0.8 最后一轮、v0.9 的 16 条建议），都只管那一轮
- **调研**：调研结论先在对话里给用户看；用户认可之前，不改 DESIGN.md
- **验证**：改设计时要验证后果，能算的写几行代码算，能查的去读原始资料；并对照产品定位说明为什么这样最优
- **照着做过的抄**：规则优先照搬参考项目验证过的做法，冲突处才改写并写明原因（用户 2026-12-13 的要求）
- **查事实**：能在本机或网上查到的事实自己查，不要拿去问用户
- **文档**：用中文写，先给结论和推荐。设计内容只改 `DESIGN.md`，不另开平行文档
- **拍板问题**：选项里如果有用户可能不熟的技术概念，先用一句大白话说明
- **产品口径**：用户不想被打扰。设计里不要加等用户处理的队列、提醒或确认环节

## 本机环境（2026-12-10 实测，之后补充）

| 项 | 情况 |
| --- | --- |
| 系统 | macOS 27.2，FileVault 已开启 |
| GitHub | `gh` 已登录，账号 `wh3474812446-design`，协议 https |
| Codex | 命令行版 0.163.0。`~/.codex/config.toml` 里已配置 4 个 MCP 服务，没开 `codex_hooks`。Agent 可以自己运行 `codex mcp add` 完成登记。默认沙盒只限制写、不限制读 |
| DeepSeek Harness | 在 `/Applications`，版本 0.2.2-rc.5，预览版。MCP 配置在 `~/.dsh/profiles/desktop/cordis.patch.yml`，改完要重启。会读取服务说明和资源，不支持提示模板，没有钩子 |
| ChatGPT 桌面版 | 和 Codex 共用一份 MCP 配置。已知 bug：本机工具可能不在聊天里出现（openai/codex #38162） |
| 参考源码 | `~/Desktop/记忆层竞品分析/` 下，都只读、不运行：nanoMuse `e618897`；腾讯默认分支 `feat/server_team` @ `8dd01fe`（团队版），个人版用 `git show origin/main:路径` 看；mem0 `50d6f443`，已删除的 OpenMemory 用 `git show ea2ee075^:openmemory/...` 看；Hindsight `fe2a6ddba`，稀疏检出 |
| 渲染图片 | 用无头 Chrome 截图，要加 `--no-sandbox`：`"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" --headless=new --no-sandbox --force-device-scale-factor=2 --window-size=1600,1064 --screenshot=输出.png file://…/architecture.svg` |

## 注意事项

- **被清理的旧文件在废纸篓**：`~/.Trash/hummingbird-清理-2026-12-13/`，包括 `archive/`（v0.6、v0.7 的设计，旧交接，v0.8 前的 README，v0.7 架构图）、`research/`（三方调研报告的 Markdown 和 Word，以及 v0.9 的规则提案）。清空废纸篓前它们都还能找回。git 历史从 v0.9 开始，不含这些旧文件
- v0.9 推翻了 v0.8 的几条规则：Agent 只读画像 → 平时只读心智模型；"你是什么样的人"推断要 2 天、不够标"初步" → 所有推断要 3 个不同日子，去掉"初步"；授权分普通、私密 → 只分读写；项目技术决定写进时间线的示例 → 不写。翻早期记录时，以 v0.9 为准
- 历次会话的完整记录在 `~/.claude/projects/-Users-ice-2102-Desktop-hummingbird/`：第一次 `35d2c4b4-f9ee-481d-81f5-01143047e2f2.jsonl`；第三次 `3818afc9-8d9f-4085-b9a4-bab0cdf71066.jsonl`；第四次（本次）`bd4bfce1-0a6b-438c-acf1-971a40ecdf60.jsonl`
- 在 Claude Code 的沙盒里没法嵌套运行 `codex sandbox`。要实测 Codex 沙盒能读到什么，得在普通终端里跑
- 有的客户端会截断 MCP 服务说明，例如 Hermes Agent 默认只保留 2048 字符。v0.9 的服务说明是 776 字符（UTF-8 1906 字节）；关键规则在工具说明、回执和心智模型末尾再写一遍
- MCP 规范 2026-07-28 版把服务说明字段从 `initialize` 挪到了 `server/discover` 的返回里，实现时两种都要兼容
- DeepSeek Harness 还在预览期，配置格式可能会变，验收前要重新确认

## 参考来源

参考项目的具体文件和链接见 `DESIGN.md` 末尾的"参考"。另外几项只在交接时有用：

- [openai/codex #38162](https://github.com/openai/codex/issues/38162)：ChatGPT 桌面版本机 MCP 的已知问题
- [Composio：给 DeepSeek Harness 接 MCP 服务](https://composio.dev/content/how-to-connect-mcp-servers-to-deepseek-harness)
- 存储与加密（2026-12-11 调研）：[Codex 沙盒能读哪些文件](https://dopbase.com/blog/codex-sandbox)、[macOS 27 的应用数据保护只覆盖苹果指定的 App](https://wojciechregula.blog/post/golden-gate-appdata-protection/)、[Signal 桌面版把数据库密钥改存钥匙串](https://www.bleepingcomputer.com/news/security/signal-downplays-encryption-key-flaw-fixes-it-after-x-drama/)、[不签名的 App 每次升级都弹钥匙串窗口](https://github.com/UCSLabs/mailcraft/issues/1982)、[自制证书签名后升级不再弹窗的实测](https://github.com/sunerpy/voltip/pull/29)、[SQLCipher 许可证](https://www.zetetic.net/sqlcipher/license/)、[SQLite3 Multiple Ciphers](https://github.com/utelle/SQLite3MultipleCiphers)、[记忆类 MCP 服务对比](https://mnemoverse.com/docs/library/memory-mcp-servers-compared)、[Mem0 从仓库删除本地版 OpenMemory](https://github.com/mem0ai/mem0/pull/6530)
- 记忆投毒的公开案例：[SpAIware](https://embracethered.com/blog/posts/2024/chatgpt-macos-app-persistent-data-exfiltration/)、[Gemini 记忆投毒](https://embracethered.com/blog/posts/2025/gemini-memory-persistence-prompt-injection/)
