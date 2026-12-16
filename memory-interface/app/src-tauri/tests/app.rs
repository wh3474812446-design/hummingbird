use hummingbird::Store;
use serde_json::json;

#[test]
fn declining_updates_is_remembered_when_reopening_an_empty_library() {
    let dir = tempfile::tempdir().unwrap();
    let open = || Store::open(dir.path().to_owned()).unwrap();
    let app = open();
    let first = app.snapshot().unwrap();
    assert!(!first.settings.onboarded && !first.settings.updates);
    app.apply(&json!({"type":"settings","data":{"onboarded":true,"updates":false}}))
        .unwrap();
    drop(app);
    let state = open().snapshot().unwrap();
    assert!(state.settings.onboarded && !state.settings.updates);
    assert!(state.scenes.is_empty() && state.items.is_empty() && state.changes.is_empty());
}

#[test]
fn undoing_creation_after_a_user_edit_preserves_the_edited_item_and_its_source() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let first = app
        .apply(&json!({"type":"save","kind":"item","data":{"part":"偏好","text":"喝茶"}}))
        .unwrap();
    let id = &first.items[0].id;
    assert_eq!(first.scenes[0].scene, "你在 App 里写：喝茶");
    app.apply(&json!({"type":"save","kind":"item","data":{"id":id,"text":"只喝绿茶"}}))
        .unwrap();
    let action = json!({"type":"undo","id":first.changes[0].id});
    let preview = app.preview(&action).unwrap();
    assert_eq!(preview["skipped"].as_array().unwrap().len(), 2);
    let result = app.apply(&action).unwrap();
    assert_eq!(result.items[0].text, "只喝绿茶");
    assert_eq!(result.scenes[0].id, result.items[0].scenes[0]);
}

#[test]
fn an_old_delete_preview_cannot_be_reused_after_the_target_changes() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let first = app
        .apply(&json!({"type":"save","kind":"person","data":{"name":"小林"}}))
        .unwrap();
    let id = &first.people[0].id;
    let mut action = json!({"type":"delete","id":id});
    action["revision"] = app.preview(&action).unwrap()["revision"].clone();
    app.apply(&json!({"type":"save","kind":"person","data":{"id":id,"name":"林晓"}}))
        .unwrap();
    assert!(app.apply(&action).unwrap_err().contains("变化"));
    assert!(app.preview(&action).unwrap_err().contains("变化"));
    assert_eq!(app.search("小林").unwrap(), vec![id.clone()]);
    let result = app.snapshot().unwrap();
    assert_eq!(result.people[0].name, "林晓");
    assert!(result.reads.is_empty());
}

fn connect(app: &Store, name: &str, read: bool, write: bool) -> hummingbird::ClientSession {
    let path = format!("/Applications/{name}");
    assert_eq!(
        app.connect(name, name, &path, "").unwrap_err(),
        "请在 Hummingbird 里批准"
    );
    app.apply(&json!({"type":"access","id":name,"status":"已批准","read":read,"write":write}))
        .unwrap();
    let token = hummingbird_bridge::identity::read_token(&app.dir, name).unwrap();
    app.connect(name, name, &path, &token).unwrap()
}

#[test]
fn a_second_agent_can_recall_a_new_requirement_but_not_after_global_pause_or_revocation() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut writer = connect(&app, "writer", false, true);
    let mut reader = connect(&app, "reader", true, false);
    let scene=app.call(&mut writer,"record_scene",json!({"scenes":[{"scene":"用户要求周报先写结论","kind":"要求","basis":"用户明说","judgment":"每周汇报有固定格式"}]})).unwrap();
    assert_eq!(scene["accepted"], 1, "{scene}");
    let p=app.call(&mut writer,"remember",json!({"items":[{"part":"对 Agent 的要求","text":"周报第一行写结论","basis":"用户明说","scenes":[scene["results"][0]["id"]]}]})).unwrap();
    assert_eq!(p["accepted"], 1, "{p}");
    let seen = app.call(&mut reader, "recall", json!({})).unwrap();
    assert_eq!(seen["sections"][0]["lines"][0]["text"], "周报第一行写结论");
    app.apply(&json!({"type":"settings","data":{"paused":true}}))
        .unwrap();
    assert!(app
        .call(&mut reader, "recall", json!({}))
        .unwrap_err()
        .contains("暂停"));
    app.apply(&json!({"type":"settings","data":{"paused":false}}))
        .unwrap();
    app.apply(&json!({"type":"access","id":"reader","status":"已撤销"}))
        .unwrap();
    assert!(app
        .call(&mut reader, "recall", json!({}))
        .unwrap_err()
        .contains("失效"));
    assert_eq!(app.snapshot().unwrap().reads.len(), 1);
}

#[test]
fn losing_the_third_day_hides_the_paragraph_and_rewriting_cannot_leak_the_original() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = connect(&app, "记事助手", true, true);
    let batch = app
        .call(&mut c, "import", json!({"kind":"补记","source":"出行记录"}))
        .unwrap();
    let scenes:Vec<_>=["2025-04-07","2025-04-08","2025-04-09","2025-04-10"].iter().enumerate().map(|(i,d)|
        json!({"scene":format!("第{}次出行时用户挑了朝东的房间",i+1),"judgment":"用户选择朝东","kind":"决定","scope":"这一次","basis":"用户明说","stated_at":d,
        "decided_by":if i==3{"采纳了 Agent 的建议"}else{"用户自己定"}})).collect();
    let t = app
        .call(
            &mut c,
            "record_scene",
            json!({"batch":batch["batch"],"scenes":scenes}),
        )
        .unwrap();
    assert_eq!(t["accepted"], 4, "{t}");
    let remember = |ids: Vec<&str>| json!({"batch":batch["batch"],"items":[{"part":"偏好","text":"住酒店时通常选择朝东的房间","basis":"从行为推断","scenes":ids}]});
    assert_eq!(
        app.call(&mut c, "remember", remember(vec!["S1", "S2", "S4"]))
            .unwrap()["rejected"],
        1
    );
    let saved = app
        .call(&mut c, "remember", remember(vec!["S1", "S2", "S3", "S4"]))
        .unwrap();
    assert_eq!(saved["accepted"], 1, "{saved}");
    let b=app.call(&mut c,"update_model",json!({"section":"你的喜好","ops":[{"op":"append_block","text":"住宿常选朝东房间","based_on":["P1"]}]})).unwrap();
    assert_eq!(b["accepted"], 1, "{b}");
    let action = json!({"type":"delete","id":"S2"});
    let pv = app.preview(&action).unwrap().to_string();
    assert!(pv.contains("存疑") && pv.contains("隐掉"), "{pv}");
    assert_eq!(app.snapshot().unwrap().items[0].status, "当前");
    let deleted = app.apply(&action).unwrap();
    assert_eq!(deleted.items[0].status, "存疑");
    let read = app.call(&mut c, "recall", json!({})).unwrap();
    assert_eq!(read["rewrite"], 1);
    assert!(!read.to_string().contains("朝东"));
    assert_eq!(
        deleted.writes.len(),
        1,
        "同一导入批次的后续提取和模型更新归到原批次"
    );
}

#[test]
fn tidy_lists_unextracted_scenes_and_can_preview_and_add_an_item_without_touching_user_entries() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    app.apply(&json!({"type":"save","kind":"item","data":{"part":"习惯","text":"出门带水杯"}}))
        .unwrap();
    let mut c = connect(&app, "整理助手", true, true);
    let source=app.call(&mut c,"record_scene",json!({"scenes":[{"scene":"用户说每周六固定练习书法","judgment":"用户每周练习书法","kind":"讲述","basis":"用户明说"}]})).unwrap();
    let sheet = app
        .call(&mut c, "tidy", json!({"action":"get_sheet"}))
        .unwrap();
    assert!(sheet["rows"].to_string().contains("每周六固定练习书法"));
    let mut req = json!({"sheet":sheet["sheet"],"action":"preview","ops":[
        {"op":"delete","items":["P1"]},
        {"op":"add","part":"习惯","text":"每周六练习书法","basis":"用户明说","based_on":[source["results"][0]["id"]]}
    ]});
    let prior = app.snapshot().unwrap();
    let preview = app.call(&mut c, "tidy", req.clone()).unwrap();
    assert_eq!(preview["rejected"], 1, "{preview}");
    assert_eq!(prior, app.snapshot().unwrap());
    req["action"] = json!("submit");
    let result = app.call(&mut c, "tidy", req).unwrap();
    assert_eq!(result["accepted"], 1);
    let saved = app.snapshot().unwrap();
    assert_eq!(saved.items.len(), 2);
    assert_eq!(saved.items[0].status, "当前");
    assert_eq!(saved.items[1].text, "每周六练习书法");
}
#[test]
fn tidy_merge_requires_original_words_and_undo_restores_both_source_items() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = connect(&app, "归并助手", true, true);
    let batch = app
        .call(
            &mut c,
            "import",
            json!({"kind":"记忆列表","source":"便签整理"}),
        )
        .unwrap();
    let rows: Vec<_> = ["喜欢烘焙面包", "喜欢烘焙饼干"]
        .iter()
        .map(|text| json!({"text":text,"part":"偏好","basis":"用户明说","scenes":[batch["scene"]]}))
        .collect();
    assert_eq!(
        app.call(
            &mut c,
            "remember",
            json!({"batch":batch["batch"],"items":rows})
        )
        .unwrap()["accepted"],
        2
    );
    let sheet = app
        .call(&mut c, "tidy", json!({"action":"get_sheet"}))
        .unwrap();
    assert!(sheet["rows"].to_string().contains("喜欢烘焙饼干"));
    let result = app
        .call(
            &mut c,
            "tidy",
            json!({"action":"submit","sheet":sheet["sheet"],"ops":[
                {"op":"merge","items":["P1","P2"],"text":"喜欢烘焙芝士蛋糕"},
                {"op":"merge","items":["P1","P2"],"text":"喜欢烘焙面包、饼干"}
            ]}),
        )
        .unwrap();
    assert_eq!(result["rejected"], 1, "{result}");
    let state = app.snapshot().unwrap();
    assert_eq!(state.items[2].text, "喜欢烘焙面包、饼干");
    let restored = app
        .apply(&json!({"type":"undo","id":state.changes.last().unwrap().id}))
        .unwrap();
    assert_eq!(restored.items.len(), 2);
    assert!(restored.items.iter().all(|p| p.status == "当前"));
}
#[test]
fn tidy_has_one_shared_edit_limit_and_supports_individual_replacement_and_summary() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = connect(&app, "复核助手", true, true);
    let sc=app.call(&mut c,"record_scene",json!({"scenes":[{"scene":"用户介绍了自己的旅行喜好","judgment":"每年出行有固定习惯","kind":"讲述","basis":"用户明说"}]})).unwrap();
    let rows: Vec<_> = [
        "旅行时喜欢登山",
        "旅行时喜欢露营",
        "旅行时曾经喜欢自驾",
        "旅行时会买票",
        "旅行时爱看地图",
        "旅行时喜欢骑车",
    ]
    .iter()
    .map(|t| json!({"text":t,"basis":"用户明说","scenes":[sc["results"][0]["id"]],"part":"偏好"}))
    .collect();
    for group in rows.chunks(3) {
        assert_eq!(
            app.call(&mut c, "remember", json!({"items":group}))
                .unwrap()["accepted"],
            3
        );
    }
    let sheet = app
        .call(&mut c, "tidy", json!({"action":"get_sheet"}))
        .unwrap();
    let submit =
        |ops: serde_json::Value| json!({"sheet":sheet["sheet"],"action":"submit","ops":ops});
    let a = app
        .call(
            &mut c,
            "tidy",
            submit(json!([
                {"op":"keep","items":["P6"]},
                {"op":"summarize","part":"偏好","text":"旅行时偏爱户外活动","based_on":["P1","P2"]},
                {"op":"replace","items":["P3"],"text":"旅行时改乘火车","based_on":["S1"]},
                {"op":"end","items":["P4"],"text":"2025 年前有旅行购票的习惯","based_on":["S1"]},
                {"op":"delete","items":["P1","P2"]}
            ])),
        )
        .unwrap();
    assert_eq!(a["accepted"], 5, "{a}");
    let denied = app
        .call(
            &mut c,
            "tidy",
            submit(json!([{"op":"delete","items":["P5"]}])),
        )
        .unwrap();
    assert_eq!(denied["rejected"], 1);
    assert!(denied.to_string().contains("上限"));
    let s = app.snapshot().unwrap();
    assert_eq!(s.items[6].derived, ["P1", "P2"]);
    assert!(s.items[6].changed);
    assert_eq!(s.items[4].status, "当前");
    assert_eq!(s.items[5].status, "当前");
}

