use super::*;
use crate::history;

// Bind the sheet to the last recorded change of each issued object, not to
// read counts or unrelated writes in the same library.
fn latest_change<'a>(s: &'a State, id: &str) -> &'a str {
    s.changes
        .iter()
        .rev()
        .find(|change| change.diffs.iter().any(|d| d.id == id))
        .map_or("", |change| change.id.as_str())
}

// Existing items whose content or status an operation actually changed.
fn touched(before: &State, after: &State) -> Vec<String> {
    let now: std::collections::HashMap<_, _> =
        after.items.iter().map(|p| (p.id.as_str(), p)).collect();
    before
        .items
        .iter()
        .filter(|old| {
            now.get(old.id.as_str())
                .is_none_or(|new| crate::projection::relevant_change(old, new))
        })
        .map(|p| p.id.clone())
        .collect()
}

fn reviewable<'a>(s: &'a State, c: &Session, id: &str) -> Result<&'a Item, String> {
    reference(c, id, "P")?;
    s.items
        .iter()
        .find(|p| p.id == id && matches!(p.status.as_str(), "当前" | "存疑" | "已过期"))
        .ok_or("条目已失效".into())
}

fn sheet(s: &mut State, ctx: &mut Session, request: &Value) -> Response {
    let cursor = field(request, "next");
    let all = !cursor.is_empty()
        && (ctx.sheet["all_current"] == cursor || ctx.sheet["listing_all"] == true);
    if !cursor.is_empty() && ctx.sheet["next"] != cursor && ctx.sheet["all_current"] != cursor {
        return Err("分页标记不属于本次工作单".into());
    }
    let first_page = cursor.is_empty() || ctx.sheet["all_current"] == cursor;
    let mut rows = vec![];
    let mut receipt = Receipt::default();
    if all {
        for p in s.items.iter().filter(|x| x.status == "当前") {
            rows.push(json!({"id":p.id,"text":p.text,"part":p.part,"person":p.person,"basis":p.basis,"date":p.stated_at}));
        }
    } else {
        for x in s.scenes.iter().filter(|x| x.status == "有效") {
            let new_people: BTreeSet<_> = x
                .people
                .iter()
                .filter_map(|name| contact(s, name))
                .filter(|person| before(&x.created_at, &person.created_at))
                .filter(|person| {
                    !s.items
                        .iter()
                        .any(|item| item.person == person.name && item.scenes.contains(&x.id))
                })
                .map(|person| &person.name)
                .collect();
            if new_people.is_empty() && extracted(s, &x.id) {
                continue;
            }
            let reason = if new_people.is_empty() {
                "未提取"
            } else {
                "新联系人旧场景"
            };
            rows.push(json!({"id":x.id,"scene":x.scene,"date":x.stated_at,"new_people":new_people,"reason":reason}));
        }
        let cutoff = (chrono::Local::now().date_naive() - chrono::Days::new(180)).to_string();
        let words: Vec<_> = s
            .items
            .iter()
            .filter(|x| x.status == "当前")
            .map(|p| (p, tokens(&p.text)))
            .collect();
        for p in s
            .items
            .iter()
            .filter(|p| matches!(p.status.as_str(), "当前" | "已过期" | "存疑"))
        {
            let mut reasons = vec![];
            if p.status != "当前" {
                reasons.push(p.status.as_str())
            }
            if p.changed {
                reasons.push("依据有变")
            }
            if p.text.chars().count() > 60 {
                reasons.push("超过 60 字")
            }
            if !p.batch.is_empty()
                && !p.stated_at.is_empty()
                && day(&p.stated_at) < day(&p.created_at)
            {
                reasons.push("补记旧事")
            }
            if !p.stated_at.is_empty() && day(&p.stated_at) < cutoff.as_str() {
                reasons.push("按时间可能过时")
            }
            if day(&p.created_at) < cutoff.as_str()
                && !s
                    .reads
                    .iter()
                    .any(|r| r.at >= cutoff && r.ids.contains(&p.id))
            {
                reasons.push("久未读取")
            }
            let terms = tokens(&p.text);
            let similar: Vec<_> = words
                .iter()
                .filter(|(q, t)| {
                    q.id != p.id
                        && q.person == p.person
                        && q.part == p.part
                        && !t.is_disjoint(&terms)
                })
                .take(3)
                .map(|(q, _)| q.id.clone())
                .collect();
            if !similar.is_empty() {
                reasons.push("疑似重复或冲突")
            }
            if reasons.is_empty() {
                continue;
            }
            let blocks: Vec<_> = s
                .blocks
                .iter()
                .filter(|b| b.status == "显示" && b.based_on.contains(&p.id))
                .map(|b| json!({"id":b.id,"text":b.text}))
                .collect();
            let evidence:Vec<_>=s.scenes.iter().filter(|sc|sc.status=="有效"&&
                (p.scenes.contains(&sc.id)||p.confirms.contains(&sc.id)||p.contradicts.contains(&sc.id)))
                .map(|sc|json!({"id":sc.id,"date":sc.stated_at,"scene":sc.scene,"counterexample":p.contradicts.contains(&sc.id),"eligible":usable(sc)})).collect();
            rows.push(json!({"id":p.id,"text":p.text,"similar":similar,"date":p.stated_at,"reasons":reasons,"blocks":blocks,
                "evidence":evidence,"status":p.status,"part":p.part,"person":p.person,"user_edited":!p.user_at.is_empty()}));
        }
    }
    if cursor.is_empty() {
        ctx.sheet = json!({"id":uuid::Uuid::new_v4().to_string(),"limit":(s.items.iter().filter(|p|p.status=="当前").count()/5).max(4),"used":[]});
    }
    // Keep only the IDs waiting to be shown. Always read content from the current library.
    // Previous edits may remove rows, so an offset into a recomputed list would lose items.
    let mut skipped = vec![];
    if !first_page {
        let mut by_id: std::collections::HashMap<_, _> =
            rows.into_iter().map(|v| (field(&v, "id"), v)).collect();
        rows = list(&ctx.sheet, "remaining")?
            .into_iter()
            .filter_map(|id| {
                let row = by_id.remove(&id);
                if row.is_none() {
                    skipped.push(json!({"id":id,"reason":"内容已变或失效"}));
                }
                row
            })
            .collect();
    }
    let remaining: Vec<_> = rows.iter().skip(150).map(|row| field(row, "id")).collect();
    let more = !remaining.is_empty();
    ctx.sheet["remaining"] = json!(remaining);
    let page: Vec<_> = rows.into_iter().take(150).collect();
    for v in &page {
        receipt.read(
            &field(v, "id"),
            v["scene"]
                .as_str()
                .or_else(|| v["text"].as_str())
                .unwrap_or_default(),
        );
        for b in v["blocks"].as_array().into_iter().flatten() {
            receipt.read(&field(b, "id"), &field(b, "text"))
        }
        for sc in v["evidence"].as_array().into_iter().flatten() {
            receipt.read(&field(sc, "id"), &field(sc, "scene"));
        }
        for related in list(v, "similar")? {
            receipt.read(&related, "");
        }
    }
    let mut issued = list(&ctx.sheet, "issued")?;
    if !all {
        issued.extend(page.iter().map(|row| field(row, "id")));
    }
    ctx.sheet["issued"] = json!(issued);
    for id in &receipt.ids {
        if ctx.sheet["revisions"][id].is_null() {
            ctx.sheet["revisions"][id] = json!(latest_change(s, id))
        }
    }
    receipt.log(s, ctx, "tidy", "整理", &[]);
    ctx.sheet["next"] = if more {
        json!(uuid::Uuid::new_v4().to_string())
    } else {
        Value::Null
    };
    ctx.sheet["listing_all"] = json!(all);
    ctx.sheet["all_current"] = if !more && !all {
        json!(uuid::Uuid::new_v4().to_string())
    } else {
        Value::Null
    };
    Ok(
        json!({"sheet":ctx.sheet["id"],"rows":page,"skipped":skipped,"next":ctx.sheet["next"],"all_current":ctx.sheet["all_current"]}),
    )
}

