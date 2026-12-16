//! The model is a deterministic view of evidence and the Agent's versioned blocks.
use crate::model::*;
use chrono::{Datelike, Days, Local, NaiveDate};
use std::collections::{BTreeMap, HashSet};

pub const SECTIONS: [&str; 4] = ["总览", "你的喜好", "你是什么样的人", "和你协作时"];
pub fn section(part: &str) -> Option<&'static str> {
    match part {
        "偏好" | "兴趣与专长" | "习惯" => Some(SECTIONS[1]),
        "性格与思维方式" | "处事方式" | "价值观" => Some(SECTIONS[2]),
        "沟通方式" => Some(SECTIONS[3]),
        _ => None,
    }
}
/// The fields a mental-model paragraph depends on. Reads, evidence lists and times do not count.
fn content(p: &Item) -> (&str, &str, &str, &str, &str, bool, &str, &[String]) {
    (
        &p.status,
        &p.part,
        &p.text,
        &p.person,
        &p.date,
        p.yearly,
        &p.expires_at,
        &p.people,
    )
}
pub(crate) fn relevant_change(a: &Item, b: &Item) -> bool {
    content(a) != content(b)
}
/// Fingerprint of what an Agent saw, compared when it later cites the item.
pub(crate) fn version(p: &Item) -> String {
    format!("{:?}", content(p))
}
pub fn reconcile(s: &mut State, previous: &State) {
    let today = today();
    let mut changed = HashSet::new();
    let scenes: BTreeMap<_, _> = s
        .scenes
        .iter()
        .filter(|x| {
            x.status == "有效"
                && !matches!(x.decided_by.as_str(), "采纳了 Agent 的建议" | "Agent 代定")
        })
        .map(|x| (&x.id, x))
        .collect();
    for p in &mut s.items {
        // 附录 B：最新表态时间由 App 按有效依据算。印证会推后它，删掉依据会退回剩下的依据。
        if !p.scenes.is_empty() && matches!(p.status.as_str(), "当前" | "存疑" | "停用" | "已过期")
        {
            let latest = p
                .scenes
                .iter()
                .chain(&p.confirms)
                .filter_map(|k| scenes.get(k))
                .map(|x| x.stated_at.as_str())
                .chain(Some(p.user_at.as_str()))
                .filter(|t| !t.is_empty())
                .reduce(|a, b| {
                    if crate::agent::dates::before(a, b) {
                        b
                    } else {
                        a
                    }
                });
            if let Some(t) = latest.filter(|t| *t != p.stated_at) {
                p.stated_at = t.to_owned();
            }
        }
        if matches!(p.status.as_str(), "当前" | "存疑" | "停用")
            && !p.expires_at.is_empty()
            && p.expires_at < today
        {
            p.status = "已过期".into();
        }
        if p.status == "当前" && p.user_at.is_empty() && p.derived.is_empty() {
            let support: HashSet<_> = p
                .scenes
                .iter()
                .chain(&p.confirms)
                .filter(|k| scenes.contains_key(k))
                .collect();
            let days: HashSet<_> = support
                .iter()
                .filter_map(|k| scenes[k].stated_at.get(..10))
                .collect();
            let against: HashSet<_> = p
                .contradicts
                .iter()
                .filter(|k| scenes.contains_key(k))
                .collect();
            if support.is_empty()
                || (p.basis != "用户明说" && days.len() < 3)
                || against.len() >= support.len()
            {
                p.status = "存疑".into();
            }
        }
    }
    let old: BTreeMap<_, _> = previous.items.iter().map(|p| (&p.id, p)).collect();
    let new: BTreeMap<_, _> = s.items.iter().map(|p| (&p.id, p)).collect();
    for id in old.keys().chain(new.keys()) {
        let a = old.get(id);
        let b = new.get(id);
        if a.zip(b).is_some_and(|(a, b)| !relevant_change(a, b)) {
            continue;
        }
        if a.is_some() {
            changed.insert((*id).clone());
        }
        for p in a.into_iter().chain(b) {
            if p.status == "当前" {
                if let Some(key) = section(&p.part) {
                    s.markers.insert(
                        key.into(),
                        previous.markers.get(key).copied().unwrap_or(0) + 1,
                    );
                    let list = s.pending.entry(key.into()).or_default();
                    if !list.contains(id) {
                        list.push((*id).clone())
                    }
                }
            }
        }
    }
    for block in &mut s.blocks {
        if block.status == "显示"
            && block
                .based_on
                .iter()
                .any(|id| changed.contains(id) || new.get(id).is_none_or(|p| p.status != "当前"))
        {
            let restoring = previous
                .blocks
                .iter()
                .find(|b| b.id == block.id)
                .is_none_or(|b| b.status != "显示" || b.text != block.text);
            if !restoring
                || block
                    .based_on
                    .iter()
                    .any(|id| new.get(id).is_none_or(|p| p.status != "当前"))
            {
                block.status = "已隐掉待重写".into();
                block.updated_at = now();
            }
        }
    }
    for p in &mut s.items {
        if p.derived.iter().any(|id| changed.contains(id)) {
            p.changed = true
        }
    }
    s.model = project(s, Local::now().date_naive());
    for name in SECTIONS {
        if s.model.get(name) != previous.model.get(name)
            || s.pending.get(name) != previous.pending.get(name)
        {
            s.markers.insert(
                name.into(),
                previous.markers.get(name).copied().unwrap_or(0) + 1,
            );
        }
    }
}

