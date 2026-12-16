# Hummingbird

一个以个人记忆接口为核心的开源项目，包含记忆管理、电脑端个人 Agent 和手机端个人 Agent。个人记忆由用户持有。用户可以更换 Agent、模型或设备，继续使用自己积累下来的记忆。

[首次接入](memory-interface/MCP-首次接入.md) · [设计与读写规范](memory-interface/DESIGN.md) · [开发对照表](memory-interface/开发对照表.md) · [验收矩阵](memory-interface/app/tests/测试与验收矩阵.md) · [当前交接](memory-interface/HANDOFF.md)

## 项目缘起

阿拉斯泰尔·雷诺兹的《齐马蓝》里，记者凯莉·克莱身边有一只蜂鸟形的备忘录机器人 AM。它跟随她记录经历，回答她关于过去的问题，也会根据过去的选择给出建议。Meta Muse 和 Muse Charm 让持续记忆、任务执行和随身交互有了现实参照。Hummingbird 想独立实现其中一个能力：**不同 Agent 经授权后，可以读写同一份由用户掌控的记忆。**

从第一条被保存的记录起，用户的记忆库就是主副本。用户可以查看、纠正、删除和导出记录。换 Agent 时，可以直接授权新 Agent 接入现有记忆库。换设备或更换记忆库实现时，可以用开放格式迁移。

## 产品路线图

三款软件按顺序推进。先设计并完成可以独立使用的记忆接口，再基于它做电脑端。电脑端完成后，再做手机版。三款软件完善且硬件技术成熟、成本可控后，再做实体蜂鸟。

| 顺序 | 产品 | 目录 | 职责 |
| --- | --- | --- | --- |
| 1 | **记忆接口与管理机制** | `memory-interface/` | 核心产品，可独立使用。一款像备忘录、带个人终生时间线的本地 App，管理关于用户本人的记忆，统一处理读取、写入、修正、删除、迁移和访问授权。经授权的 Agent 可以接入同一份记忆。设计见 [`DESIGN.md`](memory-interface/DESIGN.md)，架构图见 [`architecture.png`](memory-interface/architecture.png)，原型见 [`prototype/`](memory-interface/prototype/)（能点击的 HTML 和 35 张截图）。macOS App 源码在 [`app/`](memory-interface/app/)，目前是 0.1.0 调试版，还没有发布安装包，进度和验收状态见 [`HANDOFF.md`](memory-interface/HANDOFF.md)。 |
| 2 | **个人 Agent 电脑端** | `desktop-agent/` | 适配记忆接口。在桌面上处理任务时读取用户的心智模型，把看到的反馈、决定和用户讲起的事写进记忆库。和第三方 Agent 走同一套公开接口，不开后门。 |
| 3 | **个人 Agent 手机端** | `mobile-agent/` | 以 Muse App 的随身个人 Agent 体验为参考。使用同一套记忆接口，在手机上补记经历、查询过去的记录。 |
| 4 | **蜂鸟机器人** | `hardware/` | 作为新的采集和交互端接入同一套记忆接口，继续使用用户在软件阶段积累的记忆。 |

三个产品共同验证《齐马蓝》式的「记忆芯片」体验。**热插拔指的是对用户的了解跟着用户走。** 换一个 Agent，它读的还是同一份心智模型：知道用户的情况和喜好，知道用户是什么样的人、遇事通常怎么做，也知道用户给 Agent 定的规矩，不用从头认识用户。项目做到一半换 Agent，靠项目自己的文件交接，不由记忆库负责。

## 把本机 Agent 接入蜂鸟

