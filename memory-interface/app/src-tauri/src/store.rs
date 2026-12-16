use crate::{
    agent, backup,
    db::{self, err},
    editor, history, ipc, migration,
    model::*,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
};
use uuid::Uuid;

struct Library {
    db: Connection,
    state: State,
    day: String,
}
pub struct Store {
    inner: Mutex<Library>,
    pub dir: PathBuf,
}

fn secret() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}
fn hash(token: &str) -> String {
    format!("{:x}", Sha256::digest(token.as_bytes()))
}
fn scrub(s: &State) -> State {
    let mut visible = s.clone();
    visible.fingerprint_key.clear();
    visible.fingerprints.clear();
    visible.uuids.clear();
    visible
}
fn tick(lib: &mut Library) -> Result<(), String> {
    if lib.day == today() {
        return Ok(());
    }
    let mut s = lib.state.clone();
    reconcile(&mut s, &lib.state);
    history::record(
        &mut s,
        &lib.state,
        Change {
            action: "到期复核".into(),
            agent: "App".into(),
            ..Default::default()
        },
        None,
    );
    if s != lib.state {
        lib.commit(s, None, false)?;
    }
    if !lib.state.settings.backup_dir.is_empty() {
        match backup::weekly(&lib.db, Path::new(&lib.state.settings.backup_dir)) {
            Ok(()) => lib.state.warning.clear(),
            Err(reason) => lib.state.warning = reason,
        }
    }
    lib.day = today();
    Ok(())
}
impl Library {
    fn commit(
        &mut self,
        mut s: State,
        token: Option<(&str, &str)>,
        reset: bool,
    ) -> Result<(), String> {
        s.revision = self.state.revision + 1;
        let tx = self.db.transaction().map_err(err)?;
        db::persist(&tx, Some(&self.state), &s)?;
        if reset {
            tx.execute("DELETE FROM credentials", []).map_err(err)?;
        }
        if let Some((id, plain)) = token {
            if plain.is_empty() {
                tx.execute("DELETE FROM credentials WHERE client=?", [id])
                    .map_err(err)?;
            } else {
                tx.execute(
                    "INSERT OR REPLACE INTO credentials VALUES(?,?)",
                    params![id, hash(plain)],
                )
                .map_err(err)?;
            }
            ipc::set_token(Path::new(&s.data_dir), id, plain)?;
        }
        tx.commit().map_err(err)?;
        self.state = s;
        Ok(())
    }
}
impl Store {
    pub fn open(dir: PathBuf) -> Result<Self, String> {
        if dir.is_symlink() {
            return Err("数据目录不能是符号链接".into());
        }
        fs::create_dir_all(&dir).map_err(err)?;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).map_err(err)?;
        let path = dir.join("memory.sqlite3");
        if path.is_symlink() {
            return Err("数据库不能是符号链接".into());
        }
        let file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(&path)
            .map_err(err)?;
        file.set_permissions(fs::Permissions::from_mode(0o600))
            .map_err(err)?;
        let mut db = Connection::open(path).map_err(err)?;
        db::init(&db)?;
        let mut state = if let Some(s) = db::load(&db)? {
            s
        } else {
            let mut s = State {
                fingerprint_key: secret(),
                ..Default::default()
            };
            s.settings.sensitive = agent::default_sensitive();
            reconcile(&mut s, &State::default());
            let tx = db.transaction().map_err(err)?;
            db::persist(&tx, None, &s)?;
            tx.commit().map_err(err)?;
            s
        };
        if state.settings.language.is_empty() {
            state.settings.language = "zh-CN".into();
        }
        // Interrupted reads must never be displayed as still running after restart.
        if state.reads.iter().any(|r| r.running) {
            let old = state.clone();
            for row in state.reads.iter_mut().filter(|r| r.running) {
                row.running = false;
                row.error = "上次查询被中断".into();
            }
            let tx = db.transaction().map_err(err)?;
            db::persist(&tx, Some(&old), &state)?;
            tx.commit().map_err(err)?;
        }
        state.data_dir = dir.to_str().ok_or("数据目录路径无效")?.into();
        let mut lib = Library {
            db,
            state,
            day: String::new(),
        };
        tick(&mut lib)?;
        Ok(Self {
            inner: Mutex::new(lib),
            dir,
        })
    }
    fn lock(&self) -> Result<MutexGuard<'_, Library>, String> {
        let mut g = self
            .inner
            .lock()
            .map_err(|_| "上一次写入中断，请重启后核对记忆库")?;
        tick(&mut g)?;
        Ok(g)
    }
    pub fn snapshot(&self) -> Result<State, String> {
        Ok(scrub(&self.lock()?.state))
    }
    pub fn search(&self, q: &str) -> Result<Vec<String>, String> {
        Ok(editor::search(&self.lock()?.state, q))
    }
    pub fn export_to(&self, dir: &Path, format: &str) -> Result<PathBuf, String> {
        migration::export(&self.lock()?.state, dir, format)
    }

    pub fn check_updates(
        &self,
        fetch: impl FnOnce(&str) -> Result<Option<String>, String>,
    ) -> Result<Option<String>, String> {
        let enabled = || -> Result<bool, String> {
            let lib = self.lock()?;
            Ok(lib.state.settings.onboarded && lib.state.settings.updates)
        };
        if !enabled()? {
            return Ok(None);
        }
        let Some(tag) =
            fetch("https://api.github.com/repos/wh3474812446-design/hummingbird/releases/latest")?
        else {
            return Ok(None);
        };
        let new = semver::Version::parse(tag.strip_prefix('v').unwrap_or(&tag))
            .map_err(|_| "发布版本号格式无效")?;
        let local = semver::Version::parse(env!("CARGO_PKG_VERSION")).map_err(err)?;
        Ok((enabled()? && new.cmp_precedence(&local).is_gt() && new.pre.is_empty()).then_some(tag))
    }

    pub fn maintain(&self) -> Result<(), String> {
        let mut lib = self.lock()?;
        let dir = &lib.state.settings.backup_dir;
        if !dir.is_empty() {
            if let Err(e) = backup::weekly(&lib.db, Path::new(dir)) {
                lib.state.warning = format!("每周备份失败，{e}");
                return Err(lib.state.warning.clone());
            }
            lib.state.warning.clear();
        }
        Ok(())
    }
    pub fn preview(&self, a: &Value) -> Result<Value, String> {
        let lib = self.lock()?;
        let old = &lib.state;
        if a["revision"]
            .as_u64()
            .is_some_and(|rev| rev != old.revision)
        {
            return Err("记忆库已有变化，请重新核对后保存".into());
        }
        let (effects, skipped) = match editor::field(a, "type")? {
            "restore" => {
                let incoming = migration::read(Path::new(editor::field(a, "path")?))?;
                return Ok(
                    json!({"effects":migration::effects(old),"skipped":[],"revision":old.revision,
                    "digest":migration::digest(&incoming)?}),
                );
            }
            "export" | "access" => (vec![], vec![]),
            _ => editor::edit(&mut old.clone(), old, a)?,
        };
        Ok(json!({"effects":effects,"skipped":skipped,"revision":old.revision}))
    }
    pub fn apply(&self, a: &Value) -> Result<State, String> {
        let mut lib = self.lock()?;
        let old = &lib.state;
        if a["revision"]
            .as_u64()
            .is_some_and(|rev| rev != old.revision)
        {
            return Err("记忆库已有变化，请重新核对后保存".into());
        }
        let mut s = old.clone();
        let mut credentials = None;
        let mut reset = false;
        let token;
        match editor::field(a, "type")? {
            "access" => {
                let id = editor::field(a, "id")?;
                let row = s
                    .access
                    .iter_mut()
                    .find(|x| x.id == id)
                    .ok_or("找不到该程序")?;
                let status = editor::field(a, "status")?;
                match status {
                    "已批准" | "已暂停" => {
                        if status == "已暂停" && !matches!(row.status.as_str(), "已暂停" | "已批准")
                        {
                            return Err("请先批准".into());
                        }
                        row.read = a["read"].as_bool().ok_or("缺少读权限选择")?;
                        row.write = a["write"].as_bool().ok_or("缺少写权限选择")?;
                        if !row.read && !row.write {
                            return Err("请至少选择一项权限，或直接撤销授权".into());
                        }
                        if !matches!(row.status.as_str(), "已暂停" | "已批准") {
                            row.approved_at = now();
                            token = secret();
                            credentials = Some((id, token.as_str()));
                        }
                    }
                    "已拒绝" | "已撤销" => {
                        row.requested_at = now();
                        row.read = false;
                        row.write = false;
                        credentials = Some((id, ""));
                    }
                    _ => return Err("无效的授权状态".into()),
                }
                row.status = status.into();
            }
            "export" => {
                migration::export(
                    old,
                    Path::new(editor::field(a, "path")?),
                    editor::field(a, "format")?,
                )?;
                return Ok(scrub(old));
            }
            "restore" => {
                let mut imported = migration::read(Path::new(editor::field(a, "path")?))?;
                if a["digest"] != migration::digest(&imported)? || a["revision"] != old.revision {
                    return Err("迁移文件已变化，请重新选择后核对".into());
                }
                if migration::nonempty(old) {
                    let path = migration::backup_path(old);
                    fs::create_dir_all(path.parent().ok_or("备份路径错误")?).map_err(err)?;
                    backup::backup(&lib.db, &path)?;
                }
                imported.settings = old.settings.clone();
                imported.settings.seen_at = now();
                imported.data_dir = old.data_dir.clone();
                let before = imported.clone();
                reconcile(&mut imported, &before);
                history::record(
                    &mut imported,
                    &before,
                    Change {
                        agent: "App".into(),
                        action: "导回后复核".into(),
                        ..Default::default()
                    },
                    None,
                );
                s = imported;
                reset = true;
            }
            _ => {
                editor::edit(&mut s, old, a)?;
                if old.settings.backup_dir != s.settings.backup_dir
                    && !s.settings.backup_dir.is_empty()
                {
                    let dir = Path::new(&s.settings.backup_dir);
                    tempfile::tempfile_in(dir).map_err(|e| format!("备份位置不可写，{e}"))?;
                    backup::weekly(&lib.db, dir)?;
                    s.warning.clear();
                }
            }
        }
        if s != *old || reset {
            lib.commit(s, credentials, reset)?;
        }
        Ok(scrub(&lib.state))
    }
    pub fn status(&self, client: &str) -> Result<String, String> {
        self.lock()?
            .state
            .access
            .iter()
            .find(|a| a.id == client)
            .map(|a| a.status.clone())
            .ok_or("未知程序".into())
    }
    pub fn connect(
        &self,
        client: &str,
        name: &str,
        path: &str,
        token: &str,
    ) -> Result<Session, String> {
        self.begin_connection(client, name, path, token, &mut String::new(), false)
    }
    pub fn complete_approval(
        &self,
        client: &str,
        name: &str,
        path: &str,
        token: &str,
        request: &str,
    ) -> Result<Session, String> {
        self.begin_connection(client, name, path, token, &mut request.to_owned(), true)
    }
    pub(crate) fn begin_connection(
        &self,
        client: &str,
        name: &str,
        path: &str,
        token: &str,
        request: &mut String,
        resuming: bool,
    ) -> Result<Session, String> {
        if client.is_empty() || name.is_empty() || path.is_empty() {
            return Err("无法核验发起程序".into());
        }
        let mut lib = self.lock()?;
        let mut s = lib.state.clone();
        let index = match s.access.iter().position(|x| x.id == client) {
            None => {
                s.access.push(Access {
                    id: client.into(),
                    name: name.into(),
                    path: path.into(),
                    ..Default::default()
                });
                s.access.len() - 1
            }
            Some(i) => i,
        };
        let access = &mut s.access[index];
        if access.path != path {
            return Err("发起程序不匹配".into());
        }
        if resuming
            && (request.is_empty() || *request != access.requested_at || access.status != "已批准")
        {
            return Err("用户没有批准".into());
        }
        if !matches!(access.status.as_str(), "已批准" | "已暂停") {
            if access.status != "待批准" {
                access.status = "待批准".into();
                access.requested_at = now();
                *request = access.requested_at.clone();
                lib.commit(s, None, false)?;
            } else {
                *request = access.requested_at.clone();
            }
            return Err(hummingbird_bridge::APPROVAL.into());
        }
        let expected: Option<String> = lib
            .db
            .query_row(
                "SELECT token_hash FROM credentials WHERE client=?",
                [client],
                |r| r.get(0),
            )
            .optional()
            .map_err(err)?;
        if token.is_empty() || expected.as_ref() != Some(&hash(token)) {
            return Err("令牌不匹配，请重新授权".into());
        }
        let session = Session {
            id: Uuid::new_v4().to_string(),
            agent: access.name.clone(),
            client: client.into(),
            read: access.read,
            write: access.write,
            auth: hash(token),
            ..Default::default()
        };
        s.visits.push(Visit {
            spec: SPEC.into(),
            id: session.id.clone(),
            agent: session.agent.clone(),
            client: client.into(),
            at: now(),
            ..Default::default()
        });
        lib.commit(s, None, false)?;
        Ok(session)
    }
    fn authorized<'a>(lib: &'a Library, session: &Session) -> Result<&'a Access, String> {
        let old = &lib.state;
        let access = old
            .access
            .iter()
            .find(|x| x.id == session.client)
            .ok_or("请重新批准接入")?;
        if old.settings.paused || access.status == "已暂停" {
            return Err("用户已暂停读写，不要稍后重试".into());
        }
        if access.status != "已批准"
            || !lib
                .db
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM credentials WHERE client=? AND token_hash=?)",
                    params![session.client, session.auth],
                    |r| r.get::<_, bool>(0),
                )
                .map_err(err)?
        {
            return Err("授权已失效，请重新连接".into());
        }
        Ok(access)
    }

    pub fn begin_timeline(&self, session: &mut Session, args: &Value) -> Result<String, String> {
        let mut lib = self.lock()?;
        if !Self::authorized(&lib, session)?.read {
            return Err("没有读取权限".into());
        }
        if !session.timeline.is_empty() {
            return Err("已有时间线查询正在执行".into());
        }
        let mut s = lib.state.clone();
        let id = s.id("R");
        s.reads.push(Read {
            id: id.clone(),
            session: session.id.clone(),
            agent: session.agent.clone(),
            at: now(),
            tool: "search_timeline".into(),
            running: true,
            query: agent::redact(args["query"].as_str().unwrap_or_default()),
            ..Default::default()
        });
        lib.commit(s, None, false)?;
        session.timeline = id.clone();
        Ok(id)
    }

    pub fn call(&self, session: &mut Session, tool: &str, args: Value) -> Result<Value, String> {
        let result = self.execute(session, tool, args);
        if tool == "search_timeline" && !session.timeline.is_empty() {
            let id = std::mem::take(&mut session.timeline);
            if let Err(reason) = &result {
                let mut lib = self.lock()?;
                let mut s = lib.state.clone();
                if let Some(row) = s
                    .reads
                    .iter_mut()
                    .find(|r| r.id == id && r.session == session.id && r.running)
                {
                    row.running = false;
                    row.error = reason.clone();
                    lib.commit(s, None, false)?;
                }
            }
        }
        result
    }

    fn execute(&self, session: &mut Session, tool: &str, args: Value) -> Result<Value, String> {
        let mut lib = self.lock()?;
        let old = &lib.state;
        let access = Self::authorized(&lib, session)?;
        if tool == "read_rules" {
            return ipc::rules(args);
        }
        let mut ctx = session.clone();
        ctx.read = access.read;
        ctx.write = access.write;
        let mut s = old.clone();
        let batch = args["batch"].as_str().unwrap_or_default().to_string();
        let opening = !ctx.started
            && tool == "recall"
            && ["query", "part", "person"]
                .iter()
                .all(|k| args[*k].as_str().is_none_or(|s| s.trim().is_empty()))
            && args["alternatives"].as_array().is_none_or(Vec::is_empty);
        ctx.started = true;
        let section = args["section"].as_str().unwrap_or_default().to_string();
        let prompted = tool == "update_model" && ctx.requested_sections.contains(&section);
        let rewrite = args["ops"]
            .as_array()
            .is_some_and(|ops| ops.iter().any(|op| op["op"] == "replace_section_blocks"));
        let args_preview = args["action"] == "preview";
        let result = agent::run(&mut s, &mut ctx, tool, args);
        let mut resp = match result {
            Ok(v) => v,
            Err(e) => {
                session.started = true;
                let mut rejected = old.clone();
                if let Some(v) = rejected.visits.iter_mut().find(|v| v.id == session.id) {
                    if prompted {
                        v.attempts += 1;
                    }
                    v.errors.push(e.clone());
                }
                if args_preview && tool == "tidy" {
                    return Err(e);
                }
                session.requested_sections.clear();
                lib.commit(rejected, None, false)?;
                return Err(e);
            }
        };
        if tool == "tidy" && args_preview {
            return Ok(resp);
        }
        let modifies = !matches!(tool, "recall" | "search_timeline");
        if modifies && s.changes.len() == old.changes.len() {
            reconcile(&mut s, old);
            let action = match tool {
                "update_model"
                    if rewrite
                        && resp["results"].as_array().is_some_and(|ops| {
                            ops.iter().any(|op| {
                                op["op"] == "replace_section_blocks" && op["status"] == "成功"
                            })
                        }) =>
                {
                    "整节重写"
                }
                "update_model" => "更新心智模型",
                "forget" => "忘记",
                "tidy" => "整理",
                "import" => "导入",
                "manage_stage" => "修改阶段",
                "remember" => "提取画像",
                _ => "写入场景",
            };
            let batch = if tool == "import" {
                &ctx.batch
            } else if tool == "update_model" {
                // A live conversation may continue after an import. Only link a
                // model edit to the import whose entries prompted that section.
                let sources: Vec<_> = old
                    .pending
                    .get(&section)
                    .into_iter()
                    .flatten()
                    .take(10)
                    .filter_map(|id| old.items.iter().find(|p| p.id == *id))
                    .collect();
                if !sources.is_empty() && sources.iter().all(|p| p.batch == ctx.batch) {
                    &ctx.batch
                } else {
                    ""
                }
            } else {
                &batch
            };
            history::record(
                &mut s,
                old,
                Change {
                    action: action.into(),
                    agent: ctx.agent.clone(),
                    ..Default::default()
                },
                Some((&ctx, batch)),
            );
        }
        if let Some(v) = s.visits.iter_mut().find(|v| v.id == ctx.id) {
            v.opened |= opening;
            // One prompt per affected section. A retry never inflates the success rate.
            if prompted {
                v.attempts += 1;
                if resp["advanced"] == true {
                    v.succeeded += 1;
                }
                ctx.requested_sections.retain(|name| name != &section);
            } else {
                ctx.requested_sections.clear();
            }
            if matches!(tool, "remember" | "record_scene") && ctx.read && ctx.write {
                if let Some(sections) = resp["sections"].as_array() {
                    for changed in sections {
                        if let Some(key) = changed["section"].as_str() {
                            ctx.requested_sections.push(key.to_owned());
                            v.prompts += 1;
                        }
                    }
                }
            }
            if resp["status"] == "拒收" {
                if let Some(reason) = resp["reason"].as_str() {
                    v.errors.push(reason.into());
                }
            }
            v.wrote |= s.changes.len() > old.changes.len();
            v.updated |= tool == "update_model" && s.markers != old.markers;
            if let Some(results) = resp["results"].as_array() {
                for row in results.iter().filter(|r| r["status"] == "拒收") {
                    if let Some(reason) = row["reason"].as_str() {
                        v.errors.push(reason.into())
                    }
                }
            }
        }
        if ctx.read {
            let mut counts = std::collections::BTreeMap::new();
            let since = chrono::Local::now() - chrono::Duration::days(30);
            for visit in s.visits.iter().filter(|v| {
                v.client == ctx.client
                    && chrono::DateTime::parse_from_rfc3339(&v.at).is_ok_and(|d| d >= since)
            }) {
                for reason in &visit.errors {
                    *counts.entry(reason).or_insert(0usize) += 1
                }
            }
            if let Some((reason, n)) = counts.iter().max_by_key(|(_, n)| **n) {
                if *n > 1 {
                    resp["common_rejection"] = json!({"reason":reason,"count":n});
                }
            }
        }
        if s != *old {
            lib.commit(s, None, false)?;
        }
        *session = ctx;
        Ok(resp)
    }
}