fn due(p: &Item, date: NaiveDate) -> Option<NaiveDate> {
    if p.person.is_empty() {
        return (p.part == "目标与计划")
            .then(|| p.expires_at.parse().ok())
            .flatten();
    }
    if !p.yearly {
        return p.date.parse().ok();
    }
    let md = if p.date.len() == 10 {
        p.date.get(5..)?
    } else {
        p.date.trim_start_matches('-')
    };
    (date.year()..=date.year() + 1)
        .filter_map(|year| format!("{year}-{md}").parse().ok())
        .find(|d| *d >= date)
}
fn line(text: String, id: &str) -> Line {
    Line {
        text,
        ids: vec![id.into()],
    }
}
fn project(s: &State, day: NaiveDate) -> BTreeMap<String, Vec<Line>> {
    let active: Vec<_> = s.items.iter().filter(|p| p.status == "当前").collect();
    let mut out = BTreeMap::new();
    let mut rules = vec![];
    for pinned in [true, false] {
        let mut group: Vec<_> = active
            .iter()
            .filter(|p| p.part == RULES && p.pinned == pinned)
            .collect();
        group.sort_by_key(|p| p.order);
        rules.extend(group.iter().take(10).map(|p| line(p.text.clone(), &p.id)));
    }
    out.insert(RULES.into(), rules);
    let mut soon: Vec<_> = active
        .iter()
        .filter_map(|p| Some((due(p, day)?, *p)))
        .filter(|(d, _)| *d >= day && *d <= day + Days::new(14))
        .collect();
    soon.sort_by_key(|a| a.0);
    let mut dates: Vec<_> = soon
        .iter()
        .take(5)
        .map(|(d, p)| line(format!("{d}　{}{}", p.person, p.text), &p.id))
        .collect();
    if soon.len() > 5 {
        dates.push(Line {
            text: format!("另有 {} 条", soon.len() - 5),
            ids: vec![],
        })
    }
    out.insert("近期到期".into(), dates);
    let mut info: Vec<_> = active
        .iter()
        .filter(|p| p.part == "基本信息")
        .map(|p| line(p.text.clone(), &p.id))
        .collect();
    let mut past = vec![];
    for j in &s.stages {
        match j.status.as_str() {
            "当前" => info.push(line(
                format!("{}（{} 起） {}", j.name, j.start, j.background),
                &j.id,
            )),
            "已结束" => past.push(j),
            _ => {}
        }
    }
    if !past.is_empty() {
        info.push(Line {
            text: format!(
                "过去：{}",
                past.iter()
                    .map(|j| format!("{}（{} 至 {}）", j.name, j.start, j.end))
                    .collect::<Vec<_>>()
                    .join("、")
            ),
            ids: past.iter().map(|j| j.id.clone()).collect(),
        });
    }
    let mut plans: Vec<_> = active
        .iter()
        .filter(|p| p.part == "目标与计划" && !soon.iter().take(5).any(|(_, x)| x.id == p.id))
        .collect();
    plans.sort_by_key(|p| (&p.expires_at).clone());
    info.extend(
        plans
            .iter()
            .take(10)
            .map(|p| line(format!("{} {}", p.expires_at, p.text), &p.id)),
    );
    out.insert("你的情况".into(), info);

    let count = |c: &Person, n| {
        let since = (day - Days::new(n)).to_string();
        s.scenes
            .iter()
            .filter(|x| {
                x.status == "有效"
                    && x.stated_at >= since
                    && x.people
                        .iter()
                        .any(|p| p == &c.name || c.aliases.contains(p))
            })
            .count()
    };
    let mut people: Vec<_> = s.people.iter().filter(|p| p.status == "当前").collect();
    people.sort_by_cached_key(|p| std::cmp::Reverse(count(p, 90)));
    let mut frequent: Vec<_> = people.iter().take(30).collect();
    frequent.sort_by_cached_key(|p| std::cmp::Reverse(count(p, 30)));
    let mut contacts = vec![];
    for c in people.iter().take(30) {
        let mut row = line(c.name.clone(), &c.id);
        if !c.relation.is_empty() {
            row.text += &format!("（{}）", c.relation)
        }
        if !c.aliases.is_empty() {
            row.text += &format!("，别名 {}", c.aliases.join("、"))
        }
        if frequent.iter().take(5).any(|x| x.id == c.id) {
            for p in active.iter().rev().filter(|p| p.person == c.name).take(3) {
                row.text += &format!(" · {} {}", p.text, p.date);
                row.ids.push(p.id.clone());
            }
            row.text.truncate(row.text.trim_end().len());
        }
        contacts.push(row)
    }
    if people.len() > 30 {
        contacts.push(Line {
            text: format!("另有 {} 人，用 recall 带名字查", people.len() - 30),
            ids: vec![],
        })
    }
    out.insert("身边的人".into(), contacts);
    for key in SECTIONS {
        let lines: Vec<_> = s
            .blocks
            .iter()
            .filter(|b| b.status == "显示" && b.section == key)
            .map(|b| {
                let mut row = line(b.text.clone(), &b.id);
                row.ids.extend(b.based_on.clone());
                row
            })
            .collect();
        if !lines.is_empty() {
            out.insert(key.into(), lines);
        }
    }
    out
}
