use crate::model::*;
use hmac::{Hmac, Mac};
use serde_json::{json, Value};
use sha2::Sha256;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use unicode_normalization::UnicodeNormalization;

impl State {
    fn digest(&self, text: &str) -> String {
        let mut mac =
            Hmac::<Sha256>::new_from_slice(self.fingerprint_key.as_bytes()).expect("HMAC key");
        mac.update(text.trim().nfkc().collect::<String>().as_bytes());
        format!("{:x}", mac.finalize().into_bytes())
    }
    pub fn purged(&self, prefix: &str, text: &str, stated_at: &str) -> bool {
        let digest = self.digest(text);
        self.fingerprints.iter().any(|x| {
            x.prefix == prefix
                && x.digest == digest
                && !crate::agent::dates::before(&x.at, stated_at)
        })
    }
    pub fn objects(&self) -> BTreeMap<String, Value> {
        let mut out = BTreeMap::new();
        macro_rules! collect {($($list:ident),*)=>{$(
            for obj in &self.$list{out.insert(obj.id.clone(),json!(obj));}
        )*}}
        collect!(items, scenes, people, stages, blocks, batches);
        out
    }
    fn restore_object(&mut self, d: &Diff) -> Result<(), String> {
        macro_rules! restore {
            ($list:ident,$ty:ty) => {{
                let i = self.$list.iter().position(|o| o.id == d.id);
                if d.before.is_null() {
                    if let Some(i) = i {
                        self.$list.remove(i);
                    }
                } else {
                    let obj: $ty =
                        serde_json::from_value(d.before.clone()).map_err(|e| e.to_string())?;
                    if obj.id != d.id {
                        return Err("历史编号不一致".into());
                    }
                    if let Some(i) = i {
                        self.$list[i] = obj;
                    } else {
                        self.$list.push(obj);
                    }
                }
            }};
        }
        match d.id.as_bytes().first() {
            Some(b'P') => {
                let reads = self.items.iter().find(|x| x.id == d.id).map(|x| x.reads);
                restore!(items, Item);
                if let Some(x) = self.items.iter_mut().find(|x| x.id == d.id) {
                    if let Some(n) = reads {
                        x.reads = n
                    }
                }
            }
            Some(b'S') => restore!(scenes, Scene),
            Some(b'C') => restore!(people, Person),
            Some(b'J') => restore!(stages, Stage),
            Some(b'B') => restore!(blocks, Block),
            Some(b'I') => restore!(batches, Batch),
            _ => return Err("未知历史对象".into()),
        }
        Ok(())
    }
}