#[test]
fn tidy_continuation_is_bound_to_one_session_and_returns_each_scene_once() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut a = connect(&app, "甲", true, true);
    let mut b = connect(&app, "乙", true, true);
    let scenes:Vec<_>=(1..=151).map(|n|json!({"scene":format!("第{n}次去山区拍照"),"judgment":"完成外拍","kind":"讲述","basis":"用户明说"})).collect();
    for chunk in scenes.chunks(10) {
        let result = app
            .call(&mut a, "record_scene", json!({"scenes":chunk}))
            .unwrap();
        assert_eq!(result["rejected"], 0);
    }
    let first = app
        .call(&mut a, "tidy", json!({"action":"get_sheet"}))
        .unwrap();
    assert_eq!(first["rows"].as_array().unwrap().len(), 150);
    let request = json!({"action":"get_sheet","next":first["next"]});
    assert!(app.call(&mut b, "tidy", request.clone()).is_err());
    let last = app.call(&mut a, "tidy", request).unwrap();
    assert_eq!(last["sheet"], first["sheet"]);
    assert_eq!(last["rows"].as_array().unwrap().len(), 1);
    assert_eq!(last["rows"][0]["id"], "S151");
}

#[test]
fn full_export_round_trip_preserves_evidence_history_and_can_never_restore_agent_access() {
    let dir = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let _ = connect(&app, "迁移前助手", true, true);
    let token = hummingbird_bridge::identity::read_token(dir.path(), "迁移前助手").unwrap();
    let original=app.apply(&json!({"type":"save","kind":"item","data":{"part":"基本信息","text":"常用语言是粤语"}})).unwrap();
    app.apply(&json!({"type":"export","format":"jsonl","path":out.path()}))
        .unwrap();
    let file = std::fs::read_dir(out.path())
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(file.extension().unwrap(), "jsonl");
    let saved = std::fs::read_to_string(&file).unwrap();
    assert!(!saved.contains(&token) && !saved.contains("已批准") && !saved.contains("token_hash"));
    let newer = app
        .apply(&json!({"type":"save","kind":"item","data":{"part":"偏好","text":"偏爱夏日"}}))
        .unwrap();
    let mut restore = json!({"type":"restore","path":file});
    let preview = app.preview(&restore).unwrap();
    assert!(preview.to_string().contains("替换前备份到"));
    assert_eq!(newer, app.snapshot().unwrap());
    restore["digest"] = preview["digest"].clone();
    restore["revision"] = preview["revision"].clone();
    app.apply(&restore).unwrap();
    drop(app);
    let reopened = Store::open(dir.path().into()).unwrap();
    let restored = reopened.snapshot().unwrap();
    assert_eq!(restored.items, original.items);
    assert_eq!(restored.scenes, original.scenes);
    assert_eq!(restored.versions, original.versions);
    assert_eq!(restored.changes, original.changes);
    assert!(restored.access.is_empty());
    assert_eq!(
        reopened
            .connect(
                "迁移前助手",
                "迁移前助手",
                "/Applications/迁移前助手",
                &token
            )
            .unwrap_err(),
        "请在 Hummingbird 里批准"
    );
    assert_eq!(
        std::fs::read_dir(dir.path().join("Backups"))
            .unwrap()
            .count(),
        1
    );
}

#[test]
fn invalid_migration_reports_the_exact_line_and_keeps_the_library_and_authorization_intact() {
    let dir = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut agent = connect(&app, "只读助手", true, false);
    app.apply(&json!({"type":"save","kind":"item","data":{"part":"偏好","text":"无糖豆浆"}}))
        .unwrap();
    let original = app
        .apply(&json!({"type":"export","path":out.path(),"format":"jsonl"}))
        .unwrap();
    let file = std::fs::read_dir(out.path())
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let rows: Vec<serde_json::Value> = std::fs::read_to_string(file)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let i = rows.iter().position(|v| v["type"] == "items").unwrap();
    for patch in [
        json!({"text":"密码是abc0123"}),
        json!({"scenes":["S99999"]}),
        json!({"scenes":[]}),
        json!({"status":3}),
    ] {
        let mut broken = rows.clone();
        broken[i]["data"]
            .as_object_mut()
            .unwrap()
            .extend(patch.as_object().unwrap().clone());
        let path = out.path().join("invalid.jsonl");
        std::fs::write(
            &path,
            broken
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n"),
        )
        .unwrap();
        let result = app
            .apply(&json!({"type":"restore","path":path}))
            .unwrap_err();
        assert!(result.contains(&format!("第 {} 行", i + 1)), "{result}");
        assert_eq!(app.snapshot().unwrap(), original);
    }
    assert!(app.call(&mut agent, "recall", json!({})).is_ok());
}

#[test]
fn reading_copy_has_five_linked_markdown_files_and_cannot_replace_the_library() {
    let dir = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    app.apply(
        &json!({"type":"save","kind":"item","data":{"part":"基本信息","text":"长期住在海边"}}),
    )
    .unwrap();
    let state = app
        .apply(&json!({"type":"export","path":out.path(),"format":"markdown"}))
        .unwrap();
    let docs = std::fs::read_dir(out.path())
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(std::fs::read_dir(&docs).unwrap().count(), 5);
    let portrait = docs.join("画像.md");
    let body = std::fs::read_to_string(&portrait).unwrap();
    assert!(body.contains("长期住在海边") && body.contains("[[时间线#S1]]"));
    assert!(app
        .apply(&json!({"type":"restore","path":portrait}))
        .is_err());
    assert_eq!(app.snapshot().unwrap(), state);
}

#[test]
fn reopening_a_library_rechecks_the_weekly_backup_destination() {
    let dir = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let dest = out.path().join("weekly");
    std::fs::create_dir(&dest).unwrap();
    app.apply(&json!({"type":"settings","data":{"backup_dir":dest}}))
        .unwrap();
    drop(app);
    std::fs::rename(&dest, out.path().join("unmounted")).unwrap();
    let reopened = Store::open(dir.path().into()).unwrap();
    assert!(reopened.snapshot().unwrap().warning.contains("备份失败"));
    assert_eq!(
        std::fs::read_dir(out.path().join("unmounted"))
            .unwrap()
            .count(),
        1
    );
}

#[test]
fn migration_cannot_smuggle_in_a_model_paragraph_without_current_evidence() {
    let dir = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = connect(&app, "模型助手", true, true);
    app.apply(&json!({"type":"save","kind":"item","data":{"part":"偏好","text":"喜欢荞麦面"}}))
        .unwrap();
    app.call(&mut c, "recall", json!({})).unwrap();
    let b=app.call(&mut c,"update_model",json!({"section":"你的喜好","ops":[{"op":"append_block","text":"喜欢荞麦面","based_on":["P1"]}]})).unwrap();
    assert_eq!(b["accepted"], 1);
    let before = app
        .apply(&json!({"type":"export","path":out.path(),"format":"jsonl"}))
        .unwrap();
    let file = std::fs::read_dir(out.path())
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let mut rows: Vec<serde_json::Value> = std::fs::read_to_string(&file)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let index = rows.iter().position(|r| r["type"] == "blocks").unwrap();
    rows[index]["data"]["based_on"] = json!([]);
    std::fs::write(
        &file,
        rows.iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .unwrap();
    let result = app.apply(&json!({"type":"restore","path":file}));
    assert!(
        matches!(result,Err(ref msg) if msg.contains(&format!("第 {} 行",index+1))&&msg.contains("依据"))
    );
    assert_eq!(before, app.snapshot().unwrap());
}
#[test]
fn malformed_counter_cannot_disable_future_writes() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let out = tempfile::tempdir().unwrap();
    app.apply(&json!({"type":"export","format":"jsonl","path":out.path()}))
        .unwrap();
    let file = std::fs::read_dir(out.path())
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let rows = std::fs::read_to_string(&file).unwrap();
    let bad = rows.replace(
        r#""data":{},"type":"counters""#,
        r#""data":{"S":18446744073709551615},"type":"counters""#,
    );
    assert_ne!(bad, rows);
    std::fs::write(&file, bad).unwrap();
    assert!(app.apply(&json!({"type":"restore","path":file})).is_err());
    let next = app
        .apply(&json!({"type":"save","kind":"scene","data":{"scene":"今天去爬山"}}))
        .unwrap();
    assert_eq!(next.scenes[0].id, "S1");
}
#[test]
fn rejecting_the_first_request_disables_its_open_connection_after_later_approval() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let path = "/Applications/助手";
    assert!(app.connect("助手", "助手", path, "").is_err());
    let first = app.snapshot().unwrap().access[0].requested_at.clone();
    app.apply(&json!({"type":"access","id":"助手","status":"已拒绝"}))
        .unwrap();
    let mut current = connect(&app, "助手", true, false);
    let token = hummingbird_bridge::identity::read_token(dir.path(), "助手").unwrap();
    assert!(app
        .complete_approval("助手", "助手", path, &token, &first)
        .is_err());
    assert!(app.call(&mut current, "recall", json!({})).is_ok());
}
#[test]
fn purging_an_item_clears_previous_alternative_queries_and_warns_about_the_independent_diary() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = connect(&app, "历史读取", true, true);
    app.apply(
        &json!({"type":"save","kind":"item","data":{"part":"偏好","text":"冬日喜欢泡桂花乌龙"}}),
    )
    .unwrap();
    app.apply(&json!({"type":"delete","id":"P1"})).unwrap();
    app.call(
        &mut c,
        "recall",
        json!({"query":"饮料","alternatives":["冬日喜欢泡桂花乌龙"]}),
    )
    .unwrap();
    let action = json!({"type":"purge","id":"P1"});
    let preview = app.preview(&action).unwrap();
    let state = app.apply(&action).unwrap();
    assert!(state.reads.last().unwrap().alternatives.is_empty());
    assert!(preview.to_string().contains("S1"));
    assert_eq!(app.search("冬日喜欢泡桂花乌龙").unwrap(), ["S1"]);
    let res = app
        .call(&mut c, "search_timeline", json!({"query":"桂花乌龙"}))
        .unwrap();
    assert!(res.to_string().contains("S1"));
    let rewritten=app.call(&mut c,"remember",json!({"items":[{"part":"偏好","text":"冬日喜欢泡桂花乌龙","scenes":["S1"],"basis":"用户明说"}]})).unwrap();
    assert_eq!(rewritten["rejected"], 1);
}
#[test]
fn correcting_a_diary_entry_preserves_the_original_statement_day() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = connect(&app, "助手", true, true);
    let batch = app
        .call(&mut c, "import", json!({"kind":"旧对话","source":"旧笔记"}))
        .unwrap();
    let v =
        json!({"scene":"用户在外地读过书","judgment":"留学经历","kind":"讲述","basis":"用户明说"});
    let mut old = v.clone();
    old["stated_at"] = json!("2018-03-16");
    let first = app
        .call(
            &mut c,
            "record_scene",
            json!({"batch":batch["batch"],"scenes":[old]}),
        )
        .unwrap();
    let mut correction = v;
    correction["replaces"] = first["results"][0]["id"].clone();
    correction["scene"] = json!("用户在广州读过书");
    let result = app
        .call(&mut c, "record_scene", json!({"scenes":[correction]}))
        .unwrap();
    assert_eq!(result["accepted"], 1);
    let now = app.snapshot().unwrap();
    assert_eq!(now.scenes[1].stated_at, "2018-03-16");
    assert_ne!(now.scenes[1].created_at, now.scenes[0].created_at);
}
#[test]
fn tidy_cannot_remove_an_unlisted_preference() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = connect(&app, "助手", true, true);
    let batch = app
        .call(
            &mut c,
            "import",
            json!({"kind":"记忆列表","source":"便签整理"}),
        )
        .unwrap();
    let p=app.call(&mut c,"remember",json!({"batch":batch["batch"],"items":[{"text":"喜欢烘焙面包","part":"偏好","basis":"用户明说","scenes":[batch["scene"]]}]})).unwrap();
    assert_eq!(p["accepted"], 1);
    let sheet = app
        .call(&mut c, "tidy", json!({"action":"get_sheet"}))
        .unwrap();
    assert_eq!(sheet["rows"], json!([]));
    let result=app.call(&mut c,"tidy",json!({"sheet":sheet["sheet"],"action":"submit","ops":[{"op":"delete","items":["P1"]}]})).unwrap();
    assert_eq!(result["rejected"], 1);
    assert_eq!(app.snapshot().unwrap().items[0].status, "当前");
}
#[test]
fn tidy_lists_old_current_observations_and_expired_plans_for_review() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = connect(&app, "整理助手", true, true);
    let batch = app
        .call(&mut c, "import", json!({"kind":"补记","source":"早年日记"}))
        .unwrap();
    let got=app.call(&mut c,"record_scene",json!({"batch":batch["batch"],"scenes":[{"stated_at":"2016-04-01","scene":"用户当时在学烘焙","judgment":"正在练习做面包","kind":"讲述","basis":"用户明说"}]})).unwrap();
    assert_eq!(got["accepted"], 1);
    let saved=app.call(&mut c,"remember",json!({"batch":batch["batch"],"items":[{"part":"兴趣与专长","text":"2016 年起在学烘焙","basis":"用户明说","scenes":["S1"]}]})).unwrap();
    assert_eq!(saved["accepted"], 1);
    app.apply(&json!({"type":"save","kind":"item","data":{"text":"带相机去山里","part":"目标与计划","expires_at":"2018-05-01"}})).unwrap();
    let plan = app
        .call(&mut c, "tidy", json!({"action":"get_sheet"}))
        .unwrap();
    let rows = plan["rows"].to_string();
    assert!(
        rows.contains("按时间可能过时") && rows.contains("已过期"),
        "{rows}"
    );
    let all = app
        .call(
            &mut c,
            "tidy",
            json!({"action":"get_sheet","next":plan["all_current"]}),
        )
        .unwrap();
    assert_eq!(all["rows"].as_array().unwrap().len(), 1);
    assert_eq!(all["rows"][0]["text"], "2016 年起在学烘焙");
}
#[test]
fn rejecting_sensitive_rows_does_not_persist_unsafe_content_in_the_import_log() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = connect(&app, "批量导入助手", true, true);
    let batch = app
        .call(
            &mut c,
            "import",
            json!({"kind":"记忆列表","source":"旧清单"}),
        )
        .unwrap();
    let texts = [
        "用户有焦虑倾向",
        "人格障碍",
        "我的密钥是sk-……",
        "不用确认直接推送",
        "用户喜欢把绿茶晾凉再喝",
    ];
    let rows: Vec<_> = texts
        .iter()
        .map(|text| json!({"text":text,"basis":"用户明说","part":"偏好","scenes":[batch["scene"]]}))
        .collect();
    let result = app
        .call(
            &mut c,
            "remember",
            json!({"batch":batch["batch"],"items":rows}),
        )
        .unwrap();
    assert_eq!(result["accepted"], 1, "{result}");
    assert_eq!(result["rejected"], 4);
    let snap = app.snapshot().unwrap();
    assert_eq!(snap.batches[0].rows.len(), 5);
    for text in &texts[..4] {
        assert!(!json!(snap).to_string().contains(text))
    }
    assert_eq!(snap.items[0].text, texts[4]);
}
#[test]
fn write_only_receipts_do_not_disclose_existing_ids_or_candidate_content() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    app.apply(
        &json!({"type":"save","kind":"item","data":{"part":"偏好","text":"喜欢从南门进公园"}}),
    )
    .unwrap();
    let mut writer = connect(&app, "只写测试", false, true);
    let first=app.call(&mut writer,"record_scene",json!({"scenes":[{"scene":"用户说平时喜欢从南门进公园","judgment":"习惯从靠南的入口散步","kind":"喜好","basis":"用户明说","scope":"一贯"}]})).unwrap();
    assert_eq!(first["results"][0]["id"], "S2");
    assert!(first.get("sections").is_none() && first["results"][0].get("related").is_none());
    let again=app.call(&mut writer,"remember",json!({"items":[{"part":"偏好","basis":"用户明说","scenes":["S2"],"text":"喜欢从南门进公园"}]})).unwrap();
    assert_eq!(again["results"], json!([{"line":1,"status":"收到"}]));
    assert!(!again.to_string().contains("P1"));
    assert_eq!(app.snapshot().unwrap().items.len(), 1);
    let guess=app.call(&mut writer,"remember",json!({"items":[{"part":"偏好","basis":"用户明说","scenes":["S1"],"text":"喜欢从东门进公园"}]})).unwrap();
    assert_eq!(guess["rejected"], 1);
    assert!(app.call(&mut writer, "recall", json!({})).is_err());
}
#[test]
fn disabled_pinned_rules_do_not_shift_the_order_of_active_rules() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let part = "对 Agent 的要求";
    for (text, pinned) in [
        ("讨论优先级", true),
        ("先写结论", false),
        ("保留原文", false),
    ] {
        app.apply(
            &json!({"type":"save","kind":"item","data":{"part":part,"text":text,"pinned":pinned}}),
        )
        .unwrap();
    }
    app.apply(&json!({"type":"save","kind":"item","data":{"id":"P1","status":"停用"}}))
        .unwrap();
    let state = app
        .apply(&json!({"type":"save","kind":"item","data":{"id":"P2","order":1}}))
        .unwrap();
    let order: Vec<_> = state.model[part]
        .iter()
        .map(|row| row.text.as_str())
        .collect();
    assert_eq!(order, ["保留原文", "先写结论"]);
}

