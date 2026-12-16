use super::*;

pub(super) fn import(s: &mut State, c: &mut Session, a: &Value) -> Response {
    let kind = choice(a, "kind", &["记忆列表", "旧对话", "补记"])?;
    let source = required(a, "source", 100)?;
    agent_text(&source, true, false, &s.settings.blocked)?;
    let id = s.id("I");
    let mut scene = String::new();
    let list = kind == "记忆列表";
    if list {
        scene = s.id("S");
        s.scenes.push(Scene {
            id: scene.clone(),
            scene: format!("从{source}导入"),
            basis: DIRECT.into(),
            kind: "其他".into(),
            agent: c.agent.clone(),
            session: c.id.clone(),
            session_title: source.clone(),
            batch: id.clone(),
            created_at: now(),
            timezone: chrono::Local::now().offset().to_string(),
            status: "有效".into(),
            spec: SPEC.into(),
            ..Scene::default()
        });
        c.own.insert(scene.clone());
        c.seen.insert(scene.clone());
    }
    s.batches.push(Batch {
        id: id.clone(),
        kind,
        source,
        scene: scene.clone(),
        agent: c.agent.clone(),
        session: c.id.clone(),
        created_at: now(),
        status: "有效".into(),
        rows: vec![],
    });
    c.batch = id.clone();
    Ok(
        json!({"batch":id,"scene":scene,"next":if list{"逐行用 remember 写，scenes 填来源场景，basis 填用户明说，不得取代已有条目，时间不明。"}else{"用 record_scene 写入原来日期 stated_at，再提取画像。后续每次调用填写 batch。"}}),
    )
}

fn active<'a>(s: &'a State, c: &Session, a: &Value) -> Result<Option<&'a Batch>, String> {
    let id = field(a, "batch");
    if id.is_empty() {
        return Ok(None);
    }
    s.batches
        .iter()
        .find(|b| b.id == id && c.batch == id && b.session == c.id && b.status == "有效")
        .map(Some)
        .ok_or_else(|| "导入批次无效或已结束，请重新开批".into())
}

fn people(s: &State, v: &Value) -> Result<Vec<String>, String> {
    let mut names = vec![];
    for name in list(v, "people")? {
        agent_text(&name, true, false, &s.settings.blocked)?;
        let name = contact(s, &name).map_or(name, |p| p.name.clone());
        if !names.contains(&name) {
            names.push(name)
        }
    }
    Ok(names)
}

fn candidates<'a>(
    s: &'a State,
    queries: &[String],
    exclude: &str,
    receipt: &mut Receipt,
) -> Vec<&'a Item> {
    let docs = s
        .items
        .iter()
        .filter(|p| p.status == "当前" && p.id != exclude)
        .map(|p| Document::new(p, format!("{} {}", p.text, p.person)))
        .collect();
    let rows = rank(docs, queries, 3, true);
    for row in &rows {
        receipt.read(&row.id, &row.text)
    }
    rows
}

fn differences(old: &Item, new: &Item) -> Vec<&'static str> {
    let mut reasons = vec![];
    let neg = |s: &str| {
        s.chars()
            .filter(|c| "不没无非未别勿莫".contains(*c))
            .count()
    };
    if rules::numbers(&new.text) != rules::numbers(&old.text) {
        reasons.push("数字不同");
        if rules::has_date(&old.text) || rules::has_date(&new.text) {
            reasons.push("年份或日期不同")
        }
    }
    if (old.expires_at != new.expires_at || old.date != new.date || old.yearly != new.yearly)
        && !reasons.contains(&"年份或日期不同")
    {
        reasons.push("年份或日期不同")
    }
    if neg(&new.text) != neg(&old.text) {
        reasons.push("否定字不同")
    }
    let people = |p: &Item| {
        p.people
            .iter()
            .chain(std::iter::once(&p.person))
            .filter(|n| !n.is_empty())
            .cloned()
            .collect::<BTreeSet<_>>()
    };
    let (a, b) = (people(old), people(new));
    if !a.is_empty() && !b.is_empty() && a != b {
        reasons.push("涉及的人不同")
    }
    reasons
}