目前提供 macOS 调试版源码。[本地构建步骤](memory-interface/HANDOFF.md#给下一位开发者)和[首次接入说明](memory-interface/MCP-首次接入.md)适用于支持本机 stdio MCP 的客户端。

1. 打开蜂鸟，点「接入 Agent」。已有记忆时可以从侧栏「接入」页点插头按钮。
2. 点「拷贝接入指令」，粘贴到 Agent 对话中发送。客户端无法自行登记时，展开「手动配置」填写名称、传输方式和命令路径，参数留空。
3. 回到蜂鸟核对请求程序和路径，选择能读、能写的范围，再点「批准」。允许读取意味着记忆内容可能发送给该 Agent 使用的模型服务商。

## 接入互联网服务

长期希望打车、订餐、预约等互联网服务，能通过公开接口或服务平台成为个人 Agent 可调用的能力。记忆接口让 Agent 知道用户的偏好和习惯，服务接口让它在用户授权范围内把事情办成。服务账号和执行授权独立管理，Agent 只向服务传递完成当前任务所需的信息；从中看出的用户偏好和决定，照常写进记忆库。

以打车为例，用户在手机端说「帮我叫车去机场」。Agent 可以读取已保存的出行信息，确认这次的机场和上车点，再通过平台支持的方式推进：

- 平台开放报价时，可以展示车型、预估价格和等待时间。
- 平台提供预填跳转时，可以把上车点和目的地交给原 App，由用户完成下单和付款。
- 平台开放代下单且满足授权条件时，可以向用户确认订单信息，再提交并追踪平台返回的订单状态。只有平台确认后，才显示已叫到车或已下单。

按服务实际开放的能力逐步接入。等具体平台开放查询、跳转或代执行能力时，再接入对应服务。

## 记忆怎么工作

- **只存关于用户本人的记忆，分三层。**
  - 记录：时间线（Agent 写的关于你的日记）、人生阶段（一段段时期）、身边的人（像通讯录，只由用户建）。
  - 画像：从记录里提取的"关于你"，一条一句。用户在这里看、改。
  - 心智模型：画像整理出的一份固定篇幅的"关于你"，是 Agent 平时唯一读的一层。不够细时才往下查画像；时间线只在用户明说时查。
- **Agent 直接写，用户随时可以查看、修改、删除、撤销。** 写入不需要用户批准，也不设等用户处理的队列；每一次改动都留旧版、能撤销。每条记录带有时间和来源，不存原话。一次的表现不会被当成长期特点：同一种做法要在 3 个不同日子出现，才写进画像；用户自己说"我一般……"的立即生效。
- **App 不接模型。** 理解对话、提取画像、整理心智模型都由接入的 Agent 做；App 只做比较、校验、授权和留痕。
- **分别保存事实和推断。** “周三把交付日期改到下周二”是一条有来源的记录。“用户喜欢把交付排到周二”是 Agent 的推断。推断要能追溯到依据并允许用户纠正。用户明确表达的偏好优先。
- **记清谁提出建议、谁做了决定。** 用户自己选红酒、用户采纳 Agent 的推荐、Agent 代选红酒，是三条不同性质的记录。保留这个区别，才能看出 Agent 对结果的影响。
- **用户决定谁能读写。** 每个 Agent 第一次接入要用户批准，并分别授权能不能读、能不能写。第一版不分私密内容，以后再加。连接器密钥和执行权限独立管理。更换 Agent 时，由用户重新授予所需权限。

## 许可证

App 源码按 [AGPL-3.0](LICENSE) 授权。[`DESIGN.md`](memory-interface/DESIGN.md) 附录 A 的 Agent 读写规范和完整迁移的数据格式按 [Apache-2.0](LICENSE-APACHE) 授权，其他 Agent 和记忆库实现可以直接采用。

## 参考

- [《齐马蓝》英文原文](https://www.sfsfss.com/stories2/zima%20blue.pdf)
- [Meta Muse 的数据管理与导出](https://www.meta.com/help/superintelligence/2225571704857152/)
- [OpenMemory MCP](https://mem0.ai/blog/introducing-openmemory-mcp)（Mem0 已在 2026-07-29 把本地版 OpenMemory 从仓库删除，见 [mem0#6530](https://github.com/mem0ai/mem0/pull/6530)）
- [TencentDB Agent Memory](https://github.com/TencentCloud/TencentDB-Agent-Memory)、[mem0](https://github.com/mem0ai/mem0)、[Hindsight](https://github.com/hindsightai/hindsight)：记忆设计的主要参考
- [Letta Agent File](https://github.com/letta-ai/agent-file)
- [ApertoMemory 互操作格式草案](https://datatracker.ietf.org/doc/html/draft-ferro-apertomemory-02)
- [nanoMuse 开源项目](https://github.com/nano-muse/nanoMuse)
- [Uber 打车接口与跳转方式](https://developer.uber.com/docs/riders/ride-requests/introduction)
- [Uber 与 ChatGPT 的打车集成](https://help.uber.com/riders/article/chatgpt-integration-for-rides?nodeId=afa53c91-a8e0-4306-b18f-9f742bf24252)
