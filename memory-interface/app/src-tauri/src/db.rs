//! One SQLite transaction commits the affected records, their history and all derived state.
//! Short numbers are display handles. The stable IDs travel with the records across migrations.
use crate::model::*;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub type Rows = BTreeMap<(String, usize), Value>;
pub const LISTS: [&str; 13] = [
    "scenes",
    "items",
    "stages",
    "people",
    "blocks",
    "batches",
    "reads",
    "changes",
    "versions",
    "access",
    "visits",
    "writes",
    "fingerprints",
];
pub fn rows(s: &State) -> Rows {
    let Value::Object(mut root) = json!(s) else {
        unreachable!()
    };
    root.remove("warning");
    root.remove("data_dir");
    let mut all = Rows::new();
    for (kind, value) in root {
        match value {
            Value::Array(list) => {
                for (i, row) in list.into_iter().enumerate() {
                    all.insert((kind.clone(), i), row);
                }
            }
            other => {
                all.insert((kind, 0), other);
            }
        }
    }
    all
}
pub fn assemble(rows: Rows) -> Result<State, String> {
    let mut all = Value::Object(Default::default());
    for ((kind, _), v) in rows {
        if LISTS.contains(&kind.as_str()) {
            if all[&kind].is_null() {
                all[&kind] = json!([]);
            }
            all[&kind].as_array_mut().ok_or("数据格式异常")?.push(v);
        } else {
            all[kind] = v;
        }
    }
    serde_json::from_value(all).map_err(|e| format!("记忆库结构异常，{e}"))
}
pub fn init(db: &Connection) -> Result<(), String> {
    let version: i64 = db
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(err)?;
    if version > 1 {
        return Err("记忆库版本较新，请先升级 Hummingbird".into());
    }
    db.execute_batch(
        "PRAGMA secure_delete=ON; PRAGMA journal_mode=DELETE; PRAGMA synchronous=FULL;
        CREATE TABLE IF NOT EXISTS objects (
          kind TEXT NOT NULL, position INTEGER NOT NULL, body TEXT NOT NULL CHECK(json_valid(body)),
          PRIMARY KEY(kind,position)
        ) WITHOUT ROWID;
        CREATE TABLE IF NOT EXISTS credentials (client TEXT PRIMARY KEY, token_hash TEXT NOT NULL);
        PRAGMA user_version=1;",
    )
    .map_err(err)
}
pub fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
pub fn load(db: &Connection) -> Result<Option<State>, String> {
    let mut q = db
        .prepare("SELECT kind, position, body FROM objects ORDER BY kind, position")
        .map_err(err)?;
    let mut data = Rows::new();
    let mut cursor = q.query([]).map_err(err)?;
    while let Some(row) = cursor.next().map_err(err)? {
        data.insert(
            (row.get(0).map_err(err)?, row.get(1).map_err(err)?),
            serde_json::from_str(&row.get::<_, String>(2).map_err(err)?).map_err(err)?,
        );
    }
    if data.is_empty() {
        return Ok(None);
    }
    if !data.contains_key(&("revision".to_string(), 0)) {
        return Err("主库缺少版本记录".into());
    }
    assemble(data).map(Some)
}
pub fn persist(db: &Connection, old: Option<&State>, s: &State) -> Result<(), String> {
    let mut previous = old.map(rows).unwrap_or_default();
    let mut upsert = db
        .prepare_cached(
            "INSERT INTO objects(kind,position,body) VALUES(?1,?2,?3)
        ON CONFLICT(kind,position) DO UPDATE SET body=excluded.body",
        )
        .map_err(err)?;
    for (key, v) in rows(s) {
        if previous.remove(&key).is_some_and(|x| x == v) {
            continue;
        }
        upsert
            .execute(params![key.0, key.1, v.to_string()])
            .map_err(err)?;
    }
    for (kind, i) in previous.keys() {
        db.execute(
            "DELETE FROM objects WHERE kind=? AND position=?",
            params![kind, i],
        )
        .map_err(err)?;
    }
    Ok(())
}
