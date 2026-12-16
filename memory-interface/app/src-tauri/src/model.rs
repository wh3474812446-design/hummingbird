use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

pub const PARTS: [&str; 11] = [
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
];
pub const RULES: &str = "对 Agent 的要求";
pub const SPEC: &str = "3.2";
/// Items that still count: not deleted, forgotten, purged or superseded.
pub fn in_use(status: &str) -> bool {
    matches!(status, "当前" | "存疑" | "停用" | "已过期")
}
pub fn now() -> String {
    chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Micros, false)
}
pub fn today() -> String {
    chrono::Local::now().date_naive().to_string()
}

macro_rules! record {
    ($name:ident { $($key:ident:$ty:ty),* $(,)? }) => {
        #[derive(Default,Clone,Debug,Serialize,Deserialize,PartialEq)]
        #[serde(default)]
        pub struct $name { $(pub $key:$ty,)* }
    };
}
record!(Scene {
    id: String,
    scene: String,
    judgment: String,
    kind: String,
    scope: String,
    basis: String,
    decided_by: String,
    people: Vec<String>,
    occurred: String,
    stated_at: String,
    created_at: String,
    timezone: String,
    supports: Vec<String>,
    contradicts: Vec<String>,
    replaces: String,
    session_title: String,
    agent: String,
    session: String,
    batch: String,
    spec: String,
    status: String
});
record!(Item {
    id: String,
    text: String,
    part: String,
    person: String,
    basis: String,
    scenes: Vec<String>,
    confirms: Vec<String>,
    contradicts: Vec<String>,
    derived: Vec<String>,
    changed: bool,
    people: Vec<String>,
    date: String,
    yearly: bool,
    expires_at: String,
    replaces: Vec<String>,
    pinned: bool,
    order: i64,
    status: String,
    user_at: String,
    agent: String,
    session: String,
    batch: String,
    created_at: String,
    updated_at: String,
    stated_at: String,
    spec: String,
    reads: u64
});
record!(Part {
    blocked: bool,
    limit: usize
});
record!(Stage {
    id: String,
    name: String,
    start: String,
    end: String,
    background: String,
    scenes: Vec<String>,
    agent: String,
    session: String,
    batch: String,
    user_at: String,
    created_at: String,
    updated_at: String,
    updated_by: String,
    ended_by: String,
    status: String
});
record!(Person {
    id: String,
    name: String,
    aliases: Vec<String>,
    relation: String,
    created_at: String,
    status: String,
    merged_into: String
});
record!(Block {
    id: String,
    section: String,
    text: String,
    based_on: Vec<String>,
    status: String,
    agent: String,
    updated_at: String,
    spec: String
});
record!(Line {
    text: String,
    ids: Vec<String>
});
record!(Batch {
    id: String,
    kind: String,
    source: String,
    scene: String,
    agent: String,
    session: String,
    created_at: String,
    rows: Vec<Value>,
    status: String
});
record!(Read {
    running: bool,
    error: String,
    id: String,
    at: String,
    agent: String,
    session: String,
    tool: String,
    query: String,
    alternatives: Vec<String>,
    ids: Vec<String>,
    version: usize
});
record!(Settings {
    language:String,
    onboarded: bool,
    updates: bool,
    paused: bool,
    blocked: Vec<String>,
    sensitive: Vec<String>,
    backup_dir: String,
    seen_at: String
});
record!(Change {
    id: String,
    at: String,
    agent: String,
    action: String,
    reason: String,
    write: String,
    diffs: Vec<Diff>,
    undo_of: Vec<String>,
    skipped: Vec<String>,
    undone: bool
});
record!(Diff {
    id: String,
    before: Value,
    after: Value
});
record!(Version {
    sources: Vec<String>,
    pending: BTreeMap<String,Vec<String>>,
    change: String,
    version: usize,
    at: String,
    agent: String,
    model: BTreeMap<String,Vec<Line>>
});
record!(Access {
    id: String,
    name: String,
    path: String,
    read: bool,
    write: bool,
    status: String,
    requested_at: String,
    approved_at: String
});
record!(Visit {
    spec:String,
    prompts:u64,
    attempts:u64,
    succeeded:u64,
    id: String,
    client: String,
    agent: String,
    at: String,
    opened: bool,
    wrote: bool,
    updated: bool,
    errors: Vec<String>
});
record!(Write {
    id: String,
    agent: String,
    session: String,
    batch: String,
    at: String,
    title: String,
    ids: Vec<String>,
    undone: bool
});
record!(State {
    revision: u64,
    scenes: Vec<Scene>,
    items: Vec<Item>,
    stages: Vec<Stage>,
    people: Vec<Person>,
    blocks: Vec<Block>,
    batches: Vec<Batch>,
    reads: Vec<Read>,
    parts: BTreeMap<String,Part>,
    settings: Settings,
    model: BTreeMap<String,Vec<Line>>,
    pending: BTreeMap<String,Vec<String>>,
    markers: BTreeMap<String,u64>,
    changes: Vec<Change>,
    versions: Vec<Version>,
    access: Vec<Access>,
    visits: Vec<Visit>,
    writes: Vec<Write>,
    data_dir: String,
    warning: String,
    counters: BTreeMap<String,u64>,
    uuids: BTreeMap<String,String>,
    fingerprints: Vec<Fingerprint>,
    fingerprint_key: String
});
record!(Session {
    started:bool,
    requested_sections:Vec<String>,
    timeline:String,
    id: String,
    agent: String,
    client: String,
    read: bool,
    write: bool,
    seen: HashSet<String>,
    versions: BTreeMap<String, String>,
    own: HashSet<String>,
    markers: BTreeMap<String,u64>,
    echo: HashSet<String>,
    batch: String,
    sheet: Value,
    auth: String
});
record!(Fingerprint {
    prefix: String,
    digest: String,
    at: String
});
impl State {
    pub fn id(&mut self, prefix: &str) -> String {
        let n = self.counters.entry(prefix.into()).or_default();
        *n += 1;
        let id = format!("{prefix}{n}");
        self.uuids
            .insert(id.clone(), uuid::Uuid::new_v4().to_string());
        id
    }
}
pub use crate::projection::reconcile;
