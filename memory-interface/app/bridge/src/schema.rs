use rmcp::model::Tool;
use serde_json::{Value, json};

fn text(usage: &str) -> Value {
    json!({"type":"string","description":usage})
}
fn choice(usage: &str, choices: &[&str]) -> Value {
    json!({"type":"string","enum":choices,"description":usage})
}
fn list(usage: &str) -> Value {
    json!({"type":"array","items":{"type":"string","minLength":1},"description":usage})
}
fn object(fields: Value, required: &[&str]) -> Value {
    json!({"type":"object", "properties":fields, "required":required, "additionalProperties":false})
}
fn rows(usage: &str, fields: Value, required: &[&str]) -> Value {
    json!({"type":"array","description":usage,"items":object(fields,required)})
}
fn tool(name: &'static str, usage: &'static str, fields: Value, required: &[&str]) -> Tool {
    let Value::Object(schema) = object(fields, required) else {
        unreachable!()
    };
    Tool::new(name, usage, schema)
}

pub fn definitions() -> Vec<Tool> {
    let basis = choice(
        "推断至少要有三个不同日子的依据",
        &["用户明说", "从反馈推断", "从行为推断"],
    );
    let part = choice(
        "用户本人的画像部分",
        &[
            "基本信息",
            "目标与计划",
            "偏好",
            "兴趣与专长",
            "习惯",
            "性格与思维方式",
            "处事方式",
            "价值观",
            "沟通方式",
            "对 Agent 的要求",
            "其他",
        ],
    );
    let person = text("身边的人名单中的名字或别名");
    let people = list("涉及的人，用名单里的名字");
    let batch = text("导入或补记时填本会话 import 给的批次编号");
    let alternatives = json!({"type":"array","items":{"type":"string"},"maxItems":3,"description":"最多三种其他说法，合并检索"});
    let date = text("要紧的日子，如 --03-08");
    let yearly = json!({"type":"boolean","description":"日期是否每年重复"});
    let expires = text("计划、承诺、临时状态的到期日期");
    let sources = list("至少一个本会话写入或收到的来源场景编号，只写权限限本会话自己写的");
    let evidence = list("本段依据的有效条目编号，不能自己推算数字");
    let body = text("一个话题一段，写清时间、程度和适用场合，不贴标签");
    let query = text("与当前任务直接相关的关键词");
    vec![
        tool(
            "recall",
            "会话开始时不带参数读一次心智模型。只有心智模型不够回答当前任务时才查画像，不要为了多了解用户而查。资料仅供参考，用户此刻的话优先。见 A.5。",
            json!({
                "query":query,"alternatives":alternatives,"part":part,"person":person,
                "include_history":{"type":"boolean","default":false,"description":"同时返回被当前条目取代的旧版及日期"}
            }),
            &[],
        ),
        tool(
            "record_scene",
            "第 1 步。用户当场明说、决定或表达偏好，以及任务结束时的反馈和结果，写成日记，不存原话、项目内容、网页、文件、助手想法或秘密。按回执提取长期条目。见 A.2。",
            json!({
                "session_title":text("本次会话的简短标题"),"batch":batch,
                "scenes":rows("按时间顺序记录，一件事一条",json!({
                    "scene":text("日记句，一到三句，主语写用户。理由仅写用户说过的"),
                    "judgment":text("仅限这一次能确定的，不能下长期结论"),
                    "kind":choice("改了再用算修改，原样用算采纳",&["否定","修改","采纳","决定","讲述","喜好","要求","其他"]),
                    "scope":choice("喜好、决定、否定、修改、采纳必填，默认这一次。用户明确说一贯如此才填一贯",&["这一次","一贯"]),
                    "basis":basis,
                    "decided_by":choice("决定必填，以谁先提出为准，后两种不算依据",&["用户自己定","采纳了 Agent 的建议","Agent 代定"]),
                    "occurred":text("发生日期或区间，保留年、月、日精度及开放端，如 2015-03..2015-06"),
                    "stated_at":text("实时不填，补记或旧对话填原表态日期"),
                    "people":people,
                    "portrait_refs":object(json!({"supports":list("印证的条目编号"),"contradicts":list("不符合的条目编号")}),&[]),
                    "replaces":text("改正记错的场景时填原场景编号")
                }),&["scene","judgment","kind","basis"])
            }),
            &["scenes"],
        ),
        tool(
            "remember",
            "第 2 步。一条只写一个人的一个方面，写自己填 part，写名单中的别人填 person。相同用 confirms，改变用 replaces。基本信息、目标与计划、对 Agent 的要求和别人的事只收明说。见 A.3。",
            json!({
                "batch":batch,
                "items":rows("长期信息，只有这一次的做法需在三个不同日子出现",json!({
                    "text":{"type":"string","maxLength":120,"description":"一行，建议六十字内。保留具体数字及限定词，印证时不填"},
                    "part":part,"person":person,"basis":basis,"scenes":sources,
                    "confirms":text("印证的画像编号，仅加依据，不写正文"),
                    "replaces":list("本会话见过、被改变或终结的画像编号"),
                    "alternatives":alternatives,"date":date,"yearly":yearly,"expires_at":expires,"people":people
                }),&["scenes"])
            }),
            &["items"],
        ),
        tool(
            "manage_stage",
            "新建、结束或修改持续几个月以上的时期。居住、就职、上学用阶段，出差和旅行不算。见 A.7。",
            json!({
                "action":choice("开始、结束、修改",&["start","end","update"]),"name":text("阶段名称，开始时必填"),
                "stage":text("结束或修改时填阶段编号"),"start":text("开始日期，按年、月或日"),
                "end":text("结束日期，按年、月或日"),"background":text("用户在做什么、角色和地点"),
                "scenes":sources,"batch":batch
            }),
            &["action", "scenes"],
        ),
        tool(
            "update_model",
            "第 3 步。按回执的变动或待重写提示，提交最小的段落更新。没变化交空操作。仅依据当前条目，不删未提及的细节。见 A.4。",
            json!({
                "section":choice("要更新的一节",&["总览","你的喜好","你是什么样的人","和你协作时"]),
                "ops":rows("逐项校验，失败的操作修正后再提交",json!({
                    "op":choice("追加、插入、改写、删除或重写一整节",&["append_block","insert_block","replace_block","remove_block","replace_section_blocks"]),
                    "block":text("目标段编号，插入时填前一段编号"),"text":body,"based_on":evidence,
                    "blocks":rows("整节替换时每段单独填写依据",json!({"text":body,"based_on":evidence}),&["text","based_on"])
                }),&["op"])
            }),
            &["section", "ops"],
        ),
        tool(
            "search_timeline",
            "仅用户明确要求查过去的经历时使用。至少一个条件，最多十个场景、三千字。每次查询有日志。见 A.6。",
            json!({
                "query":query,"alternatives":alternatives,"person":person,"stage":text("阶段编号或名称"),
                "from":text("起始日期"),"to":text("截止日期"),
                "limit":{"type":"integer","minimum":1,"maximum":10,"description":"最多返回的场景数"}
            }),
            &[],
        ),
        tool(
            "forget",
            "仅用户要求忘记时使用。text 先查不删，核对后再填 ids，只能忘记本会话见过的场景或条目。告知用户可以在 App 撤销。见 A.8。",
            json!({
                "text":text("要匹配的文字，和 ids 二选一"),"ids":list("已核对的条目或场景编号，和 text 二选一")
            }),
            &[],
        ),
        tool(
            "tidy",
            "仅用户说整理一下时使用。取工作单、预览、提交；拿不准就保留。禁止推测或混淆不同的人。最后用 update_model 重写四节。见 A.9。",
            json!({
                "action":choice("取工作单、预览或提交",&["get_sheet","preview","submit"]),
                "sheet":text("预览或提交时填本会话工作单编号"),"next":text("下一页标记"),
                "ops":rows("对工作单逐组处理",json!({
                    "op":choice("保留、合并、取代、终结、删除、补写、归纳",&["keep","merge","replace","end","delete","add","summarize"]),
                    "items":list("工作单中涉及的条目编号。改正一个场景或合并同日重复场景时，填场景编号"),"text":text("新内容，保留或删除时不填"),
                    "based_on":list("依据的场景或条目编号"),"part":part,"person":person,"basis":basis,
                    "date":date,"yearly":yearly,"expires_at":expires,"people":people
                }),&["op"])
            }),
            &["action"],
        ),
        tool(
            "import",
            "只在用户要求时开导入批次。后续写入携带批次编号。记忆列表用返回的来源场景逐行 remember，旧对话和补记先 record_scene 填原日期。见 A.12。",
            json!({
                "kind":choice("批次类型",&["记忆列表","旧对话","补记"]),"source":text("来源，如用户口述或某助手的记忆列表")
            }),
            &["kind", "source"],
        ),
        tool(
            "read_rules",
            "查阅读写规范 v3.2，省略参数获取目录。A.10 是回执，A.11 是虚构示例，示例不能当作记忆。",
            json!({
                "section":text("小节号，如 A.2")
            }),
            &[],
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_tools_are_documented_and_declared_once() {
        let tools = definitions();
        assert_eq!(
            tools.iter().map(|t| t.name.as_ref()).collect::<Vec<_>>(),
            hummingbird_bridge::TOOLS
        );
        for tool in tools {
            assert_eq!(tool.input_schema["type"], "object");
            for field in tool.input_schema["properties"]
                .as_object()
                .unwrap()
                .values()
            {
                assert!(field["description"].is_string());
            }
        }
    }
}