fn same(a: &Value, b: &Value) -> bool {
    if a == b {
        return true;
    }
    let (Some(left), Some(right)) = (a.as_object(), b.as_object()) else {
        return false;
    };
    left.len() == right.len()
        && left
            .iter()
            .all(|(k, v)| k == "reads" || right.get(k) == Some(v))
}
pub fn changes(s: &State, old: &State) -> Vec<Diff> {
    let mut prev = old.objects();
    let mut result = vec![];
    for (id, after) in s.objects() {
        let before = prev.remove(&id).unwrap_or(Value::Null);
        if !same(&before, &after) {
            result.push(Diff { id, before, after });
        }
    }
    for (id, before) in prev {
        result.push(Diff {
            id,
            before,
            after: Value::Null,
        });
    }
    result
}
pub fn record(s: &mut State, old: &State, mut change: Change, write: Option<(&Session, &str)>) {
    change.diffs = changes(s, old);
    if change.diffs.is_empty()
        && change.skipped.is_empty()
        && old.model == s.model
        && old.pending == s.pending
    {
        return;
    }
    change.id = s.id("H");
    change.at = now();
    if change.reason.is_empty() {
        change.reason = match (change.agent.as_str(), change.action.as_str()) {
            (_, "撤销") => format!(
                "按当前内容核对，恢复 {} 项改动，跳过 {} 项",
                change.undo_of.len(),
                change.skipped.len()
            ),
            ("你", "新增") if change.diffs.iter().any(|d| d.id.starts_with('P')) => {
                "手写画像，同时建立来源日记".into()
            }
            ("你", "删除") => "你在 App 中删除了所选记录".into(),
            ("你", "合并") => "你将两个联系人合并，原名保留为别名".into(),
            ("你", _) => format!("你在 App 中{}了记录", change.action),
            ("App", _) => "日期变更后重新核对到期和近期计划".into(),
            (_, "忘记") => "按本次指定的编号忘记".into(),
            (_, "提取画像") => "根据来源场景更新画像及证据".into(),
            (_, "更新心智模型" | "整节重写") => "根据当前有效的画像条目整合变动".into(),
            _ => format!("{}通过记忆接口执行「{}」", change.agent, change.action),
        };
    }
    if let Some((ctx, batch)) = write {
        let title = if !batch.is_empty() {
            s.batches
                .iter()
                .find(|b| b.id == batch)
                .map(|b| b.source.clone())
        } else {
            s.scenes
                .iter()
                .find(|x| x.session == ctx.id && !x.session_title.is_empty())
                .map(|x| x.session_title.clone())
        };
        if !s
            .writes
            .iter()
            .any(|w| w.session == ctx.id && w.batch == batch)
        {
            let id = s.id("W");
            s.writes.push(Write {
                id,
                agent: ctx.agent.clone(),
                session: ctx.id.clone(),
                batch: batch.into(),
                ..Default::default()
            });
        }
        let w = s
            .writes
            .iter_mut()
            .find(|w| w.session == ctx.id && w.batch == batch)
            .unwrap();
        if let Some(title) = title {
            w.title = title;
        }
        w.at = change.at.clone();
        w.undone = false;
        for d in &change.diffs {
            if !w.ids.contains(&d.id) {
                w.ids.push(d.id.clone());
            }
        }
        change.write = w.id.clone();
    }
    if old.model != s.model
        || old.pending != s.pending
        || change.diffs.iter().any(|d| d.id.starts_with('B'))
    {
        // Link a delayed model update back to the write that supplied its evidence.
        // This is attribution only. Undo still belongs to the actual writer.
        let mut sources = std::collections::BTreeSet::new();
        if matches!(change.action.as_str(), "更新心智模型" | "整节重写") {
            for (key, ids) in &old.pending {
                for id in ids
                    .iter()
                    .filter(|id| !s.pending.get(key).is_some_and(|rest| rest.contains(id)))
                {
                    if let Some(origin) = old.changes.iter().rev().find(|c| {
                        !c.undone
                            && c.diffs.iter().any(|d| {
                                &d.id == id
                                    && (d.before["text"] != d.after["text"]
                                        || d.before["status"] != d.after["status"])
                            })
                    }) {
                        if !origin.write.is_empty() {
                            sources.insert(origin.write.clone());
                        }
                    }
                }
            }
        }
        s.versions.push(Version {
            sources: sources.into_iter().collect(),
            pending: s.pending.clone(),
            version: s.versions.len() + 1,
            change: change.id.clone(),
            at: change.at.clone(),
            agent: change.agent.clone(),
            model: s.model.clone(),
        });
    }
    s.changes.push(change);
}

