//! 增量合成只对当前授权会话发出的节版本生效。单个操作先完整校验再落地。
use super::*;
use crate::projection::SECTIONS;

fn limits(name: &str) -> (&'static str, usize) {
    match name {
        "总览" => ("用户是谁、现在在做什么、做事最突出的特点是什么？", 150),
        "你的喜好" => (
            "用户喜欢和不喜欢什么、在做什么、会什么、有哪些固定的做法？",
            400,
        ),
        "你是什么样的人" => (
            "用户遇到选择、问题、分歧和压力时通常怎么做，看重什么、不能接受什么？",
            300,
        ),
        "和你协作时" => (
            "Agent 和用户协作时，怎么沟通、怎么交付，用户更容易接受？",
            200,
        ),
        _ => unreachable!(),
    }
}

fn marker(s: &State, name: &str) -> u64 {
    s.markers.get(name).copied().unwrap_or_default()
}

pub(super) fn section(s: &State, name: &str, c: &mut Session, receipt: &mut Receipt) -> Value {
    let (question, limit) = limits(name);
    let mut blocks = vec![];
    let mut hidden = vec![];
    for b in s.blocks.iter().filter(|b| b.section == name) {
        match b.status.as_str() {
            "显示" => {
                receipt.read(&b.id, &b.text);
                for id in &b.based_on {
                    receipt.read(id, "");
                }
                blocks.push(json!({"block":b.id,"text":b.text,"based_on":b.based_on}));
            }
            "已隐掉待重写" => {
                receipt.read(&b.id, "");
                let remaining: Vec<_> = s
                    .items
                    .iter()
                    .filter(|p| p.status == "当前" && b.based_on.contains(&p.id))
                    .map(|p| {
                        receipt.read(&p.id, &p.text);
                        json!({"id":p.id,"text":p.text})
                    })
                    .collect();
                hidden.push(json!({"block":b.id,"remaining":remaining}));
            }
            _ => {}
        }
    }
    let pending = s.pending.get(name).map(Vec::as_slice).unwrap_or_default();
    let mut changes = vec![];
    for id in pending.iter().take(10) {
        let p = s.items.iter().find(|p| p.id == *id);
        if let Some(p) = p.filter(|p| p.status == "当前") {
            receipt.read(id, &p.text);
            let mut entry = json!({"id":id,"text":p.text,"basis":p.basis,"date":p.stated_at});
            if let Some(old) = s.changes.iter().rev().flat_map(|ch| &ch.diffs).find(|d| {
                d.id == *id
                    && d.before["status"] == "当前"
                    && d.after["status"] == "当前"
                    && d.after["text"] == p.text
                    && d.before["text"] != d.after["text"]
            }) {
                entry["before"] = old.before["text"].clone();
            }
            changes.push(entry);
        } else {
            // 原文绝不随过期、删除或忘记的依据返回。
            receipt.read(id, "");
            changes.push(json!({"id":id,"status":"已失效"}));
        }
    }
    c.markers.insert(name.into(), marker(s, name));
    json!({"section":name,"question":question,"limit":limit,"blocks":blocks,"rewrite":hidden,
        "pending":pending.len(),"changes":changes})
}

pub(super) fn changed(
    s: &State,
    previous: &State,
    c: &mut Session,
    receipt: &mut Receipt,
) -> Vec<Value> {
    SECTIONS
        .iter()
        .filter(|name| marker(s, name) != marker(previous, name))
        .map(|name| section(s, name, c, receipt))
        .collect()
}

fn read_as_is(c: &Session, p: &Item) -> Result<(), String> {
    if c.versions.get(&p.id) != Some(&crate::projection::version(p)) {
        return Err(format!(
            "依据 {} 在你读取之后已改动，请重新读取后再交",
            p.id
        ));
    }
    Ok(())
}

fn validate_block(s: &State, c: &Session, name: &str, v: &Value) -> Result<Block, String> {
    let text = required(v, "text", limits(name).1)?;
    let based_on = list(v, "based_on")?;
    if based_on.is_empty() {
        return Err("每一段至少要挂一个当前条目".into());
    }
    let mut numbers = BTreeSet::new();
    let mut inferred = false;
    let mut other = false;
    for id in &based_on {
        let p = current(s, c, id)?;
        read_as_is(c, p)?;
        numbers.extend(
            rules::numbers(&normalize(&p.text))
                .into_iter()
                .map(String::from),
        );
        inferred |= p.basis != DIRECT;
        other |= !p.person.is_empty() || !p.people.is_empty();
    }
    agent_text(&text, other, false, &s.settings.blocked)?;
    portrait(&text)?;
    if inferred {
        sensitive(&text, &s.settings.sensitive)?
    }
    if !rules::numbers(&normalize(&text))
        .iter()
        .all(|n| numbers.contains(*n))
    {
        return Err("段落中的数字在依据里找不到，请勿自行计算".into());
    }
    Ok(Block {
        text,
        based_on,
        status: "显示".into(),
        section: name.into(),
        agent: c.agent.clone(),
        spec: SPEC.into(),
        updated_at: now(),
        ..Block::default()
    })
}