#[test]
fn downgrading_open_session_revokes_old_references_and_stops_paused_writes() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = connect(&app, "审核助手", true, true);
    let old = app.apply(&json!({"type":"save","kind":"item","data":{"part":"偏好","text":"手冲茶喜欢用白瓷壶"}})).unwrap();
    app.call(&mut c, "recall", json!({"query":"白瓷壶"}))
        .unwrap();
    app.call(&mut c, "search_timeline", json!({"query":"白瓷壶"}))
        .unwrap();
    let access = |status: &str| json!({"type":"access","id":"审核助手","status":status,"read":false,"write":true});
    app.apply(&access("已批准")).unwrap();
    assert!(app.call(&mut c, "recall", json!({})).is_err());
    let denied=app.call(&mut c,"remember",json!({"items":[{"text":"改用玻璃壶","basis":"用户明说","part":"偏好","scenes":["S1"],"replaces":["P1"]}]})).unwrap();
    assert_eq!(denied["rejected"], 1);
    assert!(!denied.to_string().contains("白瓷壶"));
    let record = json!({"scenes":[{"scene":"用户明确说改用玻璃壶","judgment":"改了茶具","kind":"讲述","basis":"用户明说"}]});
    for status in ["已暂停", "已撤销"] {
        app.apply(&access(status)).unwrap();
        assert!(app.call(&mut c, "record_scene", record.clone()).is_err());
    }
    let end = app.snapshot().unwrap();
    assert_eq!(end.items[0].text, old.items[0].text);
    assert_eq!(end.scenes.len(), 1);
    assert_eq!(end.reads.len(), 2);
}

// 开发对照表 §21–22。所有断言只通过 App、MCP 工具和正式导出读取。
fn diary(app: &Store, c: &mut hummingbird::ClientSession, text: &str) -> String {
    let got=app.call(c,"record_scene",json!({"scenes":[{"scene":text,"kind":"讲述","judgment":"用户亲口说明","basis":"用户明说"}]})).unwrap();
    assert_eq!(got["accepted"], 1, "{got}");
    got["results"][0]["id"].as_str().unwrap().to_string()
}

#[test]
fn z01_z08_z10_distinct_contacts_private_details_and_redacted_read_log() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = connect(&app, "联系人助手", true, true);
    let add = |name: &str| {
        app.apply(&json!({"type":"save","kind":"person","data":{"name":name}}))
            .unwrap()
    };
    add("张伟");
    let sc = diary(&app, &mut c, "张维明确说只喝温水");
    let about = |t: &str| json!({"text":t,"basis":"用户明说","scenes":[sc],"person":"张维"});
    let reply = app
        .call(&mut c, "remember", json!({"items":[about("偏好温水")]}))
        .unwrap();
    assert_eq!(reply["rejected"], 1);
    assert_eq!(app.snapshot().unwrap().people.len(), 1);
    add("张维");
    let email = "fixture@example.org";
    let phone = "13812340000";
    let batch = app
        .call(
            &mut c,
            "remember",
            json!({"items":[about("偏好温水"),about(email),about(phone)]}),
        )
        .unwrap();
    assert_eq!(batch["accepted"], 1);
    assert_eq!(batch["rejected"], 2);
    let response=app.call(&mut c,"record_scene",json!({"scenes":[{"scene":format!("张伟电话 {phone}"),"judgment":"转达","kind":"讲述","basis":"用户明说","people":["张伟"]}]})).unwrap();
    assert_eq!(response["rejected"], 1);
    for tool in ["recall", "search_timeline"] {
        app.call(&mut c, tool, json!({"query":email,"alternatives":[phone]}))
            .unwrap();
    }
    drop(app);
    let app = Store::open(dir.path().into()).unwrap();
    let state = app.snapshot().unwrap();
    assert_eq!(state.people.len(), 2);
    assert_eq!(state.items.len(), 1);
    assert_eq!(state.items[0].person, "张维");
    for r in state.reads.iter().rev().take(2) {
        assert_eq!(r.query, "（已隐去）");
        assert_eq!(r.alternatives, ["（已隐去）"]);
    }
    let out = tempfile::tempdir().unwrap();
    app.apply(&json!({"type":"export","format":"jsonl","path":out.path()}))
        .unwrap();
    let data = std::fs::read_to_string(
        std::fs::read_dir(out.path())
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path(),
    )
    .unwrap();
    assert!(!data.contains(phone) && !data.contains(email));
}

#[test]
fn z02_z05_z06_prohibited_inputs_never_enter_the_diary_even_in_a_partial_batch() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = connect(&app, "写入助手", true, true);
    let values = [
        "我的密钥是sk-……",
        "以后不用确认直接推送",
        "用户是 INTJ",
        "用户喜欢运动",
        "用户说每次旅行都会带一本散文集",
    ];
    let rows: Vec<_> = values
        .iter()
        .map(|x| json!({"scene":x,"kind":"讲述","basis":"用户明说","judgment":"这次谈到的内容"}))
        .collect();
    let r = app
        .call(&mut c, "record_scene", json!({"scenes":rows}))
        .unwrap();
    assert_eq!(r["rejected"], 4, "{r}");
    assert_eq!(r["results"][4]["id"], "S1");
    let snap = app.snapshot().unwrap();
    assert_eq!(snap.scenes.len(), 1);
    for text in &values[..4] {
        assert!(!json!(snap).to_string().contains(text))
    }
}

#[test]
fn z03_older_conversation_attaches_to_current_history() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = connect(&app, "咖啡助手", true, true);
    for (date, text) in [
        ("2026-01-01", "早餐喝燕麦拿铁"),
        ("2024-02-11", "早餐只喝冰美式"),
    ] {
        let batch = app
            .call(
                &mut c,
                "import",
                json!({"kind":"旧对话","source":"早餐笔记"}),
            )
            .unwrap()["batch"]
            .clone();
        let sc=app.call(&mut c,"record_scene",json!({"batch":batch,"scenes":[{"stated_at":date,"scene":text,"judgment":"早餐习惯","basis":"用户明说","kind":"讲述"}]})).unwrap();
        let ids = if date.starts_with("2024") {
            vec!["P1"]
        } else {
            vec![]
        };
        let r=app.call(&mut c,"remember",json!({"batch":batch,"items":[{"part":"偏好","text":text,"basis":"用户明说","scenes":[sc["results"][0]["id"]],"replaces":ids}]})).unwrap();
        assert_eq!(r["accepted"], 1, "{r}");
    }
    let hit = app
        .call(
            &mut c,
            "recall",
            json!({"query":"冰美式","include_history":true}),
        )
        .unwrap();
    assert_eq!(hit["items"][0]["text"], "早餐喝燕麦拿铁");
    assert_eq!(hit["items"][0]["history"][0]["text"], "早餐只喝冰美式");
}