pub fn undo(s: &mut State, id: &str, group: bool, change: &mut Change) -> Result<(), String> {
    let selected: Vec<_> = s
        .changes
        .iter()
        .rev()
        .filter(|c| {
            if group {
                c.write == id && !c.undone
            } else {
                c.id == id
            }
        })
        .cloned()
        .collect();
    if selected.is_empty() {
        return Err("找不到可撤销的记录".into());
    }
    let batch = if group {
        s.writes
            .iter()
            .find(|w| w.id == id)
            .map(|w| w.batch.clone())
            .unwrap_or_default()
    } else {
        String::new()
    };
    let start = s.objects();
    let mut current = start.clone();
    let mut skipped = HashSet::new();
    // Section progress and batch status count separately; restored objects are counted after
    // the reference check below, which may keep some of them as they are.
    let mut counts = BTreeMap::new();
    let mut applied: Vec<(String, String, usize)> = vec![];
    for c in &selected {
        if c.undone || c.action == "彻底删除" {
            return Err("这条改动已撤销或已彻底删除".into());
        }
        let index = s
            .changes
            .iter()
            .position(|x| x.id == c.id)
            .ok_or("改动记录不存在")?;
        let mut count = 0;
        // Empty update_model ops also consume pending entries. Restore only the sections
        // whose content and pending list still match the recorded outcome.
        if matches!(c.action.as_str(), "更新心智模型" | "整节重写" | "撤销") {
            if let Some(idx) = s.versions.iter().position(|v| v.change == c.id) {
                let after = &s.versions[idx];
                let before = idx.checked_sub(1).map(|i| &s.versions[i]);
                for section in crate::projection::SECTIONS {
                    let before_ids = before
                        .and_then(|v| v.pending.get(section))
                        .cloned()
                        .unwrap_or_default();
                    let after_ids = after.pending.get(section).cloned().unwrap_or_default();
                    if before_ids == after_ids {
                        continue;
                    }
                    if s.pending.get(section).cloned().unwrap_or_default() != after_ids
                        || s.model.get(section) != after.model.get(section)
                    {
                        change
                            .skipped
                            .push(format!("跳过「{section}」的整合进度，之后已变化"));
                        continue;
                    }
                    s.pending.insert(section.into(), before_ids);
                    count += 1;
                }
            }
        }
        for d in &c.diffs {
            if !batch.is_empty() && d.id == batch {
                // Preserve all import outcomes as an audit record, even when entries roll back.
                let entry = s
                    .batches
                    .iter_mut()
                    .find(|b| b.id == batch)
                    .ok_or("导入批次不存在")?;
                entry.status = "已撤销".into();
                count += 1;
                continue;
            }
            if skipped.contains(&d.id) {
                continue;
            }
            if !same(current.get(&d.id).unwrap_or(&Value::Null), &d.after)
                || d.after["status"] == "已彻底删除"
                || d.before["status"] == "已彻底删除"
            {
                change.skipped.push(format!(
                    "跳过 {}，之后已改动 {}",
                    d.id,
                    last_change(s, &d.id, false)
                ));
                skipped.insert(d.id.clone());
                continue;
            }
            s.restore_object(d)?;
            current.insert(d.id.clone(), d.before.clone());
            applied.push((c.id.clone(), d.id.clone(), index));
        }
        counts.insert(c.id.clone(), count);
    }
    let kept = settle(s, &start, &applied, change)?;
    for c in &selected {
        let restored = applied
            .iter()
            .filter(|(by, id, _)| by == &c.id && !kept.contains(id))
            .count();
        if counts[&c.id] + restored > 0 {
            change.undo_of.push(c.id.clone());
            for x in &mut s.changes {
                if x.id == c.id {
                    x.undone = true;
                }
                if c.undo_of.contains(&x.id) {
                    x.undone = false;
                }
            }
        }
    }
    for w in &mut s.writes {
        w.undone = s
            .changes
            .iter()
            .filter(|c| c.write == w.id)
            .all(|c| c.undone);
    }
    change.action = "撤销".into();
    Ok(())
}

/// The latest change that touched `id` (only removals when `removal`), so a skip can point to it.
/// Tidy also binds its work sheet to this.
pub(crate) fn last_change<'a>(s: &'a State, id: &str, removal: bool) -> &'a str {
    s.changes
        .iter()
        .rev()
        .find(|c| {
            c.diffs
                .iter()
                .any(|d| d.id == id && (!removal || (d.after.is_null() && !d.before.is_null())))
        })
        .map_or("", |c| c.id.as_str())
}

/// What `id` looked like just before `s.changes[index]`.
fn before_change(
    s: &State,
    start: &BTreeMap<String, Value>,
    index: usize,
    id: &str,
) -> Option<Value> {
    s.changes[index..]
        .iter()
        .flat_map(|c| &c.diffs)
        .find(|d| d.id == id)
        .map(|d| d.before.clone())
        .or_else(|| start.get(id).cloned())
        .filter(|v| !v.is_null())
}

/// Objects this undo removed while something that remains still refers to them.
fn removal_conflicts(
    s: &State,
    start: &BTreeMap<String, Value>,
    touched: &BTreeSet<&str>,
) -> Vec<(String, String)> {
    let present = s.objects();
    let mut sources = BTreeMap::new();
    let mut derived = BTreeMap::new();
    for p in s.items.iter().filter(|p| p.status != "已彻底删除") {
        for id in p.scenes.iter().chain(&p.confirms).chain(&p.contradicts) {
            sources
                .entry(id.as_str())
                .or_insert(format!("条目 {}", p.id));
        }
        for id in &p.derived {
            derived.entry(id.as_str()).or_insert(p.id.clone());
        }
    }
    for j in s
        .stages
        .iter()
        .filter(|j| matches!(j.status.as_str(), "当前" | "已结束"))
    {
        for id in &j.scenes {
            sources
                .entry(id.as_str())
                .or_insert(format!("阶段 {}", j.id));
        }
    }
    let mut out = vec![];
    for &id in touched {
        if present.contains_key(id) {
            continue;
        }
        let Some(old) = start.get(id) else { continue };
        let reason = match id.as_bytes().first() {
            Some(b'S') => sources
                .get(id)
                .map(|by| format!("跳过 {id}，{by} 仍在引用该来源")),
            Some(b'P') => derived
                .get(id)
                .map(|by| format!("跳过 {id}，归纳条目 {by} 仍引用它")),
            Some(b'C') => {
                let names: Vec<_> = std::iter::once(&old["name"])
                    .chain(old["aliases"].as_array().into_iter().flatten())
                    .filter_map(Value::as_str)
                    .collect();
                s.items
                    .iter()
                    .find(|p| in_use(&p.status) && names.contains(&p.person.as_str()))
                    .map(|p| {
                        format!(
                            "跳过 {id}，条目 {} 仍属于{}，保留联系人以免挂到之后同名的人",
                            p.id, p.person
                        )
                    })
            }
            _ => None,
        };
        out.extend(reason.map(|r| (id.to_owned(), r)));
    }
    out
}

