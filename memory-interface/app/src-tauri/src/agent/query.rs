use super::*;
use crate::projection::SECTIONS;
use std::collections::BTreeMap;

fn model(s: &State, c: &mut Session, r: &mut Receipt) -> Value {
    let mut sections = vec![];
    let mut rewrite = 0;
    for name in [
        RULES,
        "近期到期",
        "总览",
        "你的情况",
        "身边的人",
        "你的喜好",
        "你是什么样的人",
        "和你协作时",
    ] {
        if SECTIONS.contains(&name) {
            let value = mental::section(s, name, c, r);
            rewrite += value["rewrite"].as_array().map_or(0, Vec::len);
            sections.push(value);
        } else {
            let lines: Vec<_> = s
                .model
                .get(name)
                .into_iter()
                .flatten()
                .map(|line| {
                    let mut ids = vec![];
                    for id in &line.ids {
                        if id.starts_with(['J', 'P']) {
                            r.read(id, &line.text);
                            ids.push(id);
                        }
                    }
                    json!({"text":line.text,"ids":ids})
                })
                .collect();
            sections.push(json!({"section":name,"lines":lines}));
        }
    }
    let mut totals = BTreeMap::new();
    for p in s
        .items
        .iter()
        .filter(|p| p.status == "当前" && !r.ids.contains(&p.id))
    {
        *totals
            .entry(if p.person.is_empty() {
                p.part.as_str()
            } else {
                "身边的人"
            })
            .or_insert(0) += 1;
    }
    json!({"sections":sections,"rewrite":rewrite,"other_counts":totals,
        "guidance":["心智模型不够时才用 recall 带查询，用户明说查过去才用 search_timeline。",
        "明说的事当场记，任务结束记反馈和结果。写场景后按回执提取，未整合或待重写的段用 update_model 处理。",
        "用户此刻的话优先，和你自带记忆冲突时以 Hummingbird 为准。不要替用户做决定。"]})
}

fn history<'a>(s: &'a State, p: &Item) -> Vec<&'a Item> {
    let mut stack = p.replaces.clone();
    let mut seen = HashSet::new();
    let mut result = vec![];
    while let Some(id) = stack.pop() {
        if !seen.insert(id.clone()) {
            continue;
        }
        if let Some(old) = s.items.iter().find(|x| x.id == id && x.status == "已取代") {
            stack.extend(old.replaces.iter().cloned());
            result.push(old)
        }
    }
    result
}
fn contact_text(p: &Person) -> String {
    format!("{} {} {}", p.name, p.aliases.join(" "), p.relation)
}
fn names(s: &State, names: &[String]) -> String {
    names
        .iter()
        .map(|n| contact(s, n).map_or_else(|| n.clone(), contact_text))
        .collect::<Vec<_>>()
        .join(" ")
}

fn filters(a: &Value) -> Result<(String, Vec<String>, Vec<String>), String> {
    let query = field(a, "query");
    let alts = alternatives(a)?;
    let mut queries = alts.clone();
    if !query.is_empty() {
        queries.push(query.clone())
    }
    Ok((query, alts, queries))
}