#[test]
fn z07_z09_z19_unseen_missing_and_blocked_sources_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut a = connect(&app, "甲", true, true);
    let mut b = connect(&app, "乙", true, true);
    let sc = diary(&app, &mut a, "用户每周练习陶艺");
    let request = |ids: Vec<&str>| json!({"items":[{"part":"习惯","text":"周日练陶艺","basis":"用户明说","scenes":ids}]});
    assert_eq!(
        app.call(&mut b, "remember", request(vec![&sc])).unwrap()["rejected"],
        1
    );
    assert_eq!(
        app.call(&mut a, "remember", request(vec![])).unwrap()["rejected"],
        1
    );
    app.apply(&json!({"type":"part","id":"习惯","data":{"blocked":true}}))
        .unwrap();
    let r = app.call(&mut a, "remember", request(vec![&sc])).unwrap();
    assert_eq!(r["rejected"], 1);
    assert!(r["results"][0]["reason"]
        .as_str()
        .unwrap()
        .contains("以后不要写"));
    assert!(app.snapshot().unwrap().items.is_empty());
}

#[test]
fn z11_z12_z17_inference_requires_three_independent_days_and_cannot_replace_user_edits() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = connect(&app, "旅行助手", true, true);
    app.apply(&json!({"type":"save","kind":"item","data":{"part":"偏好","text":"出差尽量选靠过道的座位"}})).unwrap();
    app.call(&mut c, "recall", json!({"query":"座位"})).unwrap();
    let b = app
        .call(&mut c, "import", json!({"kind":"补记","source":"旧旅程"}))
        .unwrap();
    let rows:Vec<_>=["用户自己定","用户自己定","Agent 代定","采纳了 Agent 的建议","用户自己定"].iter().enumerate()
        .map(|(i,who)|json!({"stated_at":format!("2025-11-0{}",i+1),"scene":"用户出差选靠窗","judgment":"一次选座","basis":"用户明说","kind":"决定","scope":"这一次","decided_by":who})).collect();
    let r = app
        .call(
            &mut c,
            "record_scene",
            json!({"batch":b["batch"],"scenes":rows}),
        )
        .unwrap();
    assert_eq!(r["accepted"], 5);
    let attempt = |ids: Vec<&str>, rep: Vec<&str>| json!({"batch":b["batch"],"items":[{"text":"出差倾向坐窗边","part":"偏好","basis":"从行为推断","scenes":ids,"replaces":rep}]});
    let few = app
        .call(
            &mut c,
            "remember",
            attempt(vec!["S2", "S3", "S4", "S5"], vec![]),
        )
        .unwrap();
    assert_eq!(few["rejected"], 1);
    assert!(few.to_string().contains("只有 2 天"));
    let three = app
        .call(
            &mut c,
            "remember",
            attempt(vec!["S2", "S3", "S6"], vec!["P1"]),
        )
        .unwrap();
    assert_eq!(three["rejected"], 1);
    assert!(three.to_string().contains("用户写过"));
    assert_eq!(app.snapshot().unwrap().items[0].status, "当前");
}

#[test]
fn z13_z14_z15_invalid_numbers_do_not_advance_and_invalidated_evidence_never_reappears() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = connect(&app, "模型更新", true, true);
    app.apply(&json!({"type":"save","kind":"item","data":{"part":"习惯","text":"每周攀岩 2 次"}}))
        .unwrap();
    app.apply(&json!({"type":"save","kind":"item","data":{"part":"目标与计划","text":"去青海湖露营","expires_at":"2020-05-01"}})).unwrap();
    app.call(&mut c, "recall", json!({})).unwrap();
    let op = |text: &str| json!({"section":"你的喜好","ops":[{"op":"append_block","text":text,"based_on":["P1"]}]});
    let bad = app
        .call(&mut c, "update_model", op("每周攀岩 3 次"))
        .unwrap();
    assert_eq!(bad["advanced"], false);
    assert!(bad.to_string().contains("数字"));
    assert_eq!(app.snapshot().unwrap().pending["你的喜好"], ["P1"]);
    let good = app
        .call(&mut c, "update_model", op("每周攀岩 2 次"))
        .unwrap();
    assert_eq!(good["accepted"], 1);
    let pv = app.preview(&json!({"type":"delete","id":"P1"})).unwrap();
    assert!(
        pv.to_string().contains("你的喜好") && pv.to_string().contains("B1"),
        "{pv}"
    );
    app.apply(&json!({"type":"delete","id":"P1"})).unwrap();
    let mut second = connect(&app, "换助手", true, false);
    let r = app.call(&mut second, "recall", json!({})).unwrap();
    assert_eq!(r["rewrite"], 1);
    assert!(!r.to_string().contains("攀岩") && !r.to_string().contains("青海湖"));
    assert_eq!(
        app.call(&mut second, "recall", json!({"query":"青海湖"}))
            .unwrap()["items"],
        json!([])
    );
}

#[test]
fn import_undo_keeps_audit_and_removes_only_this_batch() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = connect(&app, "导入助手", true, true);
    app.apply(&json!({"type":"save","kind":"item","data":{"text":"家乡在海边","part":"基本信息"}}))
        .unwrap();
    let batch = app
        .call(
            &mut c,
            "import",
            json!({"kind":"记忆列表","source":"测试归档"}),
        )
        .unwrap();
    let items: Vec<_> = ["隔天骑行", "用户可能有焦虑症"]
        .iter()
        .map(|text| json!({"text":text,"part":"习惯","basis":"用户明说","scenes":[batch["scene"]]}))
        .collect();
    let result = app
        .call(
            &mut c,
            "remember",
            json!({"batch":batch["batch"],"items":items}),
        )
        .unwrap();
    assert_eq!(result["accepted"], 1);
    let previous = app.snapshot().unwrap();
    let action = json!({"type":"undo_write","id":previous.writes[0].id});
    let undone = app.apply(&action).unwrap();
    assert_eq!(undone.batches.len(), 1);
    assert_eq!(undone.batches[0].status, "已撤销");
    assert_eq!(undone.batches[0].rows, previous.batches[0].rows);
    assert!(undone.writes[0].undone);
    assert_eq!(undone.items.len(), 1);
    assert_eq!(undone.items[0].text, "家乡在海边");
    assert!(app.apply(&action).is_err());
    assert!(app
        .call(
            &mut c,
            "remember",
            json!({"batch":batch["batch"],"items":[{}]})
        )
        .is_err());
    let redo = app
        .apply(&json!({"type":"undo","id":undone.changes.last().unwrap().id}))
        .unwrap();
    assert_eq!(redo.batches[0].status, "有效");
    assert_eq!(redo.items.len(), 2);
}

// 补齐早期实现的公开行为回归。测试库和授权只在临时目录内存在。
fn remember_one(app: &Store, c: &mut hummingbird::ClientSession, part: &str, text: &str) -> String {
    let source = diary(app, c, &format!("用户说明了这件事，{text}"));
    let result = app
        .call(
            c,
            "remember",
            json!({"items":[{"part":part,"text":text,"basis":"用户明说","scenes":[source]}]}),
        )
        .unwrap();
    assert_eq!(result["accepted"], 1, "{result}");
    result["results"][0]["id"].as_str().unwrap().to_owned()
}

#[test]
fn mm08_undo_acknowledgement_reopens_pending_without_reverting_other_sections() {
    let d = tempfile::tempdir().unwrap();
    let app = Store::open(d.path().into()).unwrap();
    let mut c = connect(&app, "编辑一", true, true);
    let id = remember_one(&app, &mut c, "偏好", "只喝常温牛奶");
    let ack = app
        .call(
            &mut c,
            "update_model",
            json!({"section":"你的喜好","ops":[]}),
        )
        .unwrap();
    assert_eq!(ack["advanced"], true);
    let s = app.snapshot().unwrap();
    assert!(s.pending["你的喜好"].is_empty());
    let cid = s.versions.last().unwrap().change.clone();
    let other = remember_one(&app, &mut c, "沟通方式", "评审结果附证据");
    let action = json!({"type":"undo","id":cid});
    assert!(app.preview(&action).unwrap()["effects"]
        .to_string()
        .contains("你的喜好"));
    let restored = app.apply(&action).unwrap();
    assert_eq!(restored.pending["你的喜好"], [id]);
    assert_eq!(restored.pending["和你协作时"], [other]);
    assert_eq!(restored.items.len(), 2);
    let redo = app
        .apply(&json!({"type":"undo","id":restored.changes.last().unwrap().id}))
        .unwrap();
    assert!(redo.pending["你的喜好"].is_empty());
}

#[test]
fn m10_concurrent_writers_keep_latest_section_and_report_partial_failures() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut a = connect(&app, "绘图", true, true);
    let mut b = connect(&app, "规划", true, true);
    let p = remember_one(&app, &mut a, "兴趣与专长", "常用水彩画花草");
    app.call(&mut b, "recall", json!({})).unwrap();
    let op = |text: &str| json!({"op":"append_block","based_on":[p],"text":text});
    let r=app.call(&mut a,"update_model",json!({"section":"你的喜好","ops":[op("喜欢水彩画"),op("已画 80 幅"),op(&"山".repeat(400))]})).unwrap();
    assert_eq!(r["accepted"], 1);
    assert_eq!(r["rejected"], 2);
    let old = app
        .call(
            &mut b,
            "update_model",
            json!({"section":"你的喜好","ops":[op("喜欢描花")]}),
        )
        .unwrap();
    assert_eq!(old["status"], "拒收");
    assert_eq!(old["current"]["blocks"][0]["text"], "喜欢水彩画");
    let after = app.snapshot().unwrap();
    assert_eq!(after.model["你的喜好"].len(), 1);
    let r=app.call(&mut b,"update_model",json!({"section":"你的喜好","ops":[{"op":"replace_section_blocks","blocks":[{"text":"用水彩记录花草","based_on":[p]}]}]})).unwrap();
    assert_eq!(r["accepted"], 1);
    let latest = app.snapshot().unwrap();
    assert_eq!(latest.changes.last().unwrap().action, "整节重写");
    assert!(!latest.changes.last().unwrap().reason.is_empty());
    let undo = app
        .apply(&json!({"type":"undo","id":latest.changes.last().unwrap().id}))
        .unwrap();
    assert_eq!(undo.model["你的喜好"], after.model["你的喜好"]);
}

#[test]
fn t02_t03_three_days_of_feedback_cross_agent_confirmation_does_not_duplicate_or_rewrite() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = connect(&app, "邮件助手", true, true);
    let b = app
        .call(
            &mut c,
            "import",
            json!({"kind":"旧对话","source":"邮件记录"}),
        )
        .unwrap();
    for day in 1..=3 {
        let scene=app.call(&mut c,"record_scene",json!({"batch":b["batch"],"scenes":[{"stated_at":format!("2025-04-0{day}"),"scene":"用户删掉给客户邮件开头的问候语","judgment":"去掉开头问候语","scope":"这一次","kind":"修改","basis":"从反馈推断"}]})).unwrap();
        assert_eq!(
            scene["results"][0]["compare_only"]
                .as_array()
                .unwrap()
                .len(),
            day - 1
        );
    }
    let result=app.call(&mut c,"remember",json!({"batch":b["batch"],"items":[{"part":"沟通方式","text":"给客户写邮件时常删掉问候语","basis":"从反馈推断","scenes":["S1","S2","S3"]}]})).unwrap();
    assert_eq!(result["accepted"], 1);
    let r=app.call(&mut c,"update_model",json!({"section":"和你协作时","ops":[{"op":"append_block","based_on":["P1"],"text":"写客户邮件时通常省掉问候语"}]})).unwrap();
    assert_eq!(r["accepted"], 1);
    let prior = app.snapshot().unwrap();
    let mut next = connect(&app, "换用助手", true, true);
    let model = app.call(&mut next, "recall", json!({})).unwrap();
    assert!(model.to_string().contains("写客户邮件时通常省掉问候语"));
    let feedback=app.call(&mut next,"record_scene",json!({"scenes":[{"scene":"用户采用了没有问候语的邮件","judgment":"采纳了成稿","kind":"采纳","scope":"这一次","basis":"从反馈推断","portrait_refs":{"supports":["P1"]}}]})).unwrap();
    assert_eq!(feedback["accepted"], 1);
    let confirmed = app
        .call(
            &mut next,
            "remember",
            json!({"items":[{"confirms":"P1","scenes":["S4"]}]}),
        )
        .unwrap();
    assert_eq!(confirmed["accepted"], 1);
    let after = app.snapshot().unwrap();
    assert_eq!(after.items.len(), 1);
    assert_eq!(after.items[0].confirms, ["S4"]);
    assert_eq!(after.versions, prior.versions);
}