/// Restored objects whose references or evidence no longer exist as they did.
fn restore_conflicts(
    s: &State,
    start: &BTreeMap<String, Value>,
    applied: &[(String, String, usize)],
    kept: &HashSet<String>,
) -> Vec<(String, String)> {
    let scenes: HashSet<_> = s.scenes.iter().map(|x| x.id.as_str()).collect();
    let items: HashSet<_> = s.items.iter().map(|p| p.id.as_str()).collect();
    let contacts: BTreeMap<_, _> = s
        .people
        .iter()
        .filter(|c| c.status == "当前")
        .flat_map(|c| {
            std::iter::once(&c.name)
                .chain(&c.aliases)
                .map(move |name| (name, &c.id))
        })
        .collect();
    let missing_source = |id: &str, sid: &str| match last_change(s, sid, true) {
        "" => format!("跳过 {id}，来源场景 {sid} 已不在库中"),
        by => format!("跳过 {id}，来源场景 {sid} 已被 {by} 移除"),
    };
    // Each object ends in the state recorded by the oldest change that restored it.
    let mut last = BTreeMap::new();
    for (_, id, index) in applied {
        last.insert(id.as_str(), *index);
    }
    let mut out = vec![];
    for (&id, &index) in &last {
        if kept.contains(id) {
            continue;
        }
        let reason = if let Some(p) = s.items.iter().find(|p| p.id == id) {
            if p.status == "已彻底删除" {
                None
            } else if let Some(sid) = p.scenes.iter().find(|k| !scenes.contains(k.as_str())) {
                Some(missing_source(id, sid))
            } else if let Some(pid) = p.derived.iter().find(|k| !items.contains(k.as_str())) {
                Some(format!("跳过 {id}，归纳依据 {pid} 已不在库中"))
            } else if in_use(&p.status) && !p.person.is_empty() {
                // Names can be reused. Check the same contact ID before the change being undone.
                match contacts.get(&p.person) {
                    None => Some(format!("跳过 {id}，{} 已不在身边的人列表中", p.person)),
                    Some(cid) => {
                        let same_contact = before_change(s, start, index, cid).is_some_and(|c| {
                            c["status"] == "当前"
                                && (c["name"] == p.person
                                    || c["aliases"].as_array().is_some_and(|names| {
                                        names.iter().any(|name| name == &p.person)
                                    }))
                        });
                        (!same_contact).then(|| {
                            format!("跳过 {id}，无法确认现在的{}（{cid}）是原联系人", p.person)
                        })
                    }
                }
            } else {
                None
            }
        } else if let Some(j) = s.stages.iter().find(|j| j.id == id) {
            j.scenes
                .iter()
                .find(|k| {
                    matches!(j.status.as_str(), "当前" | "已结束") && !scenes.contains(k.as_str())
                })
                .map(|sid| missing_source(id, sid))
        } else if let Some(b) = s.blocks.iter().find(|b| b.id == id && b.status == "显示") {
            // A shown paragraph must rest on the same evidence it was written from.
            b.based_on.iter().find_map(|pid| {
                let now = s.items.iter().find(|p| &p.id == pid && p.status == "当前");
                let then = before_change(s, start, index, pid)
                    .and_then(|v| serde_json::from_value::<Item>(v).ok());
                match (now, then) {
                    (Some(now), Some(then)) if !crate::projection::relevant_change(&then, now) => {
                        None
                    }
                    (Some(_), Some(_)) => Some(format!(
                        "跳过 {id}，依据 {pid} 之后已改动 {}",
                        last_change(s, pid, false)
                    )),
                    _ => Some(format!("跳过 {id}，依据 {pid} 已失效")),
                }
            })
        } else {
            None
        };
        out.extend(reason.map(|r| (id.to_owned(), r)));
    }
    out
}