pub(super) fn batch(s: &mut State, c: &mut Session, a: &Value, tool: &str) -> Response {
    let recording = tool == "record_scene";
    let title = field(a, "session_title");
    agent_text(&title, true, false, &s.settings.blocked)?;
    let key = if recording { "scenes" } else { "items" };
    let rows = a[key]
        .as_array()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| format!("请填写非空的 {key} 列表"))?;
    if recording && rows.len() > 10 {
        return Err("一次最多 10 条场景，请分批".into());
    }
    let import = active(s, c, a)?;
    if recording && import.is_some_and(|b| b.kind == "记忆列表") {
        return Err("记忆列表请直接用 remember，引用 App 建好的来源场景".into());
    }
    let batch = field(a, "batch");
    let mut order: Vec<_> = rows.iter().enumerate().collect();
    order.sort_by_cached_key(|(_, v)| {
        if recording {
            field(v, "stated_at")
        } else {
            v["scenes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|id| {
                    s.scenes
                        .iter()
                        .find(|sc| sc.id == *id && c.seen.contains(&sc.id))
                        .map(|sc| sc.stated_at.clone())
                })
                .max()
                .unwrap_or_default()
        }
    });
    let previous = s.clone();
    let mut receipt = Receipt::default();
    let mut results = vec![Value::Null; rows.len()];
    let mut added = 0;
    let mut accepted = 0;
    let mut own = vec![];
    let mut rejected = 0;
    for (ix, row) in order {
        let outcome = if recording {
            record(s, c, row, &batch, &title, &mut receipt)
        } else {
            remember(
                s,
                c,
                row,
                &batch,
                batch.is_empty() && added >= 5,
                &mut receipt,
            )
        };
        let mut result = match outcome {
            Ok(value) => {
                accepted += 1;
                if value["status"] == "新增" {
                    added += 1
                }
                if recording {
                    own.push(field(&value, "id"))
                }
                value
            }
            Err(reason) => {
                rejected += 1;
                json!({"status":"拒收","reason":reason})
            }
        };
        result["line"] = json!(ix + 1);
        results[ix] = result;
    }
    if let Some(b) = s.batches.iter_mut().find(|b| b.id == batch) {
        for (row, r) in rows.iter().zip(&results) {
            let text = if r["status"] == "拒收" {
                String::new()
            } else {
                field(row, if recording { "scene" } else { "text" })
            };
            b.rows.push(json!({"line":b.rows.len()+1,"status":r["status"],"reason":field(r,"reason"),"text":text,"id":field(r,"id")}));
        }
    }
    for id in own {
        c.own.insert(id.clone());
        c.seen.insert(id);
    }
    if !c.read {
        for r in &mut results {
            // 只返回本次新编号。连旧编号是否存在都不能通过错误信息探知。
            if r["status"] != "拒收" {
                let mut v = json!({"line":r["line"],"status":"收到"});
                if r["status"] == "新增" {
                    v["id"] = r["id"].clone()
                }
                *r = v;
            }
        }
    }
    let mut response = json!({"results":results,"accepted":accepted,"rejected":rejected});
    if c.read {
        if accepted > 0 {
            reconcile(s, &previous);
            let sections = mental::changed(s, &previous, c, &mut receipt);
            if !sections.is_empty() {
                response["sections"] = json!(sections);
            }
        }
        for r in &results {
            if let Some(id) = r["id"].as_str() {
                known(s, c, id);
            }
        }
        if !receipt.ids.is_empty() {
            receipt.log(s, c, "回执", tool, &[])
        }
    }
    // Only describe work visible in this receipt, including for write-only clients.
    let next = match (recording, response.get("sections").is_some()) {
        _ if accepted == 0 => "本批全部拒收。逐行查看原因，勿引用失败行。",
        (true, _) if !c.read => "仅用本会话自写场景，通过 remember 新增用户明说的长期信息。",
        (true, false) => "明说的长期信息可用 remember。单次表现先留日记，同一做法满 3 个不同日子才可推断并引用各日场景。",
        (true, true) => "有长期信息才用 remember。按各节最新回执调用 update_model，新增或改写段落须附依据。",
        (false, true) => "按 sections 逐节调用 update_model，新增或改写段落须附依据。",
        (false, false) => "逐行核对结果。本批无需更新心智模型。",
    };
    response["next"] = if accepted > 0 && rejected > 0 {
        json!(format!(
            "按 line 核对，成功行勿重发，拒收行按原因处理。{next}"
        ))
    } else {
        json!(next)
    };
    Ok(response)
}

