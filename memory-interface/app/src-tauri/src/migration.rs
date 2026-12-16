use crate::{agent, db, model::*};
use db::err;
use rusqlite::Connection;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
};
use uuid::Uuid;

pub fn nonempty(s: &State) -> bool {
    !(s.scenes.is_empty()
        && s.items.is_empty()
        && s.stages.is_empty()
        && s.people.is_empty()
        && s.changes.is_empty()
        && s.reads.is_empty()
        && s.versions.is_empty()
        && s.blocks.is_empty()
        && s.parts.is_empty()
        && s.access.is_empty()
        && s.fingerprints.is_empty()
        && s.batches.is_empty())
}

pub fn backup_path(s: &State) -> PathBuf {
    let dir = if s.settings.backup_dir.is_empty() {
        Path::new(&s.data_dir).join("Backups")
    } else {
        PathBuf::from(&s.settings.backup_dir)
    };
    let salt = format!(
        "{:x}",
        Sha256::digest(format!("restore-{}-{}", s.fingerprint_key, s.revision))
    );
    dir.join(format!(
        "Hummingbird-restore-{}-{}.sqlite3",
        s.revision,
        &salt[..12]
    ))
}

pub fn effects(s: &State) -> Vec<String> {
    let mut result = vec![];
    if nonempty(s) {
        result.push(format!(
            "整库替换现有的 {} 个场景、{} 条画像、{} 个阶段、{} 个联系人及历史记录",
            s.scenes.len(),
            s.items.len(),
            s.stages.len(),
            s.people.len()
        ));
        result.push(format!("替换前备份到 {}", backup_path(s).display()));
    }
    result.push("导回后，Agent 需要重新批准。".into());
    result
}

const FORMAT: &str = "Hummingbird";
const FIELDS: &[&str] = &[
    "scenes",
    "items",
    "stages",
    "people",
    "blocks",
    "batches",
    "reads",
    "changes",
    "versions",
    "writes",
    "fingerprints",
    "parts",
    "counters",
    "uuids",
    "model",
    "pending",
    "markers",
    "fingerprint_key",
];
pub fn export(s: &State, dir: &Path, format: &str) -> Result<PathBuf, String> {
    if format == "markdown" {
        return markdown(s, dir);
    }
    if format != "jsonl" {
        return Err("不支持的格式".into());
    }
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(err)?;
    let rows: Vec<_> = db::rows(s)
        .into_iter()
        .filter(|((k, _), _)| FIELDS.contains(&k.as_str()))
        .collect();
    let head = json!({"format":FORMAT,"version":1,"exported_at":now(),"app_version":env!("CARGO_PKG_VERSION"),"spec":SPEC,"rows":rows.len()});
    writeln!(tmp, "{head}").map_err(err)?;
    for ((kind, _), data) in rows {
        writeln!(tmp, "{}", json!({"type":kind,"data":data})).map_err(err)?;
    }
    tmp.as_file().sync_all().map_err(err)?;
    let path = dir.join(format!(
        "Hummingbird {} {}.jsonl",
        today(),
        &Uuid::new_v4().simple().to_string()[..8]
    ));
    tmp.persist_noclobber(&path).map_err(err)?;
    Ok(path)
}

// Bind confirmation to the actual validated content, not just its file path.
pub fn digest(state: &State) -> Result<String, String> {
    let mut digest = Sha256::new();
    serde_json::to_writer(&mut digest, state).map_err(err)?;
    Ok(format!("{:x}", digest.finalize()))
}

