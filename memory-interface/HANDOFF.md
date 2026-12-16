# Hummingbird 热插拔记忆 · 交接

**2026-12-16（新加坡时间）· App 0.1.0 调试版 · 代码审查的 11 项和复查发现的 P3 都已修复，去冗余已完成，产品验收待用户确认。**

常规回归 126 项、打包验证 1 项通过。16:38 的本地调试包已包含 MCP 文案优化，详见[验证记录](#验证记录)。**接下来先做用户验收**，在独立验收库里用虚构数据走一遍撤销、整库导出导回、编辑保存、阶段归属和确认弹窗，再决定是否把真实记忆交给这个版本。

本文是唯一的交接文档，当前进度、待办、验证结果和资料位置都在这里。2026-12-16 起合并了原来的设计交接和 `app/HANDOFF.md`。

## 接下来

| 顺序 | 事项 | 怎么做 |
| --- | --- | --- |
| 1 | 用户验收 | 按 [macOS 验收步骤](app/tests/macos.md)第 1–7 条在独立库里操作，第 7 条专门复核这次的修复。再按[对照表](开发对照表.md)第 21 节的 14 个场景和第 22 节的 45 道规范题记录结果 |
| 2 | 验收同名联系人 | 先删条目再删联系人，新建同名联系人后撤销条目删除，确认预览和执行都跳过旧条目 |
| 3 | 待实测 | 新文案下的自然对话、跨 Agent 读写和主动率，见设计第 9 节第 3、4 项和对照表 V03。长期运行、磁盘耗尽和大库负载，见[测试矩阵](app/tests/测试与验收矩阵.md) X01–X06 |

## 文档地图

| 要做什么 | 看哪里 |
| --- | --- |
| 了解产品目标和路线 | [项目说明](../README.md) · [架构图](architecture.png)（[SVG 源文件](architecture.svg)） |
| 查需求依据 | [设计 v0.13](DESIGN.md)：[界面](DESIGN.md#L800) · [字段](DESIGN.md#L1697) · [程序校验](DESIGN.md#L1714) · [Agent 读写规范 v3.2](DESIGN.md#L1297)。为什么这样设计：[主要取舍](DESIGN.md#L1116) · [验证结果](DESIGN.md#L1195) · [后果和代价](DESIGN.md#L1245) |
| 按页面或编号对照实现和验收 | [开发对照表](开发对照表.md)。[第 20 节](开发对照表.md#20-设计决策)是 15 组已定结论，[第 23 节](开发对照表.md#23-发布与后续)跟踪[设计第 9 节](DESIGN.md#L1092)的 16 项后续事项，[第 24 节](开发对照表.md#24-原型索引)是 35 个原型画面 |
| 查自动化用例覆盖了什么 | [测试与验收矩阵](app/tests/测试与验收矩阵.md) |
| 在本机手动验收 | [macOS 验收步骤](app/tests/macos.md) |
| 看代码审查的原始记录 | [代码审查 2026-12-16](代码审查-2026-12-16.md) |

设计变更统一记录在 `DESIGN.md` 并更新版本说明，涉及项目定位时同步 README。[桥接程序](app/bridge/src/rules.rs)在构建时嵌入设计文档，运行时从附录 A 提取规范；[agent-review.mjs](app/tests/agent-review.mjs) 从对照表第 22 节读取 45 道规范题。改动这两处后要核对工具返回内容和题数。文档里的 `#L` 行号链接在设计、对照表或代码调整后要重新核对。

## 代码审查问题的修复

编号沿用[代码审查报告](代码审查-2026-12-16.md)，点击可查看原始复现步骤，报告里的代码行号对应修复前的版本。每项都先写成会失败的回归用例，确认它在修复前的代码上于对应断言处失败，修复后通过。

| 编号 | 对照 | 问题 | 修复后的行为 | 回归用例 |
| --- | --- | --- | --- | --- |
| P1 [1](代码审查-2026-12-16.md#L13) | D04、IO07、IO11 | 连续撤销后画像失去来源，整库无法导回 | 撤销完成后统一核对引用。要恢复的画像缺来源、要移除的场景仍被条目或阶段引用时，这个对象保持原样，预览列出原因和移除来源的那次改动。先撤销那次移除再恢复画像，整库导出能导回另一个空库 | [review01](app/src-tauri/tests/app.rs#L1854) |
| P1 [2](代码审查-2026-12-16.md#L21) | D04、M14 | 只撤销较早的修改，失效段落重新显示 | 段落恢复显示前，核对每条依据是否还是写段落时的内容。之后改过就继续隐藏、提示待重写；按顺序先撤销后一次再撤销前一次，段落照常恢复 | [review02](app/src-tauri/tests/app.rs#L1917) |
| P1 [6](代码审查-2026-12-16.md#L53) | PE09、D04 | 撤销创建联系人后，同名新人继承旧画像 | 名下还有在用条目时不移除联系人，预览列出这些条目，同名的人因此建不了。明确删掉旧联系人后，新建的同名联系人不带旧条目 | [review06](app/src-tauri/tests/app.rs#L2134) |
| P1 [3](代码审查-2026-12-16.md#L29) | T06、Z03 | 新印证未更新表态时间，旧对话覆盖新偏好 | 最新表态时间改由 App 按有效依据（来源、印证和你改的时间）计算，`supports` 与 `confirms` 结果一致，较早的旧对话挂进历史。删掉最新的印证后，回到剩下依据的时间 | [review03](app/src-tauri/tests/app.rs#L1978) |
| P1 [4](代码审查-2026-12-16.md#L37) | F02、M15 | 计划正文不变时，提交延期仍保留旧期限 | 正文、到期日、要紧日子、每年重复都相同才算完全重复，只加印证。带 `replaces` 的延期和改日期正常取代。正文相同而日期不同、又没写 `replaces` 时照常新增，候选标「年份或日期不同」交给 Agent 判断 | [review04](app/src-tauri/tests/app.rs#L2027) |
| P1 [5](代码审查-2026-12-16.md#L45) | M12、M14 | 总览可引用已改写的画像，写入过时内容 | 会话记下 Agent 读到的每条内容。`update_model` 引用的依据在读取后改过，这一操作拒收并提示重新读取；印证、读取次数等不改内容的变化和其他条目的修改不阻断 | [review05](app/src-tauri/tests/app.rs#L2101) |
| P2 [7](代码审查-2026-12-16.md#L63) | L08 | 整理时补写会取代工作单之外的条目 | 每个操作执行后，按实际改动的已有条目再核对工作单、取单后是否变过和改动上限，预览与提交一致。涉及单外条目时这一项拒收，原件保留 | [review07](app/src-tauri/tests/tidy.rs#L246) |
| P2 [8](代码审查-2026-12-16.md#L71) | UI12 | Agent 读取后，当前编辑框反复保存失败 | 编辑框只核对编辑对象本身，读取次数不算改动。只多了读取日志时直接按最新版本保存，窗口还没刷新也会自动重新核对一次；对象确实被改过才提示冲突，草稿保留 | [窗口用例](app/tests/desktop.test.tsx#L764) |
| P2 [9](代码审查-2026-12-16.md#L79) | D05 | 彻删提示误称所有备份最多保留 5 周 | 提示改为周备份留最近 5 份、生成新备份时才轮换，导回前备份不会自动删除。设计 4.7、7.4 和对照表 D05 的同类说法一并改正 | [review09](app/src-tauri/tests/app.rs#L2168) |
| P2 [10](代码审查-2026-12-16.md#L87) | D03、C.1 | `forget(text)` 按带中文标点的原文查找可能漏匹配 | 查找前对输入做同样的字符宽度统一，全角、半角命中相同编号，按文字只查找、不删除 | [review10](app/src-tauri/tests/app.rs#L2186) |
| P2 [11](代码审查-2026-12-16.md#L94) | ST05 | 指定阶段的日记在其他进行中阶段也出现 | 发生时间填的是阶段编号时只归入这个阶段，和 `search_timeline` 一致；跨期日期仍归入所有重叠的阶段 | [窗口用例](app/tests/desktop.test.tsx#L800) |

**行为变化与遗留**

- 撤销比以前严格。以前只检查条目的来源场景，现在还检查印证、反例、阶段来源、归纳依据和联系人归属。被跳过的对象在预览里列出，原因里带改动编号时可以点过去，先撤销那次改动再回来。
- 旧版本写入的库里，若有条目因第 3 项停在较早的表态时间，升级后第一次写入或跨日复核时会被改正，改动记录里能看到这次变化。
- 条目仍按名字保存。撤销恢复条目时，[核对联系人编号](app/src-tauri/src/history.rs#L487)在原操作前是否对应同一姓名或别名。无法确认时，预览和执行都跳过该条目并说明原因。恢复原联系人后可重试。此修复不会自动改写过去已误挂的条目。[回归测试](app/src-tauri/tests/app.rs#L2218)覆盖删除联系人和撤销创建联系人两条路径。
- 会话记下的读取版本只在这次连接内有效，重新连接后要先读取再更新心智模型，和原有「见过的编号」规则一致。

## 第二轮复查

2026-12-16 推送前通读了全部源码、测试和文档，重点看冗余、死代码和公开前的风险。

**已清理**

- 数据目录的解析在 App 入口和桥接程序里各写了一遍，两处必须一致，否则桥接会连到另一个库。现在只在[桥接库](app/bridge/src/lib.rs)里定义一次。
- 「最近一次改动某对象的记录」原有三份实现（撤销、跳过提示、整理工作单），合成 `history::last_change`。上一轮新写的 `live()` 和编辑模块里含义不同的同名函数容易混淆，改为 `model::in_use`，和重算表态时间共用。
- 前端去掉 5 个未使用的导入和变量。「场景是否为条目依据」的判断、错误文字的处理各收成一个函数。窗口测试里 5 处相同的「请求接入并批准」收成 `approve()`。
- 文档：交接里的长期验收描述改为指向测试矩阵 X01–X06，README 补上 `app/` 源码的位置和状态，4 张没被引用的截图在验证记录里补了链接。

**新增**　补上许可证文件：根目录的 [LICENSE](../LICENSE) 是 AGPL-3.0 官方全文，[LICENSE-APACHE](../LICENSE-APACHE) 是 Apache-2.0 全文，README 写明各自的适用范围，和设计第 1.1 节一致。

**随后修复（P3）**　彻底删除、整库导回，以及带后果的删除、撤销和保存，原来都在弹窗打开时记下库版本号。Agent 之后读一次，点确认就提示「记忆库已有变化」，彻底删除和导回两个弹窗还要关掉重开。现在确认时如果版本已变，会重新预览：后果和弹窗里列出的完全一样，就按最新版本执行；不一样就重新列出，请用户再确认。从编辑框发起的保存还会先核对编辑对象本身，被别处改过就提示冲突，不覆盖。整库导回仍绑定最初预览的那份文件，文件变了照样拒绝。只改了前端的[确认执行](app/src/Desktop.tsx)和两个弹窗的调用，后端没动，回归用例是[窗口测试](app/tests/desktop.test.tsx#L845)起的 4 项。

**发现但未修**　两个 Rust 集成测试文件各有一份接入客户端、写日记的辅助函数。它们分属两个测试程序，日记的判断语句也不同，合并可能影响排序相关的断言，保留。

**公开前检查**　待提交的文件里没有密钥。手机号、邮箱和路径都是测试样例或设计里的示例句，本机路径和会话编号此前的公开版本里就有。单个文件都小于 1 MB，总共约 20 MB。

## 验证记录

**MCP 轻量优化（2026-12-16）**　保留 10 个工具、全部参数和 v3.2 读写规则。以[开场说明](DESIGN.md#L1305)、[工具描述](app/bridge/src/schema.rs#L27)和[写入提示](app/src-tauri/src/agent/write.rs#L246)为准。

- [整批拒收和部分成功](app/src-tauri/tests/app.rs#L2264)按行提示，成功行不重发。无须更新只指本批，不清除已有待办。[只写授权和场景触发重写](app/src-tauri/tests/app.rs#L2308)分别验证了只写不提示推断、同时出现提取与更新任务时两者都能看到。
- 对比 14:41 和 16:38 的本地构建，握手与 `read_rules` 的 A.1 一致，工具清单除顶层说明外完全相同。临时库中读写 14 份、只写 4 份回执，排除本次提示文案、时间和会话 UUID 后，返回数据及记忆、待办、历史、读写日志一致。
- 用旧版 DSH 虚构样本离线回放。开场说明 776 → 671 字符，10 条描述共 683 → 603 字符。按 DSH 原格式计入参数后完整工具定义 8,868 → 8,788 字符。一段心智模型的开场回执 1,046 → 983 字符，新增一条偏好的三份写入回执共 1,130 → 1,060 字符。混合批次多一句提醒。字符数不代表实际 token、费用或时延。
- 上一版已在 DeepSeek Harness 临时库实测批准前拒读、批准后写入场景与画像、更新模型、新会话读回及撤权后拒绝读写。本次只验证新文案的协议与数据行为，未重新调用付费模型。`node tests/agent-review.mjs` 已核对 45 个唯一题号，尚未给真实模型作答评分。

| 2026-12-16 修复后 | 结果 |
| --- | --- |
| `npm run check` | Rust 85 项通过，其中 App 集成 68、整理 7、备份与本机通信 3、桥接和协议 7。窗口 41 项通过。常规回归共 126 项 |
| `node_modules/.bin/tsc --noEmit`、`cargo fmt --all -- --check` | 通过，没有格式差异 |
| `npm run package` | 16:38 生成调试包，51.54 MiB，包含此前的同名联系人撤销修复 |
| `npm run verify:bundle` | 常规套件跳过的 1 项单独通过，覆盖并发启动、单实例和批准前拒读。自动测试合计 127 项通过 |
| `python3 -B tests/clients.py` | Codex CLI 和 DeepSeek Harness 自带的 MCP 客户端在隔离环境各列出 10 个工具。WebKit 缓存目录写入受限，Codex 未创建临时 PATH 别名，均未影响工具发现 |

本机工具链没有安装 clippy，未做静态检查。代码审查时 `npm run check` 曾因沙箱禁止绑定临时 Unix 套接字而中止，本轮在沙箱内正常运行，遇到时在沙箱外重跑。客户端探测未要求模型回答、未批准访问个人记忆，不能证明真实客户端批准后的完整读写或模型主动调用。窗口测试以系统通信和文件选择为测试边界，连接 Rust 和临时 SQLite。截图使用隔离测试数据，在 Chrome 渲染同一份 React 界面，不含原生标题栏：[模型段落与依据](app/screenshots/model-evidence.png) · [跳回画像](app/screenshots/linked-portrait.png) · [接入统计](app/screenshots/agent-stats.png)（12-16），[画像](app/screenshots/portrait.png) · [身边的人](app/screenshots/people.png) · [人生阶段](app/screenshots/stages.png) · [900×620 窄窗](app/screenshots/compact.png)（12-15）。

**待用户验收**　重点是菜单栏真实操作、长列表定位、真实授权后的跨 Agent 读写、35 张原型对照和 45 道规范题。当前模型与变更记录使用全量内存快照，大库启动、检索与写入耗时要按测试矩阵 X02 实测后判断。正式验收时请记录对照表编号、操作、期望、实际结果和截图。

## 隔离验收与数据位置

独立验收库的启动、重开和桥接设置见 [macOS 验收步骤](app/tests/macos.md#L5)，测试导回和彻删只用虚构数据。调试包在 [app/target/debug/bundle/macos/](app/target/debug/bundle/macos/)，内含 `hummingbird-bridge`，未做发布签名或公证。

- 默认主库位于 `~/Library/Application Support/Hummingbird/memory.sqlite3`，接入说明在 `~/.hummingbird/README.md`。审查没有读取个人记忆库，也没有检查用户正在运行的实例。
- **备份和删除边界**　数据库、导出和备份均为明文。周备份保留最近 5 份，生成新备份时才删去最旧的一份；导回前生成的 `Hummingbird-restore-…` 备份不参与轮换，要手动删除。彻删画像后，独立来源日记可能保留相同原文，已有备份、导出文件和外部 Agent 已读取的内容也不会随之清除。

## 0.1.0 已实现范围

[开发对照表](开发对照表.md)第 01–13 节共 140 行，6 项已取消。其余 134 行的适用实现栏已填写。第三列维持此前的 8 个联调勾选，未代替用户签收。自动化结果只说明具体用例已通过，详细映射见[测试与验收矩阵](app/tests/测试与验收矩阵.md)。

| 模块 | 调试版已有功能 | 开发入口 |
| --- | --- | --- |
| 记录与画像 | 补齐阶段标题和开放时间区间、手改历史、跨页定位、返回阅读位置。中文原文保留标点，比较时统一字符宽度 | [窗口](app/src/Desktop.tsx)、[记录](app/src/records.tsx)、[列表](app/src/navigation.tsx)、[编辑与搜索](app/src-tauri/src/editor.rs) |
| 模型和历史 | 版本摘要、整节重写、延迟更新归属、恢复未整合进度、删除后隐藏失效段。撤销整批导入保留逐行结果，可再撤销 | [模型规则](app/src-tauri/src/agent/mental.rs)、[模型生成](app/src-tauri/src/projection.rs)、[撤销与彻删](app/src-tauri/src/history.rs) |
| 整理 | 新联系人回查旧场景，续页不再因上一页改动而丢行。检查过期工作单、存疑条目依据、重复日记合并与数字保留 | [整理实现](app/src-tauri/src/agent/tidy.rs)、[整理用例](app/src-tauri/tests/tidy.rs) |
| 授权与管理 | 只写降权与旧会话保护、查询进行态及失败清理、读到的版本和段数、开场读取与更新提示、尝试、成功分开统计 | [管理界面](app/src/management.tsx)、[存储与权限](app/src-tauri/src/store.rs)、[本机通信](app/src-tauri/src/ipc.rs) |
| 设置与迁移 | 简体中文偏好、导出实际路径提示、导回时复核预览内容、备份冲突保护、跨日刷新 | [设置](app/src/Settings.tsx)、[文件操作](app/src/Files.tsx)、[迁移](app/src-tauri/src/migration.rs)、[备份](app/src-tauri/src/backup.rs) |

自动检查更新采用现有公开仓库的 GitHub Releases。首启同意或在设置中打开后检查，保持开启时每 24 小时再查一次，仅提示新版本。关闭时不发请求。回归使用模拟的发布响应，未访问真实更新源。

## 给下一位开发者

- 代码和文档都在 GitHub 仓库的 `main` 分支，2026-12-16 起包含 `app/` 源码、原型、开发对照表和代码审查报告。构建产物和项目内工具链不入库（见 [app/.gitignore](app/.gitignore)），换机器按下面的步骤安装。还没有发布安装包，也没有改动真实客户端的配置。
- [设计 v0.13](DESIGN.md) 和附录 A v3.2 是需求依据，参照[原型](prototype/index.html)。本机有项目内的 Rust 工具链（`app/.local/`）和 Node 24。`npm run` 脚本会自动使用项目内工具链，直接调用 `cargo` 前要先设置 `CARGO_HOME`、`RUSTUP_HOME` 并把 `app/.local/cargo/bin` 加入 `PATH`，做法见 [desktop.sh](app/desktop.sh)。换机器要安装 macOS 开发工具、Rust、Node，并在 `app/` 执行 `npm ci`。
- 用户已确认 App 操作、窗口与菜单栏、MCP、导出导回与备份四个测试入口。遵守 TDD 的公开接口、独立预期及真实副作用检查。首版允许批量补测和集中实现，历史代码已补主要回归，无法据此断言每个分支均已覆盖。

从仓库根目录复跑常规检查：

```sh
cd memory-interface/app
npm run check
node_modules/.bin/tsc --noEmit
```

需要验证新构建和客户端工具发现时，在同一个 `app/` 目录继续执行。打包会更新同一路径的调试包，打包前先退出正在运行的调试版。

```sh
npm run package
npm run verify:bundle
python3 -B tests/clients.py
```

## 原型与评审

使用仓库内的[可点击原型](prototype/index.html)。[35 个画面索引](开发对照表.md#24-原型索引)集中维护截图、跳转地址和示例数据。用户要求不参考桌面上更早的 `~/Desktop/prototype/`。

截至设计交接，用户看过并确认的是 v0.10。第一轮评审原件在 `~/Desktop/Hummingbird 记忆产品原型评审｜发现的问题与改进建议.md`。后续调整及未采纳项见[设计取舍](DESIGN.md#L1116)，未定建议见[对照表中的范围说明](开发对照表.md#L593)。评审中的「这不准确」在后续版本对应删除。

### 演示限制

- 删除、批准、保存和撤销只关闭弹层，不修改数据。暂停读写可以切换。编辑时的「部分」下拉框不能操作。
- 搜索只按字面包含匹配。侧栏和菜单栏统计当天写入，App 按上次查看以来的写入计数。
- 导回的文件名、备份位置、接入页的开场读取次数和拒收数据均为固定示例。原型点击与布局结果见 [v0.13 验证记录](DESIGN.md#L1208)。

### 复现截图

2026-12-15 使用 Chrome 无头模式，设备缩放为 2。原型窗口 1120×750，输出 2240×1500，虚拟时间预算 1500 毫秒，隐藏滚动条。架构图窗口 1600×1064，输出 3200×2128。网址中的中文需要编码，图 35 的额外操作见画面索引。

当时用 Node 24 和 Chrome 调试接口验证页面，每个实例使用独立的 `--user-data-dir`，临时脚本未入库。更改示例数据后，按[设计第 10.2 节](DESIGN.md#L1195)复核规则，检查是否与附录 A 的示例句重复。

## 历史决定与资料

- 2026-12-13 的评审参考了四个项目。16 条建议中采纳 13 条、部分采纳 1 条，首版搁置 2 条。用户未采纳 O16「篇幅调低后只许变短」。v0.9 起采用三层记忆，早期方案见设计的版本说明。
- 2026-12-14 至 15 日的界面以用户提供的 macOS 备忘录截图为准。条带图放大最近 12 个月、采纳建议不计反例、来源减少但条目仍有效时保留模型段落，均有[设计依据](DESIGN.md#L1116)。当时关于同句再次提及用户时省略主语或使用「自己」的建议尚未写入规范。
- 重要设计决定由用户确认。调研建议先讨论，确认后再修改设计。此前委托 Claude 处理的 v0.7、v0.8 最后一轮及 v0.9 的 16 条建议仅限当轮。修改原型、实现应用、提交和推送各按用户授权执行。仓库于 2026-12-13 公开，用户当时同意保留原交接中的本机环境信息及提交作者邮箱。
- 参考仓库位于 `~/Desktop/记忆层竞品分析/`，只读、不运行。对照版本为 nanoMuse `e618897`、Hindsight `fe2a6ddba`、mem0 `50d6f443`、腾讯团队版 `feat/server_team` 的 `8dd01fe`。腾讯个人版查 `origin/main`，旧 OpenMemory 查 `ea2ee075^`。文件位置见[设计参考](DESIGN.md#L1904)。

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