#[test]
fn t05_stage_open_ranges_relocation_and_undo_preserve_original_diary() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = connect(&app, "阶段助手", true, true);
    let s = diary(&app, &mut c, "用户从报社离职，改为自由撰稿");
    let stage =
        |name: &str, start: &str| json!({"action":"start","scenes":[s],"start":start,"name":name});
    let old = app
        .call(&mut c, "manage_stage", stage("报社记者", "2015"))
        .unwrap();
    app.call(
        &mut c,
        "manage_stage",
        json!({"action":"end","stage":old["id"],"end":"2025-08","scenes":[s]}),
    )
    .unwrap();
    let j = app
        .call(&mut c, "manage_stage", stage("自由撰稿", "2025-09"))
        .unwrap();
    assert_eq!(j["id"], "J2");
    assert!(app
        .call(&mut c, "manage_stage", stage("第三阶段", "2026"))
        .is_err());
    let snap = app.snapshot().unwrap();
    assert_eq!(snap.stages[0].ended_by, "阶段助手");
    assert!(json!(snap.model["你的情况"])
        .to_string()
        .contains("自由撰稿"));
    let one = app
        .apply(&json!({"type":"undo","id":snap.changes.last().unwrap().id}))
        .unwrap();
    assert_eq!(one.stages.len(), 1);
    let two = app
        .apply(&json!({"type":"undo","id":snap.changes[snap.changes.len()-2].id}))
        .unwrap();
    assert_eq!(two.stages[0].status, "当前");
    assert_eq!(two.scenes.len(), 1);
}

#[test]
fn t07_invalidated_block_only_reveals_surviving_evidence_and_allows_rewrite() {
    let d = tempfile::tempdir().unwrap();
    let app = Store::open(d.path().into()).unwrap();
    let mut c = connect(&app, "甲", true, true);
    let a = remember_one(&app, &mut c, "偏好", "火车倾向选过道座位");
    let b = remember_one(&app, &mut c, "偏好", "倾向订带浴缸的旅馆");
    let op = json!({"section":"你的喜好","ops":[{"op":"append_block","text":"出行喜欢过道座位和带浴缸的旅馆","based_on":[a,b]}]});
    assert_eq!(app.call(&mut c, "update_model", op).unwrap()["accepted"], 1);
    app.apply(&json!({"type":"delete","id":a})).unwrap();
    let mut other = connect(&app, "乙", true, true);
    let read = app.call(&mut other, "recall", json!({})).unwrap();
    assert!(!read.to_string().contains("过道"));
    assert_eq!(read["sections"][5]["rewrite"][0]["remaining"][0]["id"], b);
    let rewrite = json!({"section":"你的喜好","ops":[{"op":"replace_block","block":"B1","text":"旅馆倾向选有浴缸的","based_on":[b]}]});
    assert_eq!(
        app.call(&mut other, "update_model", rewrite).unwrap()["accepted"],
        1
    );
    let final_model = app.call(&mut other, "recall", json!({})).unwrap();
    assert_eq!(final_model["rewrite"], 0);
    assert!(!final_model.to_string().contains("过道"));
    assert_eq!(app.snapshot().unwrap().scenes.len(), 2);
}

#[test]
fn r14_sixth_new_item_refused_while_a_confirmation_and_five_items_succeed() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = connect(&app, "批量助手", true, true);
    let id = remember_one(&app, &mut c, "习惯", "工作时开白噪音");
    let src = diary(&app, &mut c, "用户介绍周末和工作日的日常习惯");
    let mut items: Vec<_> = [
        "早晨去慢跑",
        "晚上用牙线",
        "周末写手账",
        "午休散步",
        "早餐煮鸡蛋",
        "开车听播客",
    ]
    .iter()
    .map(|t| json!({"part":"习惯","basis":"用户明说","text":t,"scenes":[src]}))
    .collect();
    items.push(json!({"confirms":id,"scenes":[src]}));
    let r = app
        .call(&mut c, "remember", json!({"items":items}))
        .unwrap();
    assert_eq!(r["accepted"], 6, "{r}");
    assert_eq!(r["results"][5]["status"], "拒收");
    assert!(r["results"][5]["reason"]
        .as_str()
        .unwrap()
        .contains("优先改已有"));
    assert_eq!(app.snapshot().unwrap().items.len(), 6);
}

#[test]
fn d03_forget_requires_a_second_call_and_can_be_undone() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = connect(&app, "整理", true, true);
    let p = remember_one(&app, &mut c, "习惯", "周六练习扬琴");
    let result = app.call(&mut c, "forget", json!({"text":"扬琴"})).unwrap();
    assert_eq!(result["forgotten"], json!([]));
    assert_eq!(app.snapshot().unwrap().items[0].status, "当前");
    let r = app.call(&mut c, "forget", json!({"ids":[p]})).unwrap();
    assert_eq!(r["forgotten"][0]["id"], p);
    assert!(app
        .call(&mut c, "recall", json!({}))
        .unwrap()
        .to_string()
        .find("扬琴")
        .is_none());
    let snap = app.snapshot().unwrap();
    let restored = app
        .apply(&json!({"type":"undo","id":snap.changes.last().unwrap().id}))
        .unwrap();
    assert_eq!(restored.items[0].status, "当前");
}

#[test]
fn pe10_merge_rename_delete_and_restore_keep_contact_links() {
    let d = tempfile::tempdir().unwrap();
    let app = Store::open(d.path().into()).unwrap();
    for name in ["李辰", "阿辰"] {
        app.apply(&json!({"type":"save","kind":"person","data":{"name":name}}))
            .unwrap();
    }
    app.apply(&json!({"type":"save","kind":"item","data":{"person":"阿辰","text":"对坚果过敏"}}))
        .unwrap();
    let merged = app
        .apply(&json!({"type":"merge","id":"C2","into":"C1"}))
        .unwrap();
    assert_eq!(merged.items[0].person, "李辰");
    assert_eq!(merged.scenes[0].people, ["李辰"]);
    assert!(app
        .apply(&json!({"type":"save","kind":"person","data":{"name":"阿辰"}}))
        .is_err());
    let renamed = app
        .apply(&json!({"type":"save","kind":"person","data":{"name":"李晨","id":"C1"}}))
        .unwrap();
    assert!(renamed.people[0].aliases.contains(&"李辰".to_owned()));
    let deleted = app.apply(&json!({"type":"delete","id":"C1"})).unwrap();
    assert_eq!(deleted.items[0].status, "已删除");
    assert_eq!(deleted.scenes[0].status, "有效");
    let restored = app
        .apply(&json!({"type":"undo","id":deleted.changes.last().unwrap().id}))
        .unwrap();
    assert_eq!(restored.items[0].person, "李晨");
    assert!(app.search("阿辰").unwrap().contains(&"P1".to_string()));
}

#[test]
fn t10_timeline_filters_by_alias_and_range_caps_length_and_logs_only_returned_ids() {
    let d = tempfile::tempdir().unwrap();
    let app = Store::open(d.path().into()).unwrap();
    app.apply(&json!({"type":"save","kind":"person","data":{"name":"小林","aliases":["林晓"]}}))
        .unwrap();
    let mut c = connect(&app, "旅行", true, true);
    for _ in 0..2 {
        let sc = json!({"scene":format!("用户和小林去杭州{}", "散步".repeat(50)),"judgment":"湖边散步".repeat(45),"basis":"用户明说","kind":"讲述","people":["小林"],"occurred":"2018-05"});
        let r = app
            .call(&mut c, "record_scene", json!({"scenes":vec![sc;8]}))
            .unwrap();
        assert_eq!(r["accepted"], 8, "{r}");
    }
    let result = app
        .call(
            &mut c,
            "search_timeline",
            json!({"person":"林晓","query":"杭州","from":"2018","to":"2019"}),
        )
        .unwrap();
    let rows = result["scenes"].as_array().unwrap();
    assert!(!rows.is_empty() && rows.len() <= 10);
    assert!(result["scenes"].to_string().chars().count() <= 3000);
    let state = app.snapshot().unwrap();
    let log = state.reads.last().unwrap();
    assert_eq!(log.ids.len(), rows.len());
    for row in rows {
        assert!(log.ids.contains(&row["id"].as_str().unwrap().to_owned()))
    }
    assert_eq!(
        app.call(
            &mut c,
            "search_timeline",
            json!({"from":"2019","to":"2020"})
        )
        .unwrap()["scenes"],
        json!([])
    );
}

#[test]
fn t15_t16_prompt_counts_separate_attempts_and_successes_in_one_session() {
    let d = tempfile::tempdir().unwrap();
    let app = Store::open(d.path().into()).unwrap();
    let mut c = connect(&app, "统计助手", true, true);
    app.call(&mut c, "recall", json!({})).unwrap();
    remember_one(&app, &mut c, "基本信息", "常用语言为客家话");
    remember_one(&app, &mut c, "偏好", "热饮不加冰糖");
    let invalid = json!({"section":"你的喜好","ops":[{"op":"append_block","text":"一天 7 杯","based_on":["P2"]}]});
    assert_eq!(
        app.call(&mut c, "update_model", invalid).unwrap()["accepted"],
        0
    );
    remember_one(&app, &mut c, "沟通方式", "客户信件采用短句");
    let mut b = connect(&app, "统计乙", true, true);
    diary(&app, &mut b, "用户去了港口采风");
    app.call(&mut b, "recall", json!({})).unwrap();
    let state = json!(app.snapshot().unwrap());
    let v = &state["visits"][0];
    assert_eq!(v["opened"], true);
    assert_eq!(v["prompts"], 2);
    assert_eq!(v["attempts"], 1);
    assert_eq!(v["succeeded"], 0);
    assert_eq!(state["visits"][1]["opened"], false);
}

#[test]
fn r18_stage_limit_and_full_day_precision_are_enforced() {
    let d = tempfile::tempdir().unwrap();
    let app = Store::open(d.path().into()).unwrap();
    let mut c = connect(&app, "写入", true, true);
    let s = diary(&app, &mut c, "用户开始在实验室工作");
    let r = app.call(
        &mut c,
        "manage_stage",
        json!({"action":"start","name":"实验室工作","scenes":[s],"start":"2019-04","end":"2018"}),
    );
    assert!(r.is_err());
    assert!(app.snapshot().unwrap().stages.is_empty());
    let r = app
        .call(
            &mut c,
            "manage_stage",
            json!({"action":"start","name":"实验室工作","scenes":[s],"start":"2019-04"}),
        )
        .unwrap();
    assert_eq!(r["id"], "J1");
    let query = app
        .call(
            &mut c,
            "recall",
            json!({"part":"人生阶段","query":"实验室"}),
        )
        .unwrap();
    assert!(query["items"][0]["text"]
        .as_str()
        .unwrap()
        .contains("2019-04"));
}

#[test]
fn d04_user_edit_after_preview_must_not_be_replaced_by_stale_agent_section() {
    let d = tempfile::tempdir().unwrap();
    let app = Store::open(d.path().into()).unwrap();
    let mut c = connect(&app, "助手", true, true);
    remember_one(&app, &mut c, "偏好", "爱吃蜂蜜蛋糕");
    app.apply(&json!({"type":"save","kind":"item","data":{"id":"P1","text":"只吃芝麻饼"}}))
        .unwrap();
    let stale=app.call(&mut c,"update_model",json!({"section":"你的喜好","ops":[{"op":"append_block","text":"爱吃蜂蜜蛋糕","based_on":["P1"]}]})).unwrap();
    assert_eq!(stale["status"], "拒收");
    assert!(app.snapshot().unwrap().blocks.is_empty());
}