pub fn read(file: &Path) -> Result<State, String> {
    let mut lines = BufReader::new(File::open(file).map_err(err)?).lines();
    let header = lines.next().ok_or("第 1 行缺少迁移头")?.map_err(err)?;
    let meta: Value = serde_json::from_str(&header).map_err(|e| format!("第 1 行格式无效，{e}"))?;
    if meta["format"] != FORMAT || meta["version"] != 1 {
        return Err("第 1 行迁移格式或版本不兼容，请先升级 Hummingbird".into());
    }
    let mut numbers = BTreeMap::new();
    let mut data = db::Rows::new();
    let mut counts = BTreeMap::<String, usize>::new();
    for (i, line) in lines.enumerate() {
        let n = i + 2;
        let obj: Value = serde_json::from_str(&line.map_err(err)?)
            .map_err(|e| format!("第 {n} 行 JSON 无效，{e}"))?;
        let kind = obj["type"]
            .as_str()
            .filter(|k| FIELDS.contains(k))
            .ok_or_else(|| format!("第 {n} 行对象类型无效"))?;
        let mut normalized = obj
            .get("data")
            .ok_or_else(|| format!("第 {n} 行缺少数据"))?
            .clone();
        // First releases of format 1 predate attribution and interrupted-read metadata.
        if let Some(fields) = normalized.as_object_mut() {
            if kind == "versions" {
                fields.entry("sources").or_insert_with(|| json!([]));
            }
            if kind == "reads" {
                fields.entry("running").or_insert(json!(false));
                fields.entry("error").or_insert(json!(""));
                if fields["running"] == true {
                    fields.insert("running".into(), json!(false));
                    fields.insert("error".into(), json!("迁移时查询未完成"));
                }
            }
        }
        let row = &normalized;
        if kind == "uuids" {
            let ids = row
                .as_object()
                .ok_or_else(|| format!("第 {n} 行对象标识无效"))?;
            let mut unique = std::collections::HashSet::new();
            for value in ids.values() {
                let uuid = value
                    .as_str()
                    .and_then(|text| Uuid::parse_str(text).ok())
                    .ok_or_else(|| format!("第 {n} 行对象标识无效"))?;
                if !unique.insert(uuid) {
                    return Err(format!("第 {n} 行不同记录共用了同一标识"));
                }
            }
        }
        let prefix = match kind {
            "scenes" => Some('S'),
            "items" => Some('P'),
            "stages" => Some('J'),
            "people" => Some('C'),
            "blocks" => Some('B'),
            "changes" => Some('H'),
            "reads" => Some('R'),
            "batches" => Some('I'),
            "writes" => Some('W'),
            _ => None,
        };
        if let Some(prefix) = prefix {
            if !row["id"].as_str().is_some_and(|id| id.starts_with(prefix)) {
                return Err(format!("第 {n} 行，编号和对象类型不一致"));
            }
        }
        if kind == "markers"
            && row.as_object().is_some_and(|obj| {
                obj.values()
                    .any(|v| v.as_u64().is_none_or(|n| n > u32::MAX as u64))
            })
        {
            return Err(format!("第 {n} 行，模型修订号无效"));
        }
        if kind == "counters" {
            let counts: BTreeMap<String, u64> =
                serde_json::from_value(row.clone()).map_err(|_| format!("第 {n} 行计数无效"))?;
            if counts.iter().any(|(code, count)| {
                code.len() != 1 || !"SPJCBIRHW".contains(code.as_str()) || *count > u32::MAX as u64
            }) {
                return Err(format!("第 {n} 行，记忆编号计数无效"));
            }
        }
        let pos = counts.entry(kind.into()).or_default();
        if *pos > 0 && !db::LISTS.contains(&kind) {
            return Err(format!("第 {n} 行重复 {kind}"));
        }
        let key = (kind.to_owned(), *pos);
        let one = db::assemble(BTreeMap::from([(key.clone(), row.clone())]))
            .map_err(|e| format!("第 {n} 行，{e}"))?;
        if db::rows(&one).get(&(kind.to_owned(), 0)) != Some(row) {
            return Err(format!("第 {n} 行字段不完整"));
        }
        validate_content(row, false).map_err(|e| format!("第 {n} 行，{e}"))?;
        if let Some(id) = row["id"].as_str() {
            if numbers.insert(id.to_string(), n).is_some() {
                return Err(format!("第 {n} 行编号重复"));
            }
        }
        data.insert(key, row.clone());
        *pos += 1;
    }
    if meta["rows"].as_u64() != Some(data.len() as u64) {
        return Err(format!("第 {} 行，导出行数不匹配", data.len() + 2));
    }
    for kind in FIELDS.iter().filter(|k| !db::LISTS.contains(k)) {
        if !counts.contains_key(*kind) {
            return Err(format!("第 1 行，缺少 {kind}"));
        }
    }
    let s = db::assemble(data)?;
    if s.fingerprint_key.len() != 64 || !s.fingerprint_key.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("指纹格式错误".into());
    }
    for (id, n) in &numbers {
        let (prefix, value) = id
            .split_at_checked(1)
            .ok_or_else(|| format!("第 {n} 行，编号无效"))?;
        if !s.uuids.contains_key(id)
            || !value.parse::<u64>().is_ok_and(|v| {
                v > 0
                    && s.counters
                        .get(prefix)
                        .is_some_and(|count| *count >= v && *count < u64::MAX)
            })
        {
            return Err(format!("第 {n} 行，编号与计数不一致"));
        }
    }
    crate::editor::contacts(&s)?;
    for p in &s.items {
        let n = numbers.get(&p.id).ok_or("画像缺少编号")?;
        if p.status == "已彻底删除" {
            continue;
        }
        if p.text.trim().is_empty()
            || p.text.chars().count() > 120
            || p.scenes.is_empty() && p.derived.is_empty()
            || p.scenes
                .iter()
                .any(|id| !s.scenes.iter().any(|v| v.id == *id))
            || p.derived
                .iter()
                .any(|id| id == &p.id || !s.items.iter().any(|v| v.id == *id))
        {
            return Err(format!("第 {n} 行，条目内容或依据无效"));
        }
    }
    for block in s.blocks.iter().filter(|b| b.status == "显示") {
        let n = numbers.get(&block.id).ok_or("段落缺少编号")?;
        if block.based_on.is_empty()
            || block
                .based_on
                .iter()
                .any(|id| !s.items.iter().any(|p| p.id == *id && p.status == "当前"))
        {
            return Err(format!("第 {n} 行，心智模型段落缺少当前有效的依据"));
        }
    }
    let tmp = Connection::open_in_memory().map_err(err)?;
    db::init(&tmp)?;
    db::persist(&tmp, None, &s)?;
    db::load(&tmp)?.ok_or("未能读取导回的临时库".into())
}