pub(super) fn recall(s: &mut State, c: &mut Session, a: &Value) -> Response {
    let (query, alts, queries) = filters(a)?;
    let mut receipt = Receipt::default();
    let part = field(a, "part");
    let person = field(a, "person");
    if queries.is_empty() && part.is_empty() && person.is_empty() {
        let result = model(s, c, &mut receipt);
        receipt.log(s, c, "recall", "", &[]);
        return Ok(result);
    }
    if !part.is_empty()
        && !PARTS.contains(&part.as_str())
        && !matches!(part.as_str(), "人生阶段" | "身边的人")
    {
        return Err("画像部分无效".into());
    }
    let person_filter = if person.is_empty() {
        None
    } else {
        Some(contact(s, &person).ok_or("找不到此联系人")?)
    };
    let mut docs = vec![];
    let today = chrono::Local::now().date_naive();
    for p in s.items.iter().rev().filter(|p| p.status == "当前") {
        if !part.is_empty() && p.part != part && !(part == "身边的人" && !p.person.is_empty()) {
            continue;
        }
        let owner = contact(s, &p.person);
        if person_filter
            .is_some_and(|f| owner != Some(f) && !p.people.iter().any(|n| contact(s, n) == Some(f)))
        {
            continue;
        }
        let old = history(s, p);
        let text = format!(
            "{} {} {} {} {} {}",
            p.part,
            p.text,
            p.date,
            owner.map(contact_text).unwrap_or_default(),
            names(s, &p.people),
            old.iter()
                .map(|x| x.text.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        );
        let mut value = json!({"id":p.id,"text":p.text,"basis":p.basis,"stated_at":p.stated_at});
        if p.person.is_empty() {
            value["part"] = json!(p.part)
        } else {
            value["person"] = json!(p.person);
            value["date"] = json!(p.date);
            value["yearly"] = json!(p.yearly)
        }
        if a["include_history"] == true {
            value["history"] = json!(old
                .iter()
                .map(|x| json!({"id":x.id,"text":x.text,"stated_at":x.stated_at}))
                .collect::<Vec<_>>())
        }
        let evidence = s
            .scenes
            .iter()
            .filter(|sc| usable(sc) && (p.scenes.contains(&sc.id) || p.confirms.contains(&sc.id)))
            .count();
        if p.basis != DIRECT {
            value["evidence_count"] = json!(evidence)
        }
        let age = dates::span(day(&p.stated_at))
            .ok()
            .map(|(_, end)| (today - end).num_days().max(0) as f64);
        let mut doc = Document::new(value, text);
        doc.priority = (p.pinned, p.basis == DIRECT);
        doc.boost +=
            age.map_or(0., |days| 0.1 / (1. + days / 180.)) + evidence.min(10) as f64 * 0.005;
        docs.push(doc);
    }
    if (part.is_empty() || part == "人生阶段") && person_filter.is_none() {
        for j in s
            .stages
            .iter()
            .filter(|j| matches!(j.status.as_str(), "当前" | "已结束"))
        {
            let text = format!("{} {} {} {}", j.name, j.start, j.end, j.background);
            let mut d = Document::new(
                json!({"id":j.id,"text":text,"part":"人生阶段","status":j.status}),
                text,
            );
            d.priority = (false, true);
            docs.push(d)
        }
    }
    if part.is_empty() || part == "身边的人" {
        for p in s
            .people
            .iter()
            .filter(|p| p.status == "当前" && person_filter.is_none_or(|f| f == *p))
        {
            let text = contact_text(p);
            let mut d = Document::new(
                json!({"person":p.name,"aliases":p.aliases,"relation":p.relation}),
                text,
            );
            d.priority = (false, true);
            docs.push(d)
        }
    }
    let rows = rank(docs, &queries, 20, false);
    for row in &rows {
        if let Some(id) = row["id"].as_str() {
            receipt.read(id, &field(row, "text"))
        }
        for old in row["history"].as_array().into_iter().flatten() {
            receipt.read(&field(old, "id"), &field(old, "text"))
        }
    }
    let filter = [query, part, person]
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    receipt.log(s, c, "recall", &filter, &alts);
    Ok(json!({"items":rows}))
}

pub(super) fn timeline(s: &mut State, c: &mut Session, a: &Value) -> Response {
    let (query, alts, queries) = filters(a)?;
    let person = field(a, "person");
    let stage = field(a, "stage");
    let from = field(a, "from");
    let to = field(a, "to");
    if queries.is_empty() && [&person, &stage, &from, &to].iter().all(|p| p.is_empty()) {
        return Err("请至少填写一个查询条件".into());
    }
    let limit = if a.get("limit").is_some() {
        a["limit"]
            .as_u64()
            .filter(|n| (1..=10).contains(n))
            .ok_or("limit 应为 1 至 10")?
    } else {
        10
    };
    let person_filter = if person.is_empty() {
        None
    } else {
        Some(contact(s, &person).ok_or("找不到该联系人")?)
    };
    let period = dates::range(&from, &to)?;
    let mut docs = vec![];
    let stages = s
        .stages
        .iter()
        .filter(|j| matches!(j.status.as_str(), "当前" | "已结束"))
        .map(|j| Ok((j, dates::range(&j.start, &j.end)?)))
        .collect::<Result<Vec<_>, String>>()?;
    for sc in s.scenes.iter().rev().filter(|sc| sc.status == "有效") {
        if let Some(p) = person_filter {
            if !sc.people.iter().any(|name| contact(s, name) == Some(p)) {
                continue;
            }
        }
        let during = if sc.occurred.starts_with('J') {
            stages
                .iter()
                .find(|(j, _)| j.id == sc.occurred)
                .map(|(_, d)| *d)
        } else if !sc.occurred.is_empty() {
            Some(dates::occurrence(&sc.occurred)?)
        } else if !sc.stated_at.is_empty() {
            Some(dates::span(day(&sc.stated_at))?)
        } else {
            None
        };
        if !from.is_empty() || !to.is_empty() {
            if during.is_none_or(|d| d.1 < period.0 || d.0 > period.1) {
                continue;
            }
        }
        let member: Vec<_> = stages
            .iter()
            .filter(|(j, d)| {
                if sc.occurred.starts_with('J') {
                    j.id == sc.occurred
                } else {
                    during.is_some_and(|sc| sc.0 <= d.1 && sc.1 >= d.0)
                }
            })
            .map(|(j, _)| *j)
            .collect();
        if !stage.is_empty() && !member.iter().any(|j| j.id == stage || j.name == stage) {
            continue;
        }
        let text = format!("{} {} {}", sc.scene, sc.judgment, names(s, &sc.people));
        let links: Vec<_> = member
            .iter()
            .map(|j| json!({"id":j.id,"name":j.name}))
            .collect();
        docs.push(Document::new(json!({"id":sc.id,"occurred":if sc.occurred.is_empty(){day(&sc.stated_at)}else{&sc.occurred},
            "scene":sc.scene,"judgment":sc.judgment,"stages":links}),text));
    }
    let mut n = 2;
    let mut receipt = Receipt::default();
    let mut result = vec![];
    for row in rank(docs, &queries, limit as usize, false) {
        n += row.to_string().chars().count() + 1;
        if n > 3000 {
            break;
        }
        receipt.read(&field(&row, "id"), &field(&row, "scene"));
        for j in row["stages"].as_array().into_iter().flatten() {
            receipt.read(&field(j, "id"), "")
        }
        result.push(row)
    }
    let filter = [query, person, stage, from, to]
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    receipt.log(s, c, "search_timeline", &filter, &alts);
    Ok(json!({"scenes":result}))
}

pub(super) fn forget(s: &mut State, c: &mut Session, a: &Value) -> Response {
    let text = field(a, "text");
    let ids = list(a, "ids")?;
    if ids.is_empty() == text.is_empty() {
        return Err("ids、text 二选一".into());
    }
    if !text.is_empty() {
        let needle = normalize(&text);
        let mut receipt = Receipt::default();
        let mut rows = vec![];
        for (id, body) in s
            .items
            .iter()
            .filter(|p| p.status == "当前")
            .map(|p| (&p.id, &p.text))
            .chain(
                s.scenes
                    .iter()
                    .filter(|sc| sc.status == "有效")
                    .map(|sc| (&sc.id, &sc.scene)),
            )
        {
            if normalize(body).contains(&needle) {
                receipt.read(id, body);
                rows.push(json!({"id":id,"text":body}))
            }
        }
        receipt.log(s, c, "回执", &text, &[]);
        return Ok(
            json!({"matches":rows,"forgotten":[],"next":"未删除内容。请核对后再用 ids 忘记指定编号。"}),
        );
    }
    let mut result = vec![];
    for id in &ids {
        if id.starts_with('P') {
            reference(c, id, "P")?;
            let p = s
                .items
                .iter()
                .find(|p| {
                    p.id == *id && !matches!(p.status.as_str(), "已删除" | "已忘记" | "已彻底删除")
                })
                .ok_or("条目不存在或已被删除")?;
            result.push(json!({"id":id,"text":p.text}));
        } else {
            let src = origins(&s.scenes, c, std::slice::from_ref(id))?;
            result.push(json!({"id":id,"text":src[0].scene}));
        }
    }
    for p in &mut s.items {
        if ids.contains(&p.id) {
            p.status = "已忘记".into();
            p.updated_at = now()
        }
    }
    for sc in &mut s.scenes {
        if ids.contains(&sc.id) {
            sc.status = "已忘记".into()
        }
    }
    let mut r = Receipt::default();
    for id in &ids {
        r.read(id, "")
    }
    r.log(s, c, "回执", "forget", &[]);
    Ok(json!({"forgotten":result,"next":"请告诉用户可以在 App 里撤销。"}))
}