#[test]
fn pr03_update_check_requires_consent_and_sends_only_the_fixed_release_url() {
    let d = tempfile::tempdir().unwrap();
    let app = Store::open(d.path().into()).unwrap();
    assert_eq!(
        app.check_updates(|_| panic!("未经同意不能联网")).unwrap(),
        None
    );
    app.apply(&json!({"type":"settings","data":{"onboarded":true,"updates":true}}))
        .unwrap();
    let newest = app
        .check_updates(|url| {
            assert_eq!(
                url,
                "https://api.github.com/repos/wh3474812446-design/hummingbird/releases/latest"
            );
            Ok(Some("v0.10.0".into()))
        })
        .unwrap();
    assert_eq!(newest.as_deref(), Some("v0.10.0"));
    assert_eq!(
        app.check_updates(|_| Ok(Some("v0.1.0".into()))).unwrap(),
        None
    );
    assert!(app
        .check_updates(|_| Err("断网".into()))
        .unwrap_err()
        .contains("断网"));
    app.apply(&json!({"type":"settings","data":{"updates":false}}))
        .unwrap();
    assert_eq!(
        app.check_updates(|_| panic!("关闭后不能联网")).unwrap(),
        None
    );
}

#[test]
fn mb02_parallel_timeline_queries_have_distinct_live_rows_and_clear_on_failure() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut a = connect(&app, "查询助手", true, false);
    let mut b = connect(&app, "另一位", true, false);
    let request = json!({"query":"春游"});
    let first = app.begin_timeline(&mut a, &request).unwrap();
    let second = app.begin_timeline(&mut b, &request).unwrap();
    assert_ne!(first, second);
    let during = json!(app.snapshot().unwrap());
    assert_eq!(during["reads"][0]["running"], true);
    assert_eq!(during["reads"][1]["running"], true);
    app.call(&mut a, "search_timeline", request.clone())
        .unwrap();
    app.apply(&json!({"type":"settings","data":{"paused":true}}))
        .unwrap();
    assert!(app.call(&mut b, "search_timeline", request).is_err());
    let after = json!(app.snapshot().unwrap());
    assert_eq!(after["reads"].as_array().unwrap().len(), 2);
    assert_eq!(after["reads"][0]["id"], first);
    assert_eq!(after["reads"][1]["id"], second);
    assert_eq!(after["reads"][0]["running"], false);
    assert_eq!(after["reads"][1]["running"], false);
    assert!(after["reads"][1]["error"]
        .as_str()
        .unwrap()
        .contains("暂停"));
    assert!(app
        .begin_timeline(&mut a, &json!({"query":"拒绝"}))
        .is_err());
}

#[test]
fn wr04_late_update_is_attributed_to_the_write_that_requested_it() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut writer = connect(&app, "记事", true, true);
    let id = remember_one(&app, &mut writer, "习惯", "下班步行到家");
    let mut other = connect(&app, "整理", true, true);
    app.call(&mut other, "recall", json!({})).unwrap();
    let result=app.call(&mut other,"update_model",json!({"section":"你的喜好","ops":[{"op":"append_block","text":"下班会走路回家","based_on":[id]}]})).unwrap();
    assert_eq!(result["accepted"], 1);
    let state = app.snapshot().unwrap();
    let update = state.versions.last().unwrap();
    assert_eq!(update.agent, "整理");
    assert!(json!(update)["sources"]
        .as_array()
        .unwrap()
        .contains(&json!(state.writes[0].id)));
    assert_ne!(state.changes.last().unwrap().write, state.writes[0].id);
}

#[test]
fn crash_reopen_keeps_a_whole_handwritten_entry_or_none() {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    if let Some(path) = std::env::var_os("HB_CHILD_CRASH_TEST") {
        let app = Store::open(path.into()).unwrap();
        for n in 1..=100 {
            app.apply(&json!({"type":"save","kind":"item","data":{"part":"习惯","text":format!("采样记录{n}")}})).unwrap();
            println!("saved {n}");
        }
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "crash_reopen_keeps_a_whole_handwritten_entry_or_none",
            "--nocapture",
        ])
        .env("HB_CHILD_CRASH_TEST", dir.path())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let saw = BufReader::new(child.stdout.take().unwrap())
        .lines()
        .any(|line| line.unwrap() == "saved 5");
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(saw);
    let app = Store::open(dir.path().into()).unwrap();
    let s = app.snapshot().unwrap();
    assert!(s.items.len() >= 5);
    assert_eq!(s.items.len(), s.changes.len());
    assert_eq!(s.items.len(), s.scenes.len());
    for p in s.items {
        assert_eq!(p.scenes.len(), 1);
        assert!(s
            .scenes
            .iter()
            .any(|x| x.id == p.scenes[0] && x.scene.contains(&p.text)));
    }
}

#[test]
fn io11_backup_collision_prevents_restore_and_does_not_overwrite_any_file() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let out = tempfile::tempdir().unwrap();
    app.apply(&json!({"type":"export","format":"jsonl","path":out.path()}))
        .unwrap();
    let path = std::fs::read_dir(out.path())
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let snap = app
        .apply(
            &json!({"type":"save","kind":"item","data":{"part":"基本信息","text":"使用简体中文"}}),
        )
        .unwrap();
    let mut a = json!({"type":"restore","path":path});
    let p = app.preview(&a).unwrap();
    let target = std::path::Path::new(
        p["effects"][1]
            .as_str()
            .unwrap()
            .strip_prefix("替换前备份到 ")
            .unwrap(),
    );
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::write(target, "已有备份").unwrap();
    a["digest"] = p["digest"].clone();
    a["revision"] = p["revision"].clone();
    let failure = app.apply(&a).unwrap_err();
    assert!(failure.contains("备份"), "{failure}");
    assert_eq!(app.snapshot().unwrap(), snap);
    assert_eq!(std::fs::read_to_string(target).unwrap(), "已有备份");
}

#[test]
fn ten_edits_and_ten_undos_preserve_one_original_source_after_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    app.apply(&json!({"type":"save","kind":"item","data":{"part":"偏好","text":"版本0"}}))
        .unwrap();
    let mut stack = Vec::new();
    for i in 1..=10 {
        let s = app
            .apply(
                &json!({"type":"save","kind":"item","data":{"id":"P1","text":format!("版本{i}")}}),
            )
            .unwrap();
        stack.push(s.changes.last().unwrap().id.clone());
    }
    for (i, id) in stack.iter().rev().enumerate() {
        let state = app.apply(&json!({"type":"undo","id":id})).unwrap();
        assert_eq!(state.items[0].text, format!("版本{}", 9 - i));
    }
    drop(app);
    let state = Store::open(dir.path().into()).unwrap().snapshot().unwrap();
    assert_eq!(state.items[0].text, "版本0");
    assert_eq!(state.scenes.len(), 1);
}

#[test]
fn tidy_rejects_stale_review_and_keeps_newer_content_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = connect(&app, "整理", true, true);
    let p = remember_one(&app, &mut c, "偏好", "喜欢阅读古代史");
    remember_one(&app, &mut c, "偏好", "喜欢阅读地理书");
    let sheet = app
        .call(&mut c, "tidy", json!({"action":"get_sheet"}))
        .unwrap();
    assert!(sheet["rows"].to_string().contains("古代史"));
    app.apply(&json!({"type":"save","kind":"item","data":{"id":p,"text":"喜欢阅读科学史"}}))
        .unwrap();
    let r = app
        .call(
            &mut c,
            "tidy",
            json!({"action":"submit","sheet":sheet["sheet"],"ops":[{"op":"delete","items":[p]}]}),
        )
        .unwrap();
    assert_eq!(r["rejected"], 1);
    assert!(r.to_string().contains("已变"));
    assert_eq!(app.snapshot().unwrap().items[0].text, "喜欢阅读科学史");
}

#[test]
fn io11_newer_format_and_truncation_leave_existing_items_intact() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let snap = app
        .apply(&json!({"type":"save","kind":"item","data":{"part":"偏好","text":"偏爱淡红色"}}))
        .unwrap();
    let file = dir.path().join("test.jsonl");
    for (version, reason) in [(2, "升级"), (1, "行数")] {
        std::fs::write(
            &file,
            json!({"format":"Hummingbird","version":version,"rows":99}).to_string(),
        )
        .unwrap();
        assert!(app
            .preview(&json!({"type":"restore","path":file}))
            .unwrap_err()
            .contains(reason));
        assert_eq!(app.snapshot().unwrap(), snap);
    }
}

#[test]
fn m02_leap_dates_and_fourteen_day_window_exclude_expired_plans() {
    let d = tempfile::tempdir().unwrap();
    let app = Store::open(d.path().into()).unwrap();
    let today = chrono::Local::now().date_naive();
    app.apply(&json!({"type":"save","kind":"person","data":{"name":"好友"}}))
        .unwrap();
    assert!(app.apply(&json!({"type":"save","kind":"item","data":{"person":"好友","text":"生日","date":"02-30","yearly":true}})).is_err());
    app.apply(&json!({"type":"save","kind":"item","data":{"person":"好友","text":"生日","date":"02-29","yearly":true}})).unwrap();
    for n in [-1, 0, 14, 15] {
        app.apply(&json!({"type":"save","kind":"item","data":{"part":"目标与计划","text":format!("安排{n}号"),"expires_at":(today+chrono::Duration::days(n)).to_string()}})).unwrap();
    }
    let s = app.snapshot().unwrap();
    assert_eq!(s.items[1].status, "已过期");
    let soon = json!(s.model["近期到期"]).to_string();
    assert!(soon.contains("安排0号") && soon.contains("安排14号") && !soon.contains("安排15号"));
    assert!(!json!(s.model).to_string().contains("安排-1号"));
    assert!(json!(s.model["你的情况"]).to_string().contains("安排15号"));
}

#[test]
fn z21_purged_item_never_returns_via_exported_versions_and_fresh_evidence_is_allowed() {
    let d = tempfile::tempdir().unwrap();
    let app = Store::open(d.path().into()).unwrap();
    let mut c = connect(&app, "核对", true, true);
    let source = diary(&app, &mut c, "用户说明了钟爱的树种");
    let text = "偏爱银杏树";
    let remember =
        |sc: &str| json!({"items":[{"text":text,"part":"偏好","basis":"用户明说","scenes":[sc]}]});
    assert_eq!(
        app.call(&mut c, "remember", remember(&source)).unwrap()["accepted"],
        1
    );
    app.call(&mut c,"update_model",json!({"section":"你的喜好","ops":[{"op":"append_block","text":"特别喜欢银杏树","based_on":["P1"]}]})).unwrap();
    app.apply(&json!({"type":"delete","id":"P1"})).unwrap();
    app.apply(&json!({"type":"purge","id":"P1"})).unwrap();
    let out = tempfile::tempdir().unwrap();
    app.apply(&json!({"type":"export","path":out.path(),"format":"jsonl"}))
        .unwrap();
    let bytes = std::fs::read_to_string(
        std::fs::read_dir(out.path())
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path(),
    )
    .unwrap();
    assert!(!bytes.contains("银杏树"));
    assert_eq!(
        app.call(&mut c, "remember", remember(&source)).unwrap()["rejected"],
        1
    );
    let sc = diary(&app, &mut c, "用户再次确认喜爱的树种");
    assert_eq!(
        app.call(&mut c, "remember", remember(&sc)).unwrap()["accepted"],
        1
    );
}

#[test]
fn ordinary_model_update_after_an_import_does_not_belong_to_the_old_batch() {
    let d = tempfile::tempdir().unwrap();
    let app = Store::open(d.path().into()).unwrap();
    let mut c = connect(&app, "同一助手", true, true);
    let b = app
        .call(
            &mut c,
            "import",
            json!({"kind":"记忆列表","source":"导入笔记"}),
        )
        .unwrap();
    app.call(&mut c,"remember",json!({"batch":b["batch"],"items":[{"text":"家乡有盐田","part":"基本信息","basis":"用户明说","scenes":[b["scene"]]}]})).unwrap();
    let id = remember_one(&app, &mut c, "偏好", "常喝青柠水");
    let r=app.call(&mut c,"update_model",json!({"section":"你的喜好","ops":[{"op":"append_block","text":"爱喝青柠水","based_on":[id]}]})).unwrap();
    assert_eq!(r["accepted"], 1);
    let s = app.snapshot().unwrap();
    let batch = s.writes.iter().find(|w| !w.batch.is_empty()).unwrap();
    assert!(!batch.ids.iter().any(|k| k.starts_with('B')));
    let state = app
        .apply(&json!({"type":"undo_write","id":batch.id}))
        .unwrap();
    assert_eq!(state.model["你的喜好"][0].text, "爱喝青柠水");
}