fn record(
    s: &mut State,
    c: &Session,
    v: &Value,
    batch: &str,
    title: &str,
    receipt: &mut Receipt,
) -> Response {
    let scene = required(v, "scene", 120)?;
    let judgment = required(v, "judgment", 200)?;
    let kind = choice(
        v,
        "kind",
        &[
            "否定", "修改", "采纳", "决定", "讲述", "喜好", "要求", "其他",
        ],
    )?;
    let basis = choice(v, "basis", &BASIS)?;
    let scope = field(v, "scope");
    let decided_by = field(v, "decided_by");
    if !matches!(scope.as_str(), "这一次" | "一贯")
        && (!scope.is_empty()
            || matches!(kind.as_str(), "喜好" | "决定" | "否定" | "修改" | "采纳"))
    {
        return Err("偏好、决定、反馈要填 scope。没有明说一贯，就填“这一次”".into());
    }
    if kind == "决定" {
        choice(
            v,
            "decided_by",
            &["用户自己定", "采纳了 Agent 的建议", "Agent 代定"],
        )?;
    } else if !decided_by.is_empty() {
        return Err("只有决定能填 decided_by".into());
    }
    let people = people(s, v)?;
    for text in [&scene, &judgment] {
        agent_text(
            text,
            !people.is_empty(),
            kind == "要求",
            &s.settings.blocked,
        )?;
        if basis != DIRECT {
            sensitive(text, &s.settings.sensitive)?
        }
    }
    let occurred = field(v, "occurred");
    if occurred.starts_with('J') {
        reference(c, &occurred, "J")?;
        if !s
            .stages
            .iter()
            .any(|j| j.id == occurred && j.status != "已删除")
        {
            return Err("发生阶段已失效".into());
        }
    } else if !occurred.is_empty() {
        dates::occurrence(&occurred)?;
    }
    let created_at = now();
    let mut stated_at = if batch.is_empty() {
        if !field(v, "stated_at").is_empty() {
            return Err("实时对话由 App 填时间，旧记录请先用 import 开批".into());
        }
        created_at.clone()
    } else {
        let d = required(v, "stated_at", 10)?;
        if dates::span(&d)?.0 > chrono::Local::now().date_naive() {
            return Err("表态时间不能晚于今天".into());
        }
        d
    };
    let supports = list(&v["portrait_refs"], "supports")?;
    let contradicts = list(&v["portrait_refs"], "contradicts")?;
    if supports.iter().any(|id| contradicts.contains(id)) {
        return Err("同一个场景不能既印证又反驳同一条".into());
    }
    for id in supports.iter().chain(&contradicts) {
        current(s, c, id)?;
    }
    let mut timezone = chrono::Local::now().offset().to_string();
    let replaces = field(v, "replaces");
    if !replaces.is_empty() {
        if !c.read {
            return Err("只有写权限，不能改正旧场景".into());
        }
        let original = origins(&s.scenes, c, std::slice::from_ref(&replaces))?[0];
        stated_at = original.stated_at.clone();
        timezone = original.timezone.clone();
    }
    if s.purged("S", &scene, &stated_at) {
        return Err("用户彻底删除过这一句，缺少之后的新依据".into());
    }
    let id = s.id("S");
    if !replaces.is_empty() {
        for old in &mut s.scenes {
            if old.id == replaces {
                old.status = "已改正".into()
            }
        }
        for item in &mut s.items {
            for link in item
                .scenes
                .iter_mut()
                .chain(&mut item.confirms)
                .chain(&mut item.contradicts)
            {
                if *link == replaces {
                    *link = id.clone()
                }
            }
        }
        for stage in &mut s.stages {
            for link in &mut stage.scenes {
                if *link == replaces {
                    *link = id.clone()
                }
            }
        }
    }
    for item in &mut s.items {
        if supports.contains(&item.id) && !item.confirms.contains(&id) {
            item.confirms.push(id.clone());
        }
        if contradicts.contains(&item.id) && !item.contradicts.contains(&id) {
            item.contradicts.push(id.clone());
        }
    }
    let mut result = json!({"status":"新增","id":id});
    if c.read {
        let q = vec![format!("{scene} {judgment}")];
        result["related"] = json!(candidates(s, &q, "", receipt)
            .iter()
            .map(|p| json!({"id":p.id,"text":p.text}))
            .collect::<Vec<_>>());
        if scope == "这一次" {
            let docs = s
                .scenes
                .iter()
                .filter(|sc| {
                    sc.status == "有效"
                        && sc.scope == "这一次"
                        && !extracted(s, &sc.id)
                        && !before(&stated_at, &sc.stated_at)
                })
                .map(|sc| Document::new(sc, format!("{} {}", sc.scene, sc.judgment)))
                .collect();
            result["compare_only"] =
                json!(rank(docs,&q,3,true).into_iter().map(|sc|{
                receipt.read(&sc.id,&sc.scene);
                json!({"id":sc.id,"date":day(&sc.stated_at),"scene":sc.scene,"scope":sc.scope})
            }).collect::<Vec<_>>());
        }
        result["unknown_people"] = json!(people
            .iter()
            .filter(|name| contact(s, name).is_none())
            .collect::<Vec<_>>());
        if c.echo.contains(&scene) {
            result["warning"] = json!("和会话里读到的内容相同，没有新的用户信号就不用写")
        }
    }
    s.scenes.push(Scene {
        id,
        scene,
        judgment,
        kind,
        basis,
        scope,
        decided_by,
        people,
        occurred,
        stated_at,
        created_at,
        timezone,
        supports,
        contradicts,
        replaces,
        session_title: title.into(),
        agent: c.agent.clone(),
        session: c.id.clone(),
        batch: batch.into(),
        spec: SPEC.into(),
        status: "有效".into(),
    });
    Ok(result)
}

