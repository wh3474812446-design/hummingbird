use crate::{
    agent::{
        dates,
        rank::{rank, Document},
        validate_user,
    },
    history,
    model::*,
};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;

pub fn field<'a>(v: &'a Value, k: &str) -> Result<&'a str, String> {
    v[k].as_str()
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .ok_or_else(|| format!("缺少 {k}"))
}
fn patch<T: DeserializeOwned + Serialize>(
    old: &T,
    data: &Value,
    fields: &[&str],
) -> Result<T, String> {
    let mut val = json!(old);
    for (k, v) in data.as_object().ok_or("请填写内容")? {
        if k == "id" {
            continue;
        }
        if !fields.contains(&k.as_str()) {
            return Err(format!("不能修改 {k}"));
        }
        val[k] = if let Some(v) = v.as_str() {
            json!(v.trim())
        } else {
            v.clone()
        };
    }
    serde_json::from_value(val).map_err(|e| format!("字段无效，{e}"))
}
pub fn check(t: &str, limit: usize, other: bool) -> Result<(), String> {
    if t.chars().count() > limit {
        return Err(format!("不能超过 {limit} 字"));
    }
    validate_user(t, other)
}
fn user_scene(s: &mut State) -> Scene {
    let at = now();
    Scene {
        id: s.id("S"),
        kind: "其他".into(),
        basis: "用户明说".into(),
        occurred: today(),
        stated_at: at.clone(),
        created_at: at,
        timezone: chrono::Local::now().offset().to_string(),
        session_title: "在 App 里写".into(),
        agent: "你".into(),
        spec: SPEC.into(),
        status: "有效".into(),
        ..Default::default()
    }
}
pub fn live(status: &str) -> bool {
    !matches!(status, "已删除" | "已忘记" | "已彻底删除" | "已合并")
}
fn save(s: &mut State, kind: &str, data: &Value, effects: &mut Vec<String>) -> Result<(), String> {
    let id = data["id"].as_str().unwrap_or("");
    let new = id.is_empty();
    let at = now();
    match kind {
        "item" => {
            let pos = s
                .items
                .iter()
                .position(|p| p.id == id && live(&p.status) && p.status != "已取代");
            let old = if new {
                Item {
                    id: s.id("P"),
                    basis: "用户明说".into(),
                    agent: "你".into(),
                    created_at: at.clone(),
                    spec: SPEC.into(),
                    order: s.items.len() as i64,
                    status: "当前".into(),
                    ..Default::default()
                }
            } else {
                s.items[pos.ok_or("找不到可编辑的条目")?].clone()
            };
            let mut p: Item = patch(
                &old,
                data,
                &[
                    "text",
                    "part",
                    "person",
                    "people",
                    "expires_at",
                    "pinned",
                    "date",
                    "yearly",
                    "status",
                    "order",
                ],
            )?;
            if p.text.is_empty() || p.text.contains(['\r', '\n']) {
                return Err("请写一行内容".into());
            }
            if p.person.is_empty() {
                if !PARTS.contains(&p.part.as_str()) {
                    return Err("请选择可编辑的部分".into());
                }
                p.date.clear();
                p.yearly = false;
            } else {
                if !p.part.is_empty()
                    || !s
                        .people
                        .iter()
                        .any(|x| x.name == p.person && x.status == "当前")
                {
                    return Err("请选择已有联系人".into());
                }
                if !p.date.is_empty() {
                    if p.yearly && p.date.trim_start_matches('-').len() == 5 {
                        dates::exact(&format!("2000-{}", p.date.trim_start_matches('-')))?
                    } else {
                        dates::exact(&p.date)?
                    }
                }
            }
            if !p.expires_at.is_empty() {
                dates::exact(&p.expires_at)?
            }
            check(&p.text, 120, !p.people.is_empty() || !p.person.is_empty())?;
            for name in &p.people {
                validate_user(name, true)?
            }
            if p.part != RULES {
                p.pinned = false;
                if data.get("status").is_some() || data.get("order").is_some() {
                    return Err("只有对 Agent 的要求能停用或排序".into());
                }
                p.status = "当前".into();
            } else {
                if !matches!(p.status.as_str(), "停用" | "当前") {
                    return Err("要求只能启用或停用".into());
                }
                if p.pinned
                    && p.status == "当前"
                    && s.items
                        .iter()
                        .filter(|x| x.id != id && x.pinned && x.status == "当前")
                        .count()
                        >= 10
                {
                    return Err("最多常驻 10 条".into());
                }
            }
            if new {
                let mut scene = user_scene(s);
                scene.scene = format!("你在 App 里写：{}", p.text);
                scene.people = p.people.clone();
                if !p.person.is_empty() && !scene.people.contains(&p.person) {
                    scene.people.push(p.person.clone());
                }
                p.scenes.push(scene.id.clone());
                s.scenes.push(scene);
            }
            if p == old && !new && data.get("order").is_none() {
                return Ok(());
            }
            p.user_at = at.clone();
            p.updated_at = at.clone();
            p.stated_at = at;
            if let Some(i) = pos {
                s.items[i] = p
            } else {
                s.items.push(p)
            }
            if let Some(order) = data["order"].as_u64() {
                let mut entries: Vec<_> = s
                    .items
                    .iter_mut()
                    .filter(|x| x.part == RULES && live(&x.status))
                    .collect();
                entries.sort_by_key(|p| (p.status == "停用", !p.pinned, p.order));
                let i = entries
                    .iter()
                    .position(|p| p.id == id)
                    .ok_or("找不到该要求")?;
                let moving = entries.remove(i);
                entries.insert((order as usize).min(entries.len()), moving);
                for (i, x) in entries.into_iter().enumerate() {
                    x.order = i as i64
                }
            }
        }
        "scene" => {
            let pos = s
                .scenes
                .iter()
                .position(|x| x.id == id && x.status == "有效");
            let old = if new {
                user_scene(s)
            } else {
                s.scenes[pos.ok_or("场景已失效")?].clone()
            };
            let x: Scene = patch(&old, data, &["scene", "judgment", "occurred", "people"])?;
            if x.scene.is_empty() {
                return Err("请填写日记句".into());
            }
            check(&x.scene, 120, !x.people.is_empty())?;
            check(&x.judgment, 200, !x.people.is_empty())?;
            for name in &x.people {
                validate_user(name, true)?
            }
            if !x.occurred.is_empty()
                && !s
                    .stages
                    .iter()
                    .any(|j| j.id == x.occurred && live(&j.status))
            {
                dates::occurrence(&x.occurred)?;
            }
            if let Some(i) = pos {
                s.scenes[i] = x
            } else {
                s.scenes.push(x)
            }
        }
        "stage" => {
            let pos = s.stages.iter().position(|j| j.id == id && live(&j.status));
            let old = if new {
                Stage {
                    id: s.id("J"),
                    agent: "你".into(),
                    created_at: at.clone(),
                    ..Default::default()
                }
            } else {
                s.stages[pos.ok_or("阶段不存在")?].clone()
            };
            let mut j: Stage = patch(&old, data, &["name", "start", "end", "background"])?;
            if j.name.is_empty() || j.start.is_empty() {
                return Err("请填写阶段名称和开始时间".into());
            }
            check(&j.name, 30, false)?;
            check(&j.background, 60, false)?;
            dates::range(&j.start, &j.end)?;
            if s.stages
                .iter()
                .any(|x| x.id != id && x.name == j.name && x.status == "当前")
            {
                return Err("已存在同名的当前阶段".into());
            }
            if old == j {
                return Ok(());
            }
            j.status = if j.end.is_empty() {
                "当前"
            } else {
                "已结束"
            }
            .into();
            if j.end != old.end {
                j.ended_by = if j.end.is_empty() {
                    String::new()
                } else {
                    "你".into()
                }
            }
            j.updated_at = at.clone();
            j.updated_by = "你".into();
            j.user_at = at;
            if let Some(i) = pos {
                s.stages[i] = j
            } else {
                s.stages.push(j)
            }
        }
        "person" => {
            let pos = s
                .people
                .iter()
                .position(|c| c.id == id && c.status == "当前");
            let old = if new {
                Person {
                    id: s.id("C"),
                    status: "当前".into(),
                    created_at: at,
                    ..Default::default()
                }
            } else {
                s.people[pos.ok_or("联系人不存在")?].clone()
            };
            let mut c: Person = patch(&old, data, &["name", "aliases", "relation"])?;
            if c.name.is_empty() {
                return Err("请填写名字".into());
            }
            if !new && c.name != old.name {
                c.aliases.retain(|a| a != &c.name);
                if !c.aliases.contains(&old.name) {
                    c.aliases.push(old.name.clone())
                }
                effects.push(format!("{} 会保留为别名", old.name));
                rename(s, &old, &c.name);
            }
            if let Some(i) = pos {
                s.people[i] = c
            } else {
                s.people.push(c)
            }
        }
        _ => return Err("不能编辑这种对象".into()),
    }
    Ok(())
}
fn rename(s: &mut State, old: &Person, to: &str) {
    let matches = |name: &str| old.name == name || old.aliases.iter().any(|a| a == name);
    let relink = |list: &mut Vec<String>| {
        if list.iter().any(|n| matches(n)) {
            list.retain(|n| !matches(n));
            if !list.iter().any(|n| n == to) {
                list.push(to.into());
            }
        }
    };
    for p in &mut s.items {
        if matches(&p.person) {
            p.person = to.into()
        }
        relink(&mut p.people);
    }
    for x in &mut s.scenes {
        relink(&mut x.people);
    }
}
pub fn contacts(s: &State) -> Result<(), String> {
    let mut names = HashMap::new();
    for c in s.people.iter().filter(|p| p.status == "当前") {
        validate_user(&c.relation, true)?;
        for n in std::iter::once(&c.name).chain(&c.aliases) {
            validate_user(n, true)?;
            if n.trim().is_empty() {
                return Err("名字和别名不能为空".into());
            }
            if let Some(who) = names.insert(n, &c.name) {
                return Err(format!("{n} 已被 {who} 使用"));
            }
        }
    }
    Ok(())
}
fn delete(s: &mut State, id: &str) -> Result<(), String> {
    if let Some(x) = s
        .scenes
        .iter_mut()
        .find(|x| x.id == id && x.status == "有效")
    {
        x.status = "已删除".into()
    } else if let Some(x) = s.stages.iter_mut().find(|x| x.id == id && live(&x.status)) {
        x.status = "已删除".into()
    } else if let Some(x) = s
        .people
        .iter_mut()
        .find(|x| x.id == id && x.status == "当前")
    {
        x.status = "已删除".into();
        for p in s
            .items
            .iter_mut()
            .filter(|p| p.person == x.name && live(&p.status))
        {
            p.status = "已删除".into();
            p.updated_at = now();
        }
    } else if let Some(p) = s.items.iter_mut().find(|p| p.id == id && live(&p.status)) {
        p.status = "已删除".into();
        p.updated_at = now();
    } else {
        return Err("对象不存在或已删除".into());
    }
    Ok(())
}
pub fn edit(s: &mut State, old: &State, a: &Value) -> Result<(Vec<String>, Vec<String>), String> {
    let mut effects = vec![];
    let kind = field(a, "type")?;
    let data = &a["data"];
    let mut change = Change {
        agent: "你".into(),
        ..Default::default()
    };
    let id = || field(a, "id");
    change.action = match kind {
        "save" => {
            save(s, field(a, "kind")?, data, &mut effects)?;
            if field(data, "id").is_err() {
                "新增"
            } else if data["status"] == "停用" {
                "停用"
            } else {
                "改写"
            }
        }
        "merge" => {
            let src = id()?;
            let dest = field(a, "into")?;
            if src == dest {
                return Err("不能合并到本人".into());
            }
            let from = s
                .people
                .iter_mut()
                .find(|c| c.id == src && c.status == "当前")
                .ok_or("联系人已失效")?;
            from.status = "已合并".into();
            from.merged_into = dest.into();
            let from = from.clone();
            let to = s
                .people
                .iter_mut()
                .find(|c| c.id == dest && c.status == "当前")
                .ok_or("请选择合并目标")?;
            to.aliases.push(from.name.clone());
            to.aliases.extend(from.aliases.clone());
            effects.push(format!(
                "将 {} 的别名、条目和场景并入 {}",
                from.name, to.name
            ));
            let name = to.name.clone();
            rename(s, &from, &name);
            "合并"
        }
        "delete" => {
            delete(s, id()?)?;
            "删除"
        }
        "undo" | "undo_write" => {
            history::undo(s, id()?, kind == "undo_write", &mut change)?;
            "撤销"
        }
        "purge" => {
            let target = id()?;
            let remains = old
                .items
                .iter()
                .find(|p| p.id == target)
                .map(|p| {
                    p.scenes
                        .iter()
                        .filter(|id| {
                            old.scenes
                                .iter()
                                .any(|x| x.id == **id && x.status != "已彻底删除")
                        })
                        .cloned()
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            history::purge(s, target)?;
            if !remains.is_empty() {
                effects.push(format!(
                    "来源日记 {} 仍保留，其中可能含有相同原文。",
                    remains.join("、")
                ))
            }
            effects.extend([
                "清除内容、全部旧版及模型历史中引用的原文，无法撤销。".into(),
                "保留指纹，持有数据库的人可以用一句话比对。".into(),
                "每周备份保留最近 5 份，生成新备份时才删去最旧的一份，没有新备份时旧份会一直留着；导回前生成的 Hummingbird-restore-… 备份不会自动删除。导出文件、Agent 对话和模型服务商收到的内容也不受影响。".into(),
            ]);
            return Ok((effects, vec![]));
        }
        "settings" => {
            let settings: Settings = patch(
                &s.settings,
                data,
                &[
                    "language",
                    "paused",
                    "updates",
                    "onboarded",
                    "blocked",
                    "sensitive",
                    "backup_dir",
                ],
            )?;
            if settings.language != "zh-CN" {
                return Err("首版仅支持简体中文".into());
            }
            for k in settings.blocked.iter().chain(&settings.sensitive) {
                validate_user(k, false)?;
                if k.trim().is_empty() {
                    return Err("关键词不能为空".into());
                }
            }
            s.settings = settings;
            return Ok((effects, vec![]));
        }
        "part" => {
            let part = id()?;
            if !PARTS.contains(&part) && !matches!(part, "人生阶段" | "身边的人") {
                return Err("未知部分".into());
            }
            let current = s.parts.entry(part.into()).or_default();
            *current = patch(current, data, &["blocked", "limit"])?;
            return Ok((effects, vec![]));
        }
        "seen" => {
            s.settings.seen_at = now();
            return Ok((effects, vec![]));
        }
        _ => return Err("未知操作".into()),
    }
    .into();
    contacts(s)?;
    reconcile(s, old);
    if kind.starts_with("undo") {
        for name in crate::projection::SECTIONS {
            if s.pending.get(name) != old.pending.get(name) {
                effects.push(format!("恢复「{name}」的整合进度"))
            }
        }
    }
    for d in history::changes(s, old) {
        let status = &d.after["status"];
        if kind.starts_with("undo") {
            effects.push(format!(
                "撤销 {} {}",
                d.id,
                d.after["text"]
                    .as_str()
                    .or_else(|| d.before["text"].as_str())
                    .unwrap_or("")
            ))
        } else if status == "存疑" || status == "已隐掉待重写" || status == "已删除" {
            effects.push(format!(
                "{}{} {}　{}",
                d.before["section"]
                    .as_str()
                    .map(|label| format!("「{label}」"))
                    .unwrap_or_default(),
                d.id,
                d.before["text"]
                    .as_str()
                    .or_else(|| d.before["scene"].as_str())
                    .or_else(|| d.before["name"].as_str())
                    .unwrap_or(""),
                if status == "存疑" {
                    "改为存疑"
                } else if status == "已删除" {
                    "删除"
                } else {
                    "隐掉，待重写"
                }
            ));
        }
    }
    for (key, lines) in &old.model {
        if !crate::projection::SECTIONS.contains(&key.as_str()) {
            for l in lines
                .iter()
                .filter(|l| !s.model.get(key).is_some_and(|lst| lst.contains(l)))
            {
                effects.push(format!("「{key}」移除 {}", l.text));
            }
        }
    }
    let skipped = change.skipped.clone();
    history::record(s, old, change, None);
    Ok((effects, skipped))
}

pub fn search(s: &State, q: &str) -> Vec<String> {
    if q.trim().is_empty() {
        return vec![];
    }
    let mut docs = vec![];
    let mut queries = vec![q.trim().to_owned()];
    let mut add =
        |id: &str, t: String| docs.push(Document::new(id.to_owned(), format!("{id} {t}")));
    for c in s.people.iter().filter(|c| c.status == "当前") {
        let text = format!("{} {} {}", c.name, c.relation, c.aliases.join(" "));
        if text.contains(q) {
            queries.push(c.name.clone());
            queries.extend(c.aliases.clone())
        }
        add(&c.id, text);
    }
    for x in s.scenes.iter().filter(|x| x.status == "有效") {
        add(
            &x.id,
            format!("{} {} {}", x.scene, x.judgment, x.people.join(" ")),
        )
    }
    for p in s.items.iter().filter(|p| live(&p.status)) {
        let mut target = p;
        for _ in 0..s.items.len() {
            if target.status != "已取代" {
                break;
            }
            if let Some(next) = s.items.iter().find(|x| x.replaces.contains(&target.id)) {
                target = next
            } else {
                break;
            }
        }
        if live(&target.status) {
            add(
                &target.id,
                format!("{} {} {} {}", p.text, p.person, p.part, p.people.join(" ")),
            )
        }
    }
    for j in s.stages.iter().filter(|j| live(&j.status)) {
        add(&j.id, format!("{} {}", j.name, j.background))
    }
    for b in s.blocks.iter().filter(|b| b.status == "显示") {
        add(&b.id, b.text.clone())
    }
    let mut ids = std::collections::HashSet::new();
    rank(docs, &queries, usize::MAX, false)
        .into_iter()
        .filter(|id| ids.insert(id.clone()))
        .collect()
}