fn edit_diary(s: &mut State, c: &Session, op: &Value, ids: &[String]) -> Response {
    let mode = field(op, "op");
    let entries = origins(&s.scenes, c, ids)?;
    if mode == "keep" {
        return Ok(json!({"status":"保留"}));
    }
    if entries.iter().any(|e| {
        e.agent == "你"
            || e.stated_at.is_empty()
            || s.changes
                .iter()
                .any(|h| h.agent == "你" && !h.undone && h.diffs.iter().any(|d| d.id == e.id))
    }) {
        return Err("整理不能改写你写改的场景或导入来源".into());
    }
    if (mode == "merge" && entries.len() < 2)
        || (mode == "replace" && entries.len() != 1)
        || !matches!(mode.as_str(), "merge" | "replace")
    {
        return Err("可用 replace 改正一个场景，或用 merge 合并重复场景".into());
    }
    let first = entries[0];
    let text = required(op, "text", 120)?;
    agent_text(
        &text,
        !first.people.is_empty(),
        first.kind == "要求",
        &s.settings.blocked,
    )?;
    if first.basis != DIRECT {
        sensitive(&text, &s.settings.sensitive)?
    }
    if s.purged("S", &text, &first.stated_at) {
        return Err("这句已彻底删除，不能用旧来源恢复".into());
    }
    if mode == "merge" {
        for sc in &entries {
            if day(&sc.stated_at) != day(&first.stated_at)
                || sc.occurred != first.occurred
                || sc.people != first.people
                || sc.kind != first.kind
                || sc.basis != first.basis
                || sc.scope != first.scope
                || sc.decided_by != first.decided_by
                || sc.judgment != first.judgment
                || sc.supports != first.supports
                || sc.contradicts != first.contradicts
            {
                return Err("日期、人物、判断或依据不一致，不能合并".into());
            }
        }
        let original = entries
            .iter()
            .map(|e| e.scene.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        validate_merge(&original, &text)?;
    }
    let keep = ids[0].clone();
    for sc in &mut s.scenes {
        if sc.id == keep {
            sc.scene = text.clone()
        } else if ids.contains(&sc.id) {
            sc.status = "已改正".into();
        }
    }
    let relink = |links: &mut Vec<String>| {
        let mut seen = HashSet::new();
        links.retain_mut(|id| {
            if ids.contains(id) {
                id.clone_from(&keep)
            }
            seen.insert(id.clone())
        });
    };
    for item in &mut s.items {
        relink(&mut item.scenes);
        relink(&mut item.confirms);
        relink(&mut item.contradicts);
    }
    for stage in &mut s.stages {
        relink(&mut stage.scenes);
    }
    Ok(json!({"status":if mode=="merge"{"合并"}else{"改正"},"id":keep}))
}

fn validate_merge(original: &str, text: &str) -> Result<(), String> {
    if rules::numbers(original) != rules::numbers(text) {
        return Err("合并必须原样保留所有数字".into());
    }
    if text
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .any(|ch| !original.contains(ch))
    {
        return Err("合并不能引入原文没有的字词".into());
    }
    Ok(())
}

fn execute(s: &mut State, c: &Session, op: &Value) -> Response {
    let targets = list(op, "items")?;
    if targets.iter().any(|id| id.starts_with('S')) {
        return edit_diary(s, c, op, &targets);
    }
    match field(op, "op").as_str() {
        "keep" => {
            for id in list(op, "items")? {
                reviewable(s, c, &id)?;
            }
            Ok(json!({"status":"保留"}))
        }
        "summarize" => {
            let mut refs = list(op, "based_on")?;
            refs.sort();
            refs.dedup();
            if refs.len() < 2 {
                return Err("归纳至少需要两个条目".into());
            }
            let first = current(s, c, &refs[0])?;
            let mut p = Item {
                basis: "从行为推断".into(),
                part: field(op, "part"),
                text: required(op, "text", 120)?,
                derived: refs.clone(),
                agent: c.agent.clone(),
                session: c.id.clone(),
                created_at: now(),
                updated_at: now(),
                spec: SPEC.into(),
                status: "当前".into(),
                ..Item::default()
            };
            if p.part.is_empty() {
                p.part = first.part.clone()
            }
            for id in &refs {
                let base = current(s, c, id)?;
                if !base.person.is_empty() || base.people != first.people {
                    return Err("不跨人归纳".into());
                }
                if base.stated_at > p.stated_at {
                    p.stated_at = base.stated_at.clone()
                }
            }
            p.people = first.people.clone();
            if s.items
                .iter()
                .any(|i| i.derived == refs && i.status == "当前")
            {
                return Err("这组依据已经归纳过".into());
            }
            write::validate_item(s, &p, false)?;
            write::capacity(s, &p)?;
            p.id = s.id("P");
            let result = json!({"id":p.id,"status":"归纳"});
            s.items.push(p);
            Ok(result)
        }
        "replace" | "end" => {
            let ids = list(op, "items")?;
            let based = list(op, "based_on")?;
            let first = reviewable(s, c, ids.first().ok_or("请选择要取代的条目")?)?;
            let part = first.part.clone();
            let person = first.person.clone();
            let people = first.people.clone();
            let basis = first.basis.clone();
            if field(op, "op") == "end" && !rules::has_date(&field(op, "text")) {
                return Err("终结请写明日期".into());
            }
            // The outer draft is rolled back on any refusal. Only the explicitly
            // reviewed item may temporarily participate in normal replacement checks.
            let mut reviewing = false;
            for id in &ids {
                let existing = reviewable(s, c, id)?;
                if existing.status == "存疑" {
                    let i = s.items.iter_mut().find(|p| &p.id == id).ok_or("对象失效")?;
                    i.status = "当前".into();
                    reviewing = true;
                } else if existing.status != "当前" {
                    return Err("已过期条目不能重新激活".into());
                }
            }
            let mut item = op.clone();
            item["part"] = json!(part);
            item["person"] = json!(person);
            item["people"] = json!(people);
            item["basis"] = json!(basis);
            item["replaces"] = json!(ids);
            item["scenes"] = json!(based);
            let response = write::remember(s, c, &item, "", false, &mut Receipt::default())?;
            if reviewing && response["status"] != "取代" {
                return Err("需要较新的有效依据才可取代存疑条目".into());
            }
            Ok(response)
        }
        "delete" => {
            let ids = list(op, "items")?;
            if ids.is_empty() {
                return Err("请选择条目".into());
            }
            for id in &ids {
                if !current(s, c, id)?.user_at.is_empty() {
                    return Err("整理不能删除用户亲写或改过的条目".into());
                }
            }
            for p in s.items.iter_mut().filter(|p| ids.contains(&p.id)) {
                p.status = "已删除".into();
                p.updated_at = now();
            }
            Ok(json!({"status":"已删除","items":ids}))
        }
        "merge" => {
            let ids = list(op, "items")?;
            if ids.len() < 2 {
                return Err("合并至少需要两条依据".into());
            }
            let text = required(op, "text", 120)?;
            let mut combined = current(s, c, &ids[0])?.clone();
            let mut original = String::new();
            for id in &ids {
                let p = current(s, c, id)?;
                if !p.user_at.is_empty() {
                    return Err("不合并用户写过或改过的条目".into());
                }
                if p.person != combined.person
                    || p.people != combined.people
                    || p.part != combined.part
                    || p.basis != combined.basis
                {
                    return Err("不能跨人、跨部分或跨依据合并".into());
                }
                original.push_str(&p.text);
                original.push_str(" ");
                for origin in &p.scenes {
                    if !combined.scenes.contains(origin) {
                        combined.scenes.push(origin.clone());
                    }
                }
                for origin in &p.confirms {
                    if !combined.confirms.contains(origin) {
                        combined.confirms.push(origin.clone());
                    }
                }
                for origin in &p.contradicts {
                    if !combined.contradicts.contains(origin) {
                        combined.contradicts.push(origin.clone());
                    }
                }
                if p.stated_at > combined.stated_at {
                    combined.stated_at = p.stated_at.clone()
                }
            }
            validate_merge(&original, &text)?;
            let at = now();
            combined.text = text;
            combined.replaces = ids.clone();
            combined.created_at = at.clone();
            combined.updated_at = at.clone();
            combined.agent = c.agent.clone();
            combined.session = c.id.clone();
            combined.batch.clear();
            combined.reads = 0;
            write::validate_item(s, &combined, false)?;
            combined.id = s.id("P");
            for p in s.items.iter_mut().filter(|p| ids.contains(&p.id)) {
                p.status = "已取代".into();
                p.updated_at = at.clone();
            }
            let result = json!({"id":combined.id,"status":"合并"});
            s.items.push(combined);
            Ok(result)
        }
        "add" => {
            let mut item = op.clone();
            item["scenes"] = op["based_on"].clone();
            write::remember(s, c, &item, "", false, &mut Receipt::default())
        }
        _ => Err("不支持的处理方式".into()),
    }
}

pub(super) fn run(s: &mut State, c: &mut Session, a: &Value) -> Response {
    let action = choice(a, "action", &["get_sheet", "preview", "submit"])?;
    if action == "get_sheet" {
        return sheet(s, c, a);
    }
    if c.sheet["id"] != required(a, "sheet", 64)? {
        return Err("请先在本会话取得工作单".into());
    }
    let ops = a["ops"].as_array().ok_or("请提供 ops 列表")?;
    let mut draft = s.clone();
    let issued = list(&c.sheet, "issued")?;
    let mut used = list(&c.sheet, "used")?;
    let limit = c.sheet["limit"].as_u64().ok_or("工作单无效")? as usize;
    let mut accepted = 0;
    let mut results = vec![];
    for op in ops {
        let affected = if matches!(
            field(op, "op").as_str(),
            "merge" | "delete" | "replace" | "end"
        ) {
            match list(op, "items") {
                Ok(ids) => ids,
                Err(reason) => {
                    results.push(json!({"status":"拒收","reason":reason}));
                    continue;
                }
            }
        } else {
            vec![]
        };
        let refs = match list(op, "based_on") {
            Ok(ids) => ids,
            Err(reason) => {
                results.push(json!({"status":"拒收","reason":reason}));
                continue;
            }
        };
        if affected.iter().chain(&refs).any(|id| {
            c.sheet["revisions"][id]
                .as_str()
                .is_some_and(|expected| expected != latest_change(&draft, id))
        }) {
            results.push(json!({"status":"拒收","reason":"取单之后内容已变，请重新核对"}));
            continue;
        }
        if affected.iter().any(|id| !issued.contains(id)) {
            results.push(json!({"status":"拒收","reason":"要改动的条目不在这张工作单中"}));
            continue;
        }
        if used.len() + affected.len() > limit {
            results.push(json!({"status":"拒收","reason":"已达本次整理的改动上限，留到下次"}));
            continue;
        }
        if affected.iter().any(|x| used.contains(x)) {
            results.push(json!({"status":"拒收","reason":"同一次整理不能重复修改"}));
            continue;
        }
        let previous = draft.clone();
        match execute(&mut draft, c, op) {
            Err(reason) => {
                draft = previous;
                results.push(json!({"status":"拒收","reason":reason}));
            }
            Ok(mut result) => {
                // C.10：提交里没提到的条目保持原样。补写会触发自动取代，按实际变动再核对一遍。
                let extra: Vec<_> = touched(&previous, &draft)
                    .into_iter()
                    .filter(|id| !affected.contains(id))
                    .collect();
                let outside: Vec<_> = extra
                    .iter()
                    .filter(|id| !issued.contains(id))
                    .cloned()
                    .collect();
                let refusal = if !outside.is_empty() {
                    Some(format!(
                        "会改动工作单外的条目 {}，已保留原件",
                        outside.join("、")
                    ))
                } else if extra.iter().any(|id| {
                    c.sheet["revisions"][id]
                        .as_str()
                        .is_some_and(|expected| expected != latest_change(&previous, id))
                }) {
                    Some("取单之后内容已变，请重新核对".into())
                } else if extra.iter().any(|id| used.contains(id)) {
                    Some("同一次整理不能重复修改".into())
                } else if used.len() + affected.len() + extra.len() > limit {
                    Some("已达本次整理的改动上限，留到下次".into())
                } else {
                    None
                };
                if let Some(reason) = refusal {
                    draft = previous;
                    results.push(json!({"status":"拒收","reason":reason}));
                    continue;
                }
                used.extend(affected);
                used.extend(extra);
                accepted += 1;
                reconcile(&mut draft, &previous);
                if action == "submit" {
                    history::record(
                        &mut draft,
                        &previous,
                        Change {
                            agent: c.agent.clone(),
                            action: "整理".into(),
                            reason: field(op, "op"),
                            ..Default::default()
                        },
                        Some((c, "")),
                    );
                    if let Some(id) = result["id"].as_str() {
                        known(&draft, c, id);
                    }
                } else {
                    result = json!({"status":"可执行"});
                }
                results.push(result);
            }
        }
    }
    if action == "submit" {
        c.sheet["used"] = json!(used);
        *s = draft;
    }
    Ok(json!({"results":results,"accepted":accepted,"rejected":ops.len()-accepted}))
}