fn evidence(p: &mut Item, scenes: &[&Scene], at: &str) {
    for sc in scenes {
        if !p.scenes.contains(&sc.id) && !p.confirms.contains(&sc.id) {
            p.confirms.push(sc.id.clone());
        }
        if usable(sc) && (p.stated_at.is_empty() || before(&p.stated_at, &sc.stated_at)) {
            p.stated_at = sc.stated_at.clone()
        }
    }
    p.updated_at = at.into();
}

pub(super) fn validate_item(s: &State, p: &Item, list: bool) -> Result<(), String> {
    if p.person.is_empty() {
        if !PARTS.contains(&p.part.as_str()) {
            return Err("请填写有效的画像部分".into());
        }
    } else if !p.part.is_empty() || contact(s, &p.person).is_none() {
        return Err("person 和 part 二选一，联系人只能由用户在 App 里建".into());
    }
    if (matches!(p.part.as_str(), "基本信息" | "目标与计划" | RULES) || !p.person.is_empty())
        && p.basis != DIRECT
    {
        return Err("基本信息、目标与计划、对 Agent 的要求和关于别人的内容只收用户明说".into());
    }
    agent_text(
        &p.text,
        !p.person.is_empty() || !p.people.is_empty(),
        p.part == RULES,
        &s.settings.blocked,
    )?;
    if p.basis != DIRECT || list {
        sensitive(&p.text, &s.settings.sensitive)?
    }
    portrait(&p.text)?;
    if p.text.is_empty() || p.text.chars().count() > 120 {
        return Err("每条请写 1 至 120 字，请精简或拆开".into());
    }
    if p.yearly && p.date.is_empty() {
        return Err("每年重复需填写日期".into());
    }
    if !p.date.is_empty() {
        if p.person.is_empty() {
            return Err("要紧的日子要填联系人".into());
        }
        if let Some(md) = p.date.strip_prefix("--") {
            if !p.yearly {
                return Err("不带年份的日期要填 yearly=true".into());
            }
            dates::exact(&format!("2000-{md}"))?;
        } else {
            dates::exact(&p.date)?;
        }
    }
    if !p.expires_at.is_empty() || p.part == "目标与计划" {
        dates::exact(&p.expires_at)
            .map_err(|_| "请填有效到期日 expires_at（YYYY-MM-DD）".to_owned())?
    }
    let key = if p.person.is_empty() {
        &p.part
    } else {
        "身边的人"
    };
    if s.parts.get(key).is_some_and(|cfg| cfg.blocked) {
        return Err("用户设了以后不要写这一部分".into());
    }
    if s.purged("P", &p.text, &p.stated_at)
        || s.items.iter().any(|x| {
            matches!(x.status.as_str(), "已删除" | "已忘记")
                && normalize(&x.text) == normalize(&p.text)
                && !before(&x.updated_at, &p.stated_at)
        })
    {
        return Err("用户删掉过这一句，而且没有那之后的新依据".into());
    }
    Ok(())
}