/// Undo restores objects one by one. Afterwards nothing may point to a missing source, a contact
/// may not vanish under live items, and a shown paragraph must match its evidence. Conflicting
/// objects keep their pre-undo state and are listed with the reason, so previews say the same.
fn settle(
    s: &mut State,
    start: &BTreeMap<String, Value>,
    applied: &[(String, String, usize)],
    change: &mut Change,
) -> Result<HashSet<String>, String> {
    let mut kept = HashSet::new();
    for _ in 0..=applied.len() {
        let touched: BTreeSet<&str> = applied
            .iter()
            .map(|(_, id, _)| id.as_str())
            .filter(|id| !kept.contains(*id))
            .collect();
        // Keeping a referenced object can resolve a restore conflict, never create one.
        let mut conflicts = removal_conflicts(s, start, &touched);
        if conflicts.is_empty() {
            conflicts = restore_conflicts(s, start, applied, &kept);
        }
        if conflicts.is_empty() {
            return Ok(kept);
        }
        for (id, reason) in conflicts {
            s.restore_object(&Diff {
                id: id.clone(),
                before: start.get(&id).cloned().unwrap_or(Value::Null),
                after: Value::Null,
            })?;
            change.skipped.push(reason);
            kept.insert(id);
        }
    }
    Err("撤销后的引用关系无法核对一致，已取消这次撤销".into())
}

pub fn purge(s: &mut State, id: &str) -> Result<(), String> {
    let deleted = |v: &str| matches!(v, "已删除" | "已忘记");
    let text = if let Some(p) = s
        .items
        .iter_mut()
        .find(|p| p.id == id && deleted(&p.status))
    {
        let text = p.text.clone();
        *p = Item {
            id: id.into(),
            status: "已彻底删除".into(),
            ..Default::default()
        };
        text
    } else if let Some(x) = s
        .scenes
        .iter_mut()
        .find(|x| x.id == id && deleted(&x.status))
    {
        let text = x.scene.clone();
        *x = Scene {
            id: id.into(),
            status: "已彻底删除".into(),
            ..Default::default()
        };
        text
    } else {
        return Err("只能彻底删除已删除或已忘记的条目和场景".into());
    };
    let mut texts = HashSet::from([text]);
    let mut redacted = HashSet::from([id.to_string()]);
    for b in &mut s.blocks {
        if b.based_on.iter().any(|k| k == id) {
            redacted.insert(b.id.clone());
            b.text.clear();
        }
    }
    for c in &s.changes {
        for d in &c.diffs {
            for value in [&d.before, &d.after] {
                if d.id == id {
                    if let Some(x) = value["text"].as_str().or_else(|| value["scene"].as_str()) {
                        texts.insert(x.into());
                    }
                }
                if value["based_on"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|v| v == id))
                {
                    redacted.insert(d.id.clone());
                }
            }
        }
    }
    for c in &mut s.changes {
        for d in &mut c.diffs {
            if redacted.contains(&d.id) {
                d.before = json!({"id":d.id,"status":"已彻底删除"});
                d.after = d.before.clone();
            }
            if d.id.starts_with('I') {
                for v in [&mut d.before, &mut d.after] {
                    if let Some(rows) = v["rows"].as_array_mut() {
                        redact_rows(rows, id)
                    }
                }
            }
        }
    }
    for v in &mut s.versions {
        for l in v.model.values_mut().flatten() {
            if l.ids.iter().any(|x| x == id) {
                l.text = "已彻底删除".into()
            }
        }
    }
    for b in &mut s.batches {
        redact_rows(&mut b.rows, id)
    }
    for r in &mut s.reads {
        if r.ids.iter().any(|v| redacted.contains(v))
            || texts
                .iter()
                .any(|t| r.query.contains(t) || r.alternatives.iter().any(|a| a.contains(t)))
        {
            r.query.clear();
            r.alternatives.clear();
        }
    }
    for text in texts {
        s.fingerprints.push(Fingerprint {
            prefix: id[..1].into(),
            digest: s.digest(&text),
            at: now(),
        })
    }
    let cid = s.id("H");
    s.changes.push(Change {
        id: cid,
        agent: "你".into(),
        at: now(),
        action: "彻底删除".into(),
        reason: "你已确认清除原文和历史副本".into(),
        diffs: vec![Diff {
            id: id.into(),
            before: Value::Null,
            after: json!({"id":id,"status":"已彻底删除"}),
        }],
        ..Default::default()
    });
    Ok(())
}
fn redact_rows(rows: &mut [Value], id: &str) {
    for row in rows {
        if row["id"] == id {
            row["text"] = json!("已彻底删除");
        }
    }
}