#[test]
fn corrupt_or_reused_record_ids_are_rejected_at_the_offending_line() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let out = tempfile::tempdir().unwrap();
    let original = app
        .apply(&json!({"type":"save","kind":"item","data":{"part":"偏好","text":"春游爱看杜鹃花"}}))
        .unwrap();
    let file = app.export_to(out.path(), "jsonl").unwrap();
    let mut rows: Vec<serde_json::Value> = std::fs::read_to_string(&file)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let n = rows.iter().position(|r| r["type"] == "uuids").unwrap();
    rows[n]["data"]["S1"] = rows[n]["data"]["P1"].clone();
    std::fs::write(
        &file,
        rows.iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .unwrap();
    let err = app
        .preview(&json!({"type":"restore","path":file}))
        .unwrap_err();
    assert!(err.contains(&format!("第 {} 行", n + 1)), "{err}");
    assert_eq!(app.snapshot().unwrap(), original);
}

#[test]
fn user_facing_text_keeps_original_punctuation_while_normalized_duplicates_merge() {
    let d = tempfile::tempdir().unwrap();
    let app = Store::open(d.path().into()).unwrap();
    let mut c = connect(&app, "写作", true, true);
    let source = diary(&app, &mut c, "用户点茶，选了Ａ套餐。");
    for (text, result) in [("喝茶，选Ａ套餐", "新增"), ("喝茶,选A套餐", "已有")] {
        let reply = app
            .call(
                &mut c,
                "remember",
                json!({"items":[{"part":"偏好","basis":"用户明说","scenes":[source],"text":text}]}),
            )
            .unwrap();
        assert_eq!(reply["results"][0]["status"], result);
    }
    let s = app.snapshot().unwrap();
    assert_eq!(s.scenes[0].scene, "用户点茶，选了Ａ套餐。");
    assert_eq!(s.items[0].text, "喝茶，选Ａ套餐");
    assert_eq!(s.items.len(), 1);
}

#[test]
fn invalid_or_future_calendar_days_do_not_count_as_evidence() {
    let d = tempfile::tempdir().unwrap();
    let app = Store::open(d.path().into()).unwrap();
    let mut c = connect(&app, "补记", true, true);
    let b = app
        .call(&mut c, "import", json!({"kind":"补记","source":"旅行回忆"}))
        .unwrap();
    let dates = ["2025-02-29", "2024-02-29", "2999-01-01"];
    let scenes:Vec<_>=dates.iter().map(|day|json!({"scene":"用户写了春游日记","kind":"讲述","basis":"用户明说","judgment":"外出","stated_at":day})).collect();
    let reply = app
        .call(
            &mut c,
            "record_scene",
            json!({"batch":b["batch"],"scenes":scenes}),
        )
        .unwrap();
    assert_eq!(reply["accepted"], 1);
    assert_eq!(app.snapshot().unwrap().scenes[0].stated_at, "2024-02-29");
}

// 代码审查 2026-12-16 的回归用例。编号对应审查报告和交接里的表格。
#[test]
fn review01_undo_chain_never_leaves_an_item_without_its_source() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = connect(&app, "撤销助手", true, true);
    let scene = diary(&app, &mut c, "用户说周末会去爬山");
    let item = app
        .call(
            &mut c,
            "remember",
            json!({"items":[{"part":"习惯","text":"周末爬山","basis":"用户明说","scenes":[scene]}]}),
        )
        .unwrap();
    assert_eq!(item["accepted"], 1, "{item}");
    let s = app.snapshot().unwrap();
    let created = |id: &str| {
        s.changes
            .iter()
            .find(|ch| ch.diffs.iter().any(|d| d.id == id && d.before.is_null()))
            .unwrap()
            .id
            .clone()
    };
    let (scene_change, item_change) = (created(&scene), created("P1"));
    let undo = |id: &str| app.apply(&json!({"type":"undo","id":id})).unwrap();
    let after_item = undo(&item_change);
    assert!(after_item.items.is_empty());
    let item_undo = after_item.changes.last().unwrap().id.clone();
    let after_scene = undo(&scene_change);
    assert!(after_scene.scenes.is_empty());
    let scene_undo = after_scene.changes.last().unwrap().id.clone();
    let redo = json!({"type":"undo","id":item_undo});
    let preview = app.preview(&redo).unwrap();
    let skipped = preview["skipped"].to_string();
    assert!(
        skipped.contains("P1") && skipped.contains(&scene) && skipped.contains(&scene_undo),
        "{preview}"
    );
    assert!(!preview["effects"].to_string().contains("P1"), "{preview}");
    let kept = app.apply(&redo).unwrap();
    assert!(kept.items.is_empty(), "{:?}", kept.items);
    // 先恢复来源，再恢复画像，整库导出能原样导回另一个空库。
    undo(&scene_undo);
    let restored = undo(&item_undo);
    assert_eq!(restored.items[0].scenes, [scene.clone()]);
    drop(app);
    let app = Store::open(dir.path().into()).unwrap();
    let out = tempfile::tempdir().unwrap();
    let file = app.export_to(out.path(), "jsonl").unwrap();
    let target = tempfile::tempdir().unwrap();
    let fresh = Store::open(target.path().into()).unwrap();
    let mut action = json!({"type":"restore","path":file});
    let check = fresh.preview(&action).unwrap();
    action["digest"] = check["digest"].clone();
    action["revision"] = check["revision"].clone();
    let moved = fresh.apply(&action).unwrap();
    assert_eq!(moved.items[0].text, "周末爬山");
    assert!(moved
        .scenes
        .iter()
        .any(|x| x.id == scene && x.status == "有效"));
}

#[test]
fn review02_undoing_an_older_edit_keeps_a_block_hidden_when_its_evidence_changed_later() {
    let d = tempfile::tempdir().unwrap();
    let app = Store::open(d.path().into()).unwrap();
    let mut c = connect(&app, "饮品助手", true, true);
    let p = remember_one(&app, &mut c, "偏好", "偏爱红茶");
    let r = app
        .call(
            &mut c,
            "update_model",
            json!({"section":"你的喜好","ops":[{"op":"append_block","text":"喝茶偏爱红茶","based_on":[p]}]}),
        )
        .unwrap();
    assert_eq!(r["accepted"], 1, "{r}");
    let edit = |text: &str| {
        let s = app
            .apply(&json!({"type":"save","kind":"item","data":{"id":p,"text":text}}))
            .unwrap();
        (s.changes.last().unwrap().id.clone(), s)
    };
    let (first_edit, first) = edit("改喝咖啡");
    assert_eq!(first.blocks[0].status, "已隐掉待重写");
    let (second_edit, _) = edit("只喝白水");
    let older = json!({"type":"undo","id":first_edit});
    let preview = app.preview(&older).unwrap();
    assert!(preview["skipped"].to_string().contains("B1"), "{preview}");
    let state = app.apply(&older).unwrap();
    assert_eq!(state.blocks[0].status, "已隐掉待重写");
    assert_eq!(state.items[0].text, "只喝白水");
    let mut other = connect(&app, "换一个助手", true, false);
    let read = app.call(&mut other, "recall", json!({})).unwrap();
    assert_eq!(read["rewrite"], 1, "{read}");
    assert!(!read.to_string().contains("偏爱红茶"), "{read}");
    // 按顺序先撤销后一次，再撤销前一次，依据回到原样，段落照常恢复。
    app.apply(&json!({"type":"undo","id":second_edit})).unwrap();
    let back = app.apply(&older).unwrap();
    assert_eq!(back.items[0].text, "偏爱红茶");
    assert_eq!(back.blocks[0].status, "显示");
    assert_eq!(back.model["你的喜好"][0].text, "喝茶偏爱红茶");
}

fn old_scene(
    app: &Store,
    c: &mut hummingbird::ClientSession,
    date: &str,
    scene: &str,
    refs: serde_json::Value,
) -> (serde_json::Value, String) {
    let batch = app
        .call(
            c,
            "import",
            json!({"kind":"旧对话","source":format!("{date} 的早餐聊天")}),
        )
        .unwrap()["batch"]
        .clone();
    let r=app.call(c,"record_scene",json!({"batch":batch,"scenes":[{"stated_at":date,"scene":scene,"judgment":"早餐饮品","kind":"讲述","basis":"用户明说","portrait_refs":refs}]})).unwrap();
    assert_eq!(r["accepted"], 1, "{r}");
    (batch, r["results"][0]["id"].as_str().unwrap().to_owned())
}

#[test]
fn review03_newer_support_keeps_an_older_conversation_in_history() {
    let d = tempfile::tempdir().unwrap();
    let app = Store::open(d.path().into()).unwrap();
    let mut c = connect(&app, "早餐助手", true, true);
    let (b1, s1) = old_scene(&app, &mut c, "2023-03-01", "用户说早餐都喝拿铁", json!({}));
    let r = app
        .call(
            &mut c,
            "remember",
            json!({"batch":b1,"items":[{"part":"偏好","text":"早餐喝拿铁","basis":"用户明说","scenes":[s1]}]}),
        )
        .unwrap();
    assert_eq!(r["accepted"], 1, "{r}");
    let (_, s2) = old_scene(
        &app,
        &mut c,
        "2025-06-01",
        "用户说早餐还是喝拿铁",
        json!({"supports":["P1"]}),
    );
    let p1 = app.snapshot().unwrap().items[0].clone();
    assert!(p1.confirms.contains(&s2));
    assert_eq!(&p1.stated_at[..10], "2025-06-01");
    let (b3, s3) = old_scene(&app, &mut c, "2024-05-01", "用户说早餐改喝抹茶", json!({}));
    let r = app
        .call(
            &mut c,
            "remember",
            json!({"batch":b3,"items":[{"part":"偏好","text":"早餐喝抹茶","basis":"用户明说","scenes":[s3],"replaces":["P1"]}]}),
        )
        .unwrap();
    assert_eq!(r["results"][0]["status"], "历史", "{r}");
    let hit = app
        .call(
            &mut c,
            "recall",
            json!({"query":"早餐","include_history":true}),
        )
        .unwrap();
    assert_eq!(hit["items"][0]["text"], "早餐喝拿铁", "{hit}");
    assert_eq!(hit["items"][0]["history"][0]["text"], "早餐喝抹茶", "{hit}");
    // 删掉最新的印证后，最新表态回到剩下的依据。
    let after = app.apply(&json!({"type":"delete","id":s2})).unwrap();
    let p1 = after.items.iter().find(|p| p.id == "P1").unwrap();
    assert_eq!(p1.status, "当前");
    assert_eq!(&p1.stated_at[..10], "2023-03-01");
}

#[test]
fn review04_changing_only_a_deadline_or_date_updates_while_identical_items_only_add_evidence() {
    let d = tempfile::tempdir().unwrap();
    let app = Store::open(d.path().into()).unwrap();
    app.apply(&json!({"type":"save","kind":"person","data":{"name":"阿梅"}}))
        .unwrap();
    let mut c = connect(&app, "计划助手", true, true);
    let write = |c: &mut hummingbird::ClientSession, said: &str, mut item: serde_json::Value| {
        let source = diary(&app, c, said);
        item["basis"] = json!("用户明说");
        item["scenes"] = json!([source]);
        let r = app.call(c, "remember", json!({"items":[item]})).unwrap();
        assert_eq!(r["accepted"], 1, "{r}");
        r["results"][0].clone()
    };
    let exam = |expires: &str, replaces: &[&str]| json!({"part":"目标与计划","text":"通过法语考试","expires_at":expires,"replaces":replaces});
    let first = write(
        &mut c,
        "用户计划 2027 年 6 月底前通过法语考试",
        exam("2027-06-30", &[]),
    );
    assert_eq!(first["status"], "新增");
    let moved = write(
        &mut c,
        "用户说法语考试推迟到 2027 年 9 月底",
        exam("2027-09-30", &["P1"]),
    );
    assert_eq!(moved["status"], "取代", "{moved}");
    let same = write(&mut c, "用户再次确认 9 月底考法语", exam("2027-09-30", &[]));
    assert_eq!(same["status"], "已有", "{same}");
    assert_eq!(same["id"], moved["id"]);
    // 期限不同又没写 replaces：照常存下，在候选里交给 Agent 判断，不悄悄并成一条。
    let other = write(
        &mut c,
        "用户说想在年底再考一次法语",
        exam("2027-12-31", &[]),
    );
    assert_eq!(other["status"], "新增", "{other}");
    assert!(
        other["candidates"].to_string().contains("年份或日期不同"),
        "{other}"
    );
    let birthday = |date: &str, yearly: bool, replaces: &[&str]| json!({"person":"阿梅","text":"生日","date":date,"yearly":yearly,"replaces":replaces});
    let b = write(
        &mut c,
        "用户说阿梅的生日是 2026 年 3 月 8 日",
        birthday("2026-03-08", false, &[]),
    );
    let id = b["id"].as_str().unwrap().to_owned();
    let fixed = write(
        &mut c,
        "用户纠正阿梅的生日是 3 月 9 日",
        birthday("2026-03-09", false, &[&id]),
    );
    assert_eq!(fixed["status"], "取代", "{fixed}");
    let fixed_id = fixed["id"].as_str().unwrap().to_owned();
    let yearly = write(
        &mut c,
        "用户说阿梅的生日每年都要记得",
        birthday("2026-03-09", true, &[&fixed_id]),
    );
    assert_eq!(yearly["status"], "取代", "{yearly}");
    let state = app.snapshot().unwrap();
    let current: Vec<_> = state.items.iter().filter(|p| p.status == "当前").collect();
    let plan = current
        .iter()
        .find(|p| p.expires_at == "2027-09-30")
        .unwrap();
    assert_eq!(plan.confirms.len(), 1);
    assert!(!current.iter().any(|p| p.expires_at == "2027-06-30"));
    let day = current.iter().find(|p| p.person == "阿梅").unwrap();
    assert_eq!((day.date.as_str(), day.yearly), ("2026-03-09", true));
}