pub(super) fn capacity(s: &State, p: &Item) -> Result<(), String> {
    let key = if p.person.is_empty() {
        &p.part
    } else {
        "身边的人"
    };
    if let Some(cfg) = s.parts.get(key) {
        let count = s
            .items
            .iter()
            .filter(|x| {
                x.status == "当前"
                    && !p.replaces.contains(&x.id)
                    && (if p.person.is_empty() {
                        x.part == p.part
                    } else {
                        !x.person.is_empty()
                    })
            })
            .count();
        if cfg.limit > 0 && count >= cfg.limit {
            return Err("这一部分已到数量上限，只能改已有条目".into());
        }
    }
    Ok(())
}

pub(super) fn remember(
    s: &mut State,
    c: &Session,
    v: &Value,
    batch: &str,
    limit: bool,
    receipt: &mut Receipt,
) -> Response {
    let stamp = now();
    let ids = list(v, "scenes")?;
    let src = origins(&s.scenes, c, &ids)?;
    let confirms = field(v, "confirms");
    let mut replaces = list(v, "replaces")?;
    let list_batch = s
        .batches
        .iter()
        .find(|b| b.id == batch && b.kind == "记忆列表");
    if let Some(b) = list_batch {
        if ids != [b.scene.clone()]
            || field(v, "basis") != DIRECT
            || !replaces.is_empty()
            || !confirms.is_empty()
        {
            return Err(
                "记忆列表只能引用本批次的来源场景，依据填用户明说，不能取代或指定印证".into(),
            );
        }
    } else if src.iter().any(|sc| sc.stated_at.is_empty()) {
        return Err("记忆列表的来源场景只供对应的导入批次使用".into());
    }
    if !confirms.is_empty() {
        if !field(v, "text").is_empty() || !replaces.is_empty() {
            return Err("confirms 只加证据，不填正文或 replaces".into());
        }
        current(s, c, &confirms)?;
        let p = s
            .items
            .iter_mut()
            .find(|p| p.id == confirms)
            .ok_or("编号无效")?;
        evidence(p, &src, &stamp);
        return Ok(
            json!({"id":confirms,"status":"已有","reason":"已印证，不重复计数，不更新心智模型"}),
        );
    }
    let basis = choice(v, "basis", &BASIS)?;
    if !c.read && (basis != DIRECT || !replaces.is_empty()) {
        return Err("只有写权限，只能新增明说的条目".into());
    }
    let valid: Vec<_> = src.iter().copied().filter(|sc| usable(sc)).collect();
    let days: BTreeSet<_> = valid
        .iter()
        .filter_map(|sc| sc.stated_at.get(..10))
        .collect();
    if basis != DIRECT && days.len() < 3 {
        let reason = if valid.len() < src.len() {
            "采纳 Agent 建议和 Agent 代定不算依据。"
        } else {
            ""
        };
        return Err(format!(
            "{reason}推断需要 3 个不同的日子，现在只有 {} 天，先留在时间线上",
            days.len()
        ));
    }
    if basis == DIRECT
        && !valid
            .iter()
            .any(|sc| sc.basis == DIRECT && sc.scope != "这一次")
    {
        return Err(
            "没有一贯或用户明说的有效来源。这一次的做法要在 3 个不同日子出现再写推断".into(),
        );
    }
    let stated_at = valid
        .iter()
        .map(|sc| sc.stated_at.clone())
        .reduce(|a, b| if before(&a, &b) { b } else { a })
        .unwrap_or_default();
    let text = required(v, "text", 120)?;
    let part = field(v, "part");
    let mut person = field(v, "person");
    if !person.is_empty() {
        person = contact(s, &person)
            .ok_or("所填名字不在身边的人列表里，联系人只能由用户在 App 里建")?
            .name
            .clone()
    }
    let people = people(s, v)?;
    let mut queries = alternatives(v)?;
    queries.push(text.clone());
    let mut p = Item {
        text,
        part,
        person,
        basis,
        scenes: ids,
        people,
        stated_at,
        date: field(v, "date"),
        yearly: v["yearly"].as_bool().unwrap_or(false),
        expires_at: field(v, "expires_at"),
        created_at: stamp.clone(),
        updated_at: stamp.clone(),
        agent: c.agent.clone(),
        session: c.id.clone(),
        batch: batch.into(),
        spec: SPEC.into(),
        status: "当前".into(),
        ..Item::default()
    };
    validate_item(s, &p, list_batch.is_some())?;
    // 显式引用先校验，不能用重复文本绕过会话权限。
    for id in &replaces {
        current(s, c, id)?;
    }
    if let Some(old) = s.items.iter_mut().find(|x| {
        x.status == "当前"
            && x.person == p.person
            && x.people == p.people
            && x.expires_at == p.expires_at
            && x.date == p.date
            && x.yearly == p.yearly
            && normalize(&x.text) == normalize(&p.text)
    }) {
        evidence(old, &src, &stamp);
        let mut value = json!({"id":old.id,"status":"已有","reason":"完全相同，已记为证据"});
        if c.echo.contains(&p.text) {
            value["warning"] = json!("和本会话读到的内容相同，没有新的用户信号就不用写")
        }
        return Ok(value);
    }
    let terms = tokens(&p.text);
    let mut same_basis = false;
    let explicit = !replaces.is_empty();
    for old in &s.items {
        if old.status != "当前" || old.person != p.person || old.people != p.people {
            continue;
        }
        let old_terms = tokens(&old.text);
        if old.basis != DIRECT
            && old.scenes.len() == p.scenes.len()
            && old.scenes.iter().all(|id| p.scenes.contains(id))
        {
            if terms.intersection(&old_terms).count() * 2 > terms.len().min(old_terms.len()) {
                return Err("已有相同依据、内容相似的推断。是同一方面就用 confirms".into());
            }
            same_basis = true;
        }
        if !explicit
            && old.part == p.part
            && old.user_at.is_empty()
            && !old_terms.is_empty()
            && terms.is_superset(&old_terms)
            && normalize(&old.text) != normalize(&p.text)
            && !p.stated_at.is_empty()
            && (old.stated_at.is_empty() || !before(&p.stated_at, &old.stated_at))
        {
            replaces.push(old.id.clone());
        }
    }
    if replaces.is_empty() && limit {
        return Err("一批最多新建 5 条，优先改已有的，或分两次写".into());
    }
    let mut history = vec![];
    let mut overlap = false;
    for id in &replaces {
        let old = s.items.iter().find(|x| x.id == *id).ok_or("取代对象无效")?;
        if old.person != p.person {
            return Err("不能跨人取代条目".into());
        }
        if p.stated_at.is_empty() {
            return Err("表态时间不明，只能新增".into());
        }
        if !old.user_at.is_empty()
            && (p.basis != DIRECT
                || !valid.iter().any(|sc| {
                    sc.basis == DIRECT
                        && sc.scope != "这一次"
                        && before(&old.user_at, &sc.stated_at)
                }))
        {
            return Err("用户写过或改过，只能凭用户之后亲口明说的新情况修改".into());
        }
        if before(&p.stated_at, &old.stated_at) {
            history.push(id.clone());
        } else if !old.stated_at.is_empty() && !before(&old.stated_at, &p.stated_at) {
            overlap = true;
        }
    }
    if !history.is_empty() && history.len() != replaces.len() {
        return Err("多个被取代条目时间跨度不同，请分别提交".into());
    }
    if !history.is_empty() {
        p.status = "已取代".into()
    } else {
        p.replaces = replaces.clone();
        capacity(s, &p)?;
    }
    p.id = s.id("P");
    for x in &mut s.items {
        if history.contains(&x.id) {
            x.replaces.push(p.id.clone());
        }
        if p.replaces.contains(&x.id) {
            x.status = "已取代".into();
            x.updated_at = stamp.clone();
        }
    }
    let mut value = json!({"id":p.id,"status":if replaces.is_empty(){"新增"}else if !history.is_empty(){"历史"}else{"取代"}});
    if c.read {
        if !history.is_empty() {
            value["history_of"] = json!(history);
            value["reason"] = json!("表态时间更早，已挂到较新条目的历史下")
        }
        if !p.replaces.is_empty() {
            value["replaces"] = json!(p.replaces);
            value["automatic"] = json!(!explicit);
            value["overlap"] = json!(overlap);
            for id in &p.replaces {
                receipt.read(id, "");
            }
        }
        if same_basis {
            value["warning"] = json!("已有条目使用了相同的一组依据")
        }
        if c.echo.contains(&p.text) {
            value["warning"] = json!("和本会话读到的内容相同，没有新的用户信号就不用写")
        }
        value["candidates"] = json!(candidates(s, &queries, "", receipt)
            .iter()
            .map(|old| { json!({"id":old.id,"text":old.text,"reasons":differences(old,&p)}) })
            .collect::<Vec<_>>());
    }
    s.items.push(p);
    Ok(value)
}