fn validate_content(value: &Value, contact: bool) -> Result<(), String> {
    match value {
        Value::String(text) => agent::validate_user(text, contact)?,
        Value::Array(rows) => {
            for row in rows {
                validate_content(row, contact)?
            }
        }
        Value::Object(map) => {
            let other = contact
                || map.contains_key("aliases")
                || map
                    .get("person")
                    .and_then(Value::as_str)
                    .is_some_and(|x| !x.is_empty())
                || map
                    .get("people")
                    .and_then(Value::as_array)
                    .is_some_and(|x| !x.is_empty());
            for (key, v) in map {
                if !matches!(
                    key.as_str(),
                    "uuid" | "fingerprint_key" | "digest" | "session"
                ) {
                    validate_content(v, other)?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn markdown(s: &State, dir: &Path) -> Result<PathBuf, String> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut timeline = String::from("# 时间线\n");
    let mut stages = String::from("# 人生阶段\n");
    let mut people = String::from("# 身边的人\n");
    let mut profile = String::from("# 画像\n");
    let mut model = String::from("# 心智模型\n");
    let links = |ids: &[String]| -> String {
        ids.iter()
            .filter_map(|id| {
                let name = match id.as_bytes().first()? {
                    b'P' => "画像",
                    b'S' => "时间线",
                    b'J' => "人生阶段",
                    b'C' => "身边的人",
                    _ => return None,
                };
                Some(format!("[[{name}#{id}]]"))
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    let active: Vec<_> = s.items.iter().filter(|p| p.status == "当前").collect();
    for x in s.scenes.iter().filter(|x| x.status == "有效") {
        let refs: Vec<_> = active
            .iter()
            .filter(|p| p.scenes.contains(&x.id) || p.confirms.contains(&x.id))
            .map(|p| p.id.clone())
            .collect();
        timeline += &format!(
            "\n## {}\n\n{} · {}\n\n{}\n\n{}\n\n{}\n",
            x.id,
            if x.stated_at.is_empty() {
                &x.created_at
            } else {
                &x.stated_at
            },
            x.agent,
            x.scene,
            x.judgment,
            links(&refs)
        );
    }
    for j in s.stages.iter().filter(|j| crate::editor::live(&j.status)) {
        stages += &format!(
            "\n## {}\n\n{} · {} – {}\n\n{}\n\n{}\n",
            j.id,
            j.name,
            j.start,
            j.end,
            j.background,
            links(&j.scenes)
        );
    }
    for c in s.people.iter().filter(|c| c.status == "当前") {
        let ids = active
            .iter()
            .filter(|p| p.person == c.name || p.people.contains(&c.name))
            .map(|p| p.id.clone())
            .collect::<Vec<_>>();
        people += &format!(
            "\n## {}\n\n{} · {} {}\n\n{}\n",
            c.id,
            c.name,
            c.relation,
            c.aliases.join("、"),
            links(&ids)
        );
    }
    for p in active {
        profile += &format!(
            "\n## {}\n\n{}{} · {} {}\n\n{} {}\n",
            p.id,
            p.part,
            p.person,
            p.text,
            p.date,
            links(&p.scenes),
            links(&p.derived)
        );
    }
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
        model += &format!("\n## {name}\n");
        for row in s.model.get(name).into_iter().flatten() {
            model += &format!("\n{} {}\n", row.text, links(&row.ids));
        }
    }
    let folder = tempfile::Builder::new()
        .prefix(&format!("Hummingbird {} ", today()))
        .tempdir_in(dir)
        .map_err(err)?;
    for (name, body) in [
        ("画像", profile),
        ("时间线", timeline),
        ("人生阶段", stages),
        ("身边的人", people),
        ("心智模型", model),
    ] {
        let mut f = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(folder.path().join(format!("{name}.md")))
            .map_err(err)?;
        f.write_all(body.as_bytes())
            .and_then(|_| f.sync_all())
            .map_err(err)?;
    }
    Ok(folder.keep())
}
