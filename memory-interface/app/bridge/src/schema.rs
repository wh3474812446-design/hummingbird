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
            "新会话有读权限时传 {} 读一次心智模型。当前任务需要更多细节才带条件查画像。用户当前表态优先。A.5",
            json!({
                "query":query,"alternatives":alternatives,"part":part,"person":person,
                "include_history":{"type":"boolean","default":false,"description":"同时返回被当前条目取代的旧版及日期"}
            }),
            &[],
        ),
        tool(
            "record_scene",
            "当场记录用户事实、决定、偏好和长期要求，任务结束记反馈与结果。不存原话、项目内容、网页、文件、助手想法、秘密或用户说“别记”的内容。A.2",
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
            "凭场景写画像，每条只写一人的一个方面。用户填 part，联系人填 person。印证用 confirms，变更用 replaces。基本信息、目标与计划、对 Agent 的要求及他人信息只收明说。A.3",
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
            "先记场景。持续数月的居住、就职、上学只记为阶段，出差旅行除外。A.7",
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
            "按回执逐节更新心智模型，仅用当前依据，保留未提及细节。空 ops 会推进进度，仅确认待办无需改动时用。A.4",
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
            "仅用户明说查过去时用。至少一个筛选条件，limit 不算。最多 10 条、3000 字，查询留痕。A.6",
            json!({
                "query":query,"alternatives":alternatives,"person":person,"stage":text("阶段编号或名称"),
                "from":text("起始日期"),"to":text("截止日期"),
                "limit":{"type":"integer","minimum":1,"maximum":10,"description":"最多返回的场景数"}
            }),
            &[],
        ),
        tool(
            "forget",
            "仅用户要求忘记时用。text 只查，核对后用 ids 忘记本会话见过的条目或场景。告知可在 App 撤销。A.8",
            json!({
                "text":text("要匹配的文字，和 ids 二选一"),"ids":list("已核对的条目或场景编号，和 text 二选一")
            }),
            &[],
        ),
        tool(
            "tidy",
            "仅应用户要求整理。取工作单、预览、提交，最后用 update_model 重写四节。不猜测、不混淆人物，存疑保留。A.9",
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
            "仅应用户要求导入。记忆列表用返回的场景编号逐条 remember，旧对话或补记先 record_scene 填原日期。后续写入有 batch 参数就填批号。A.12",
            json!({
                "kind":choice("批次类型",&["记忆列表","旧对话","补记"]),"source":text("来源，如用户口述或某助手的记忆列表")
            }),
            &["kind", "source"],
        ),
        tool(
            "read_rules",
            "查规范 v3.2。省略 section 看目录。A.10 讲回执，A.11 示例勿写入。",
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