pub(super) fn stage(s: &mut State, c: &mut Session, a: &Value) -> Response {
    let action = choice(a, "action", &["start", "end", "update"])?;
    let batch = active(s, c, a)?;
    if batch.is_some_and(|b| b.kind == "记忆列表") {
        return Err("记忆列表不能写人生阶段".into());
    }
    if s.parts.get("人生阶段").is_some_and(|p| p.blocked) {
        return Err("用户已设这一部分以后不要写".into());
    }
    let ids = list(a, "scenes")?;
    let sources = origins(&s.scenes, c, &ids)?;
    if sources.iter().any(|sc| sc.stated_at.is_empty()) {
        return Err("阶段需要有表态时间的来源场景".into());
    }
    let stamp = now();
    let mut j = if action == "start" {
        if batch.is_none()
            && s.stages
                .iter()
                .filter(|j| {
                    j.agent == c.agent && j.created_at.starts_with(&today()) && j.batch.is_empty()
                })
                .count()
                >= 2
        {
            return Err("同一个 Agent 一天最多新建 2 个阶段，补记请用 import 批次".into());
        }
        if s.parts.get("人生阶段").is_some_and(|p| {
            p.limit > 0 && s.stages.iter().filter(|j| j.status == "当前").count() >= p.limit
        }) {
            return Err("人生阶段数量已满".into());
        }
        Stage {
            name: required(a, "name", 30)?,
            created_at: stamp.clone(),
            agent: c.agent.clone(),
            session: c.id.clone(),
            batch: field(a, "batch"),
            ..Stage::default()
        }
    } else {
        let id = required(a, "stage", 64)?;
        reference(c, &id, "J")?;
        let j = s
            .stages
            .iter()
            .find(|j| j.id == id && j.status != "已删除")
            .ok_or("阶段不存在或已删除")?;
        if !j.user_at.is_empty()
            && !sources
                .iter()
                .any(|sc| usable(sc) && sc.basis == DIRECT && before(&j.user_at, &sc.stated_at))
        {
            return Err("用户写改过的阶段只能凭用户之后明说的情况修改".into());
        }
        j.clone()
    };
    if a.get("name").is_some() {
        j.name = required(a, "name", 30)?
    }
    if a.get("background").is_some() {
        j.background = field(a, "background")
    }
    if j.background.chars().count() > 60 {
        return Err("身份背景不能超过 60 字".into());
    }
    for text in [&j.name, &j.background] {
        agent_text(text, true, false, &s.settings.blocked)?
    }
    if a.get("start").is_some() {
        j.start = field(a, "start")
    }
    if a.get("end").is_some() {
        j.end = field(a, "end")
    }
    if action == "end" && field(a, "end").is_empty() {
        return Err("结束阶段请填写 end".into());
    }
    dates::range(&j.start, &j.end)?;
    if s.stages.iter().any(|old| {
        old.id != j.id && old.status == "当前" && normalize(&old.name) == normalize(&j.name)
    }) {
        return Err("已有同名当前阶段".into());
    }
    for id in ids {
        if !j.scenes.contains(&id) {
            j.scenes.push(id)
        }
    }
    if !j.end.is_empty() {
        j.status = "已结束".into();
        if a.get("end").is_some() {
            j.ended_by = c.agent.clone()
        }
    } else {
        j.status = "当前".into();
        j.ended_by.clear()
    }
    j.updated_at = stamp;
    j.updated_by = c.agent.clone();
    if action == "start" {
        j.id = s.id("J");
        s.stages.push(j.clone())
    } else {
        *s.stages
            .iter_mut()
            .find(|x| x.id == j.id)
            .ok_or("阶段已失效")? = j.clone();
    }
    c.seen.insert(j.id.clone());
    Ok(json!({"id":j.id,"status":"成功"}))
}