fn execute(s: &mut State, c: &Session, name: &str, v: &Value) -> Response {
    let op = choice(
        v,
        "op",
        &[
            "append_block",
            "insert_block",
            "replace_block",
            "remove_block",
            "replace_section_blocks",
        ],
    )?;
    let id = field(v, "block");
    let target = if matches!(
        op.as_str(),
        "insert_block" | "replace_block" | "remove_block"
    ) {
        reference(c, &id, "B")?;
        Some(
            s.blocks
                .iter()
                .position(|b| b.id == id && b.section == name && b.status != "已删除")
                .ok_or("找不到这节里的目标段落")?,
        )
    } else {
        if !id.is_empty() {
            return Err("追加和整节替换不填 block".into());
        }
        None
    };
    let mut incoming = match op.as_str() {
        "replace_section_blocks" => {
            if v.get("text").is_some() || v.get("based_on").is_some() {
                return Err("整节替换请在 blocks 里为每段单独填写依据".into());
            }
            let parts = v["blocks"].as_array().ok_or("整节替换缺少 blocks")?;
            if parts.is_empty()
                && s.blocks
                    .iter()
                    .any(|b| b.section == name && b.status == "显示")
            {
                return Err("整节替换不能借空列表删除有效段，请逐段提交".into());
            }
            parts
                .iter()
                .map(|b| validate_block(s, c, name, b))
                .collect::<Result<Vec<_>, _>>()?
        }
        "remove_block" => {
            let old = &s.blocks[target.ok_or("缺少目标段")?];
            let refs = list(v, "based_on")?;
            if refs.is_empty()
                && (old.status != "已隐掉待重写"
                    || old
                        .based_on
                        .iter()
                        .any(|k| s.items.iter().any(|p| p.id == *k && p.status == "当前")))
            {
                return Err("只有依据全部失效的待重写段才可不填依据".into());
            }
            for rid in &refs {
                read_as_is(c, current(s, c, rid)?)?;
            }
            vec![]
        }
        _ => vec![validate_block(s, c, name, v)?],
    };
    let retained = s.blocks.iter().filter(|b| {
        b.section == name
            && b.status == "显示"
            && op != "replace_section_blocks"
            && !(matches!(op.as_str(), "replace_block" | "remove_block") && b.id == id)
    });
    let len = retained
        .chain(&incoming)
        .map(|b| b.text.chars().count())
        .sum::<usize>();
    if len > limits(name).1 {
        return Err(format!(
            "更新后 {len} 字，超过 {} 字，请精简",
            limits(name).1
        ));
    }
    let mut ids = vec![];
    for b in &mut incoming {
        b.id = if op == "replace_block" {
            id.clone()
        } else {
            s.id("B")
        };
        ids.push(b.id.clone());
    }
    if op == "replace_section_blocks" || op == "remove_block" {
        for b in s.blocks.iter_mut().filter(|b| {
            b.section == name
                && b.status != "已删除"
                && (op == "replace_section_blocks" || b.id == id)
        }) {
            b.status = "已删除".into();
            b.agent = c.agent.clone();
            b.updated_at = now();
        }
    }
    match (op.as_str(), target) {
        ("replace_block", Some(i)) => s.blocks[i] = incoming.remove(0),
        ("insert_block", Some(i)) => s.blocks.insert(i + 1, incoming.remove(0)),
        _ => s.blocks.extend(incoming),
    }
    Ok(
        json!({"op":op,"status":"成功","blocks":ids,"based_on":if op=="replace_section_blocks"{
        json!(v["blocks"].as_array().into_iter().flatten().map(|b|&b["based_on"]).collect::<Vec<_>>())
    }else{v["based_on"].clone()}}),
    )
}

pub(super) fn apply(s: &mut State, c: &mut Session, a: &Value) -> Response {
    let name = choice(a, "section", &SECTIONS)?;
    let ops = a["ops"]
        .as_array()
        .ok_or("请提供 ops 数组，无变动时传空数组")?;
    let version = marker(s, &name);
    if c.markers.get(&name) != Some(&version) {
        let mut receipt = Receipt::default();
        let current = section(s, &name, c, &mut receipt);
        receipt.log(s, c, "回执", "update_model", &[]);
        return Ok(
            json!({"status":"拒收","reason":"本会话未读取这一节，或版本已变。这次没有生效，请按新版重交。","current":current}),
        );
    }
    let mut results = vec![];
    let mut accepted = 0;
    for (ix, v) in ops.iter().enumerate() {
        let mut row = match execute(s, c, &name, v) {
            Ok(r) => {
                accepted += 1;
                r
            }
            Err(reason) => json!({"status":"拒收","reason":reason}),
        };
        row["line"] = json!(ix + 1);
        results.push(row);
    }
    let advanced = accepted > 0 || ops.is_empty();
    if advanced {
        if let Some(p) = s.pending.get_mut(&name) {
            p.drain(..p.len().min(10));
        }
        s.markers.insert(name.clone(), version + 1);
        c.markers.insert(name.clone(), version + 1);
        for r in &results {
            for id in r["blocks"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                c.seen.insert(id.into());
            }
        }
    }
    let mut response = json!({"section":name,"results":results,"accepted":accepted,"rejected":ops.len()-accepted,"advanced":advanced});
    if advanced && s.pending.get(&name).is_some_and(|v| !v.is_empty()) {
        let mut r = Receipt::default();
        response["next"] = section(s, &name, c, &mut r);
        r.log(s, c, "回执", "update_model", &[]);
    }
    Ok(response)
}