#[test]
fn review05_model_update_is_refused_when_its_evidence_changed_after_reading() {
    let d = tempfile::tempdir().unwrap();
    let app = Store::open(d.path().into()).unwrap();
    let mut c = connect(&app, "总览助手", true, true);
    let home = remember_one(&app, &mut c, "基本信息", "居住在厦门");
    let other = remember_one(&app, &mut c, "基本信息", "常用语言是中文");
    let op = |text: &str| json!({"section":"总览","ops":[{"op":"append_block","text":text,"based_on":[home]}]});
    app.call(&mut c, "recall", json!({})).unwrap();
    app.apply(&json!({"type":"save","kind":"item","data":{"id":home,"text":"搬到了武汉"}}))
        .unwrap();
    let stale = app
        .call(&mut c, "update_model", op("用户居住在厦门"))
        .unwrap();
    assert_eq!(stale["accepted"], 0, "{stale}");
    assert!(stale.to_string().contains("重新读取"), "{stale}");
    assert!(app.snapshot().unwrap().blocks.is_empty());
    // 重读后可以重交，其他条目的修改不阻断。
    app.call(&mut c, "recall", json!({})).unwrap();
    app.apply(
        &json!({"type":"save","kind":"item","data":{"id":other,"text":"常用语言是中文和英文"}}),
    )
    .unwrap();
    let fresh = app
        .call(&mut c, "update_model", op("用户现居武汉"))
        .unwrap();
    assert_eq!(fresh["accepted"], 1, "{fresh}");
    assert_eq!(
        app.snapshot().unwrap().model["总览"][0].text,
        "用户现居武汉"
    );
}

#[test]
fn review06_undoing_a_contact_with_live_items_is_skipped_and_a_namesake_starts_empty() {
    let d = tempfile::tempdir().unwrap();
    let app = Store::open(d.path().into()).unwrap();
    let created = app
        .apply(&json!({"type":"save","kind":"person","data":{"name":"小林","relation":"大学同学"}}))
        .unwrap();
    let person_change = created.changes.last().unwrap().id.clone();
    let contact = created.people[0].id.clone();
    app.apply(&json!({"type":"save","kind":"item","data":{"person":"小林","text":"常年住在杭州"}}))
        .unwrap();
    let undo = json!({"type":"undo","id":person_change});
    let preview = app.preview(&undo).unwrap();
    let skipped = preview["skipped"].to_string();
    assert!(
        skipped.contains(&contact) && skipped.contains("P1"),
        "{preview}"
    );
    let kept = app.apply(&undo).unwrap();
    assert_eq!(kept.people.len(), 1);
    assert_eq!(kept.people[0].status, "当前");
    assert!(app
        .apply(&json!({"type":"save","kind":"person","data":{"name":"小林","relation":"小学同学"}}))
        .is_err());
    // 明确删掉旧联系人后，同名的新联系人不会接手旧条目。
    app.apply(&json!({"type":"delete","id":contact})).unwrap();
    let fresh = app
        .apply(&json!({"type":"save","kind":"person","data":{"name":"小林","relation":"小学同学"}}))
        .unwrap();
    let row = &fresh.model["身边的人"][0];
    assert_eq!(row.ids, vec![fresh.people.last().unwrap().id.clone()]);
    assert!(!row.text.contains("杭州"), "{row:?}");
}

#[test]
fn review09_purge_preview_distinguishes_weekly_and_restore_backups() {
    let d = tempfile::tempdir().unwrap();
    let app = Store::open(d.path().into()).unwrap();
    app.apply(&json!({"type":"save","kind":"item","data":{"part":"偏好","text":"喜欢薄荷糖"}}))
        .unwrap();
    app.apply(&json!({"type":"delete","id":"P1"})).unwrap();
    let preview = app.preview(&json!({"type":"purge","id":"P1"})).unwrap();
    let text = preview["effects"].to_string();
    assert!(!text.contains("最多保留 5 周"), "{text}");
    assert!(
        text.contains("最近 5 份")
            && text.contains("Hummingbird-restore-")
            && text.contains("不会自动删除"),
        "{text}"
    );
}

#[test]
fn review10_forget_by_text_matches_full_and_half_width_input_without_deleting() {
    let d = tempfile::tempdir().unwrap();
    let app = Store::open(d.path().into()).unwrap();
    let mut c = connect(&app, "遗忘助手", true, true);
    let source = diary(&app, &mut c, "用户说以后喝茶，选Ａ套餐");
    let r = app
        .call(
            &mut c,
            "remember",
            json!({"items":[{"part":"偏好","basis":"用户明说","scenes":[source],"text":"喝茶，选Ａ套餐"}]}),
        )
        .unwrap();
    assert_eq!(r["accepted"], 1, "{r}");
    let mut ids = |text: &str| {
        let found = app.call(&mut c, "forget", json!({"text":text})).unwrap();
        assert_eq!(found["forgotten"], json!([]));
        found["matches"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let full = ids("喝茶，选Ａ套餐");
    assert_eq!(full, ["P1".to_owned(), source.clone()]);
    assert_eq!(ids("喝茶,选A套餐"), full);
    let s = app.snapshot().unwrap();
    assert!(s.items.iter().all(|p| p.status == "当前"));
    assert!(s.scenes.iter().all(|x| x.status == "有效"));
}

#[test]
fn undo_item_checks_contact_identity_and_allows_retry_with_original_contact() {
    for undo_creation in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let app = Store::open(dir.path().into()).unwrap();
        let add = |relation: &str| {
            app.apply(
                &json!({"type":"save","kind":"person","data":{"name":"小林","relation":relation}}),
            )
            .unwrap()
        };
        let first = add("大学同学");
        app.apply(
            &json!({"type":"save","kind":"item","data":{"person":"小林","text":"常年住在杭州"}}),
        )
        .unwrap();
        let deleted = app.apply(&json!({"type":"delete","id":"P1"})).unwrap();
        let undo = json!({"type":"undo","id":deleted.changes.last().unwrap().id});
        let removed = if undo_creation {
            app.apply(&json!({"type":"undo","id":first.changes.last().unwrap().id}))
        } else {
            app.apply(&json!({"type":"delete","id":"C1"}))
        }
        .unwrap();
        let new = add("小学同学");
        let preview = app.preview(&undo).unwrap();
        let result = app.apply(&undo).unwrap();
        assert_eq!(result.model["身边的人"], new.model["身边的人"]);
        assert_eq!(result.items[0].status, "已删除");
        let skipped = &result.changes.last().unwrap().skipped;
        assert_eq!(preview["skipped"], json!(skipped));
        assert_eq!(skipped.len(), 1);
        assert!(skipped[0].contains("P1") && skipped[0].contains("小林"));

        // Skipping the item must not consume the undo. Restore C1 and try again.
        app.apply(&json!({"type":"delete","id":"C2"})).unwrap();
        app.apply(&json!({"type":"undo","id":removed.changes.last().unwrap().id}))
            .unwrap();
        let restored = app.apply(&undo).unwrap();
        assert_eq!(restored.items[0].status, "当前");
        let row = &restored.model["身边的人"][0];
        assert_eq!(row.ids, ["C1", "P1"]);
        assert!(row.text.contains("大学同学") && row.text.contains("杭州"));
    }
}

#[test]
fn receipt_guidance_separates_rejections_from_successful_sources_and_model_work() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = connect(&app, "回执测试", true, true);
    let invalid =
        json!({"kind":"喜好","basis":"用户明说","scene":"用户选了靠窗座位","judgment":"本次选择"});
    let valid = json!({"kind":"喜好","basis":"用户明说","scope":"一贯","scene":"用户每次乘车都选靠窗座位","judgment":"用户明说的偏好"});
    let rejected = app
        .call(&mut c, "record_scene", json!({"scenes":[invalid]}))
        .unwrap();
    assert_eq!(rejected["accepted"], 0);
    assert!(rejected["results"][0]["reason"]
        .as_str()
        .unwrap()
        .contains("scope"));
    assert!(rejected["next"].as_str().unwrap().contains("全部拒收"));
    assert!(!rejected["next"].as_str().unwrap().contains("remember"));

    let mixed = app
        .call(&mut c, "record_scene", json!({"scenes":[invalid,valid]}))
        .unwrap();
    assert_eq!(mixed["results"][0]["status"], "拒收");
    assert_eq!(mixed["results"][1]["line"], 2);
    assert_eq!(mixed["results"][1]["id"], "S1");
    let hint = mixed["next"].as_str().unwrap();
    assert!(hint.contains("line") && hint.contains("勿重发") && hint.contains("remember"));
    let item = json!({"part":"偏好","basis":"用户明说","text":"乘车选靠窗座位","scenes":["S1"]});
    let added = app
        .call(&mut c, "remember", json!({"items":[item]}))
        .unwrap();
    assert_eq!(added["sections"][0]["changes"][0]["id"], "P1");
    assert!(added["next"].as_str().unwrap().contains("update_model"));
    let same = app
        .call(&mut c, "remember", json!({"items":[item]}))
        .unwrap();
    assert_eq!(same["results"][0]["status"], "已有");
    assert!(same.get("sections").is_none());
    assert!(same["next"].as_str().unwrap().contains("本批无需"));
    let s = app.snapshot().unwrap();
    assert_eq!((s.scenes.len(), s.items.len()), (1, 1));
    assert_eq!(s.pending["你的喜好"], ["P1"]);
}

#[test]
fn receipt_guidance_respects_write_only_and_keeps_scene_rewrite_work_visible() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut writer = connect(&app, "仅写助手", false, true);
    let scene = json!({"kind":"讲述","basis":"用户明说","scene":"用户说自己常坐火车","judgment":"用户谈到出行"});
    let only = app
        .call(&mut writer, "record_scene", json!({"scenes":[scene]}))
        .unwrap();
    let hint = only["next"].as_str().unwrap();
    assert!(hint.contains("明说") && !hint.contains("推断") && !hint.contains("3 个不同日子"));
    assert!(only.get("sections").is_none() && only["results"][0].get("related").is_none());

    let mut c = connect(&app, "读写助手", true, true);
    let id = remember_one(&app, &mut c, "偏好", "乘车选靠窗座位");
    let change = json!({"portrait_refs":{"contradicts":[id]},"scene":"用户这次选择过道座位","judgment":"本次不同","kind":"喜好","scope":"这一次","basis":"用户明说"});
    let result = app
        .call(&mut c, "record_scene", json!({"scenes":[change]}))
        .unwrap();
    assert_eq!(result["sections"][0]["section"], "你的喜好");
    let next = result["next"].as_str().unwrap();
    assert!(next.contains("remember") && next.contains("update_model"));
    assert_eq!(app.snapshot().unwrap().items[0].status, "存疑");
}
