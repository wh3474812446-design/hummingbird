use hummingbird::{ClientSession, Store};
use serde_json::{json, Value};

fn client(app: &Store, name: &str) -> ClientSession {
    let path = format!("/Applications/{name}");
    assert_eq!(
        app.connect(name, name, &path, "").unwrap_err(),
        "请在 Hummingbird 里批准"
    );
    app.apply(&json!({"type":"access","id":name,"status":"已批准","read":true,"write":true}))
        .unwrap();
    let token = hummingbird_bridge::identity::read_token(&app.dir, name).unwrap();
    app.connect(name, name, &path, &token).unwrap()
}

fn record(app: &Store, c: &mut ClientSession, body: &str, people: &[&str]) -> String {
    let r=app.call(c,"record_scene",json!({"scenes":[{"scene":body,"kind":"讲述","basis":"用户明说","judgment":"用户主动提及","people":people}]})).unwrap();
    assert_eq!(r["accepted"], 1, "{r}");
    r["results"][0]["id"].as_str().unwrap().into()
}
fn sheet(app: &Store, c: &mut ClientSession) -> Value {
    app.call(c, "tidy", json!({"action":"get_sheet"})).unwrap()
}
fn submit(app: &Store, c: &mut ClientSession, work: &Value, ops: Value) -> Value {
    app.call(
        c,
        "tidy",
        json!({"action":"submit","sheet":work["sheet"],"ops":ops}),
    )
    .unwrap()
}

#[test]
fn new_contact_reopens_an_already_extracted_scene_by_exact_alias() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut writer = client(&app, "写入助手");
    let source = record(
        &app,
        &mut writer,
        "用户和小孟一起打网球，小孟不吃蚕豆",
        &["小孟"],
    );
    app.call(
        &mut writer,
        "remember",
        json!({"items":[{"text":"每周打网球","part":"习惯","basis":"用户明说","scenes":[source]}]}),
    )
    .unwrap();
    app.apply(&json!({"type":"save","kind":"person","data":{"name":"孟凡","aliases":["小孟"],"relation":"同事"}})).unwrap();
    let mut c = client(&app, "整理助手");
    let work = sheet(&app, &mut c);
    let row = &work["rows"][0];
    assert_eq!(row["id"], source, "{work}");
    assert_eq!(row["new_people"], json!(["孟凡"]));
    assert!(!work.to_string().contains("C1"));
    let added = submit(
        &app,
        &mut c,
        &work,
        json!([{"op":"add","person":"孟凡","basis":"用户明说","based_on":[source],"text":"不吃蚕豆"}]),
    );
    assert_eq!(added["accepted"], 1, "{added}");
    assert_eq!(app.snapshot().unwrap().items[1].person, "孟凡");
    assert!(!sheet(&app, &mut c)["rows"]
        .to_string()
        .contains("小孟一起打网球"));
}

#[test]
fn continuing_after_a_first_page_add_does_not_skip_rows_or_repeat_the_first_page() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = client(&app, "整理助手");
    let rows:Vec<_>=(1..=152).map(|i|json!({"scene":format!("第{i}次一起做面点"),"kind":"讲述","basis":"用户明说","judgment":"同行记录"})).collect();
    for chunk in rows.chunks(10) {
        assert_eq!(
            app.call(&mut c, "record_scene", json!({"scenes":chunk}))
                .unwrap()["rejected"],
            0
        );
    }
    let first = sheet(&app, &mut c);
    assert_eq!(first["rows"].as_array().unwrap().len(), 150);
    let add = submit(
        &app,
        &mut c,
        &first,
        json!([{"op":"add","based_on":["S1"],"part":"习惯","basis":"用户明说","text":"常做面点"}]),
    );
    assert_eq!(add["accepted"], 1, "{add}");
    let request = json!({"action":"get_sheet","next":first["next"]});
    let next = app.call(&mut c, "tidy", request.clone()).unwrap();
    let ids: Vec<_> = next["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["S151", "S152"]);
    assert!(next["next"].is_null());
    assert!(app.call(&mut c, "tidy", request).is_err());
}

fn travel_items(app: &Store, c: &mut ClientSession, texts: &[&str]) {
    let batch = app
        .call(c, "import", json!({"kind":"记忆列表","source":"旅行笔记"}))
        .unwrap();
    let rows: Vec<_> = texts
        .iter()
        .map(|text| json!({"text":text,"part":"偏好","basis":"用户明说","scenes":[batch["scene"]]}))
        .collect();
    let r = app
        .call(c, "remember", json!({"batch":batch["batch"],"items":rows}))
        .unwrap();
    assert_eq!(r["accepted"], texts.len(), "{r}");
}

#[test]
fn listing_all_for_rewriting_the_model_cannot_extend_the_editable_worklist() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = client(&app, "整理助手");
    travel_items(&app, &mut c, &["出行偏爱海边小镇"]);
    let first = sheet(&app, &mut c);
    assert!(first["rows"].as_array().unwrap().is_empty());
    let all = app
        .call(
            &mut c,
            "tidy",
            json!({"action":"get_sheet","next":first["all_current"]}),
        )
        .unwrap();
    assert_eq!(all["rows"][0]["id"], "P1");
    let result = submit(
        &app,
        &mut c,
        &first,
        json!([{"op":"delete","items":["P1"]}]),
    );
    assert_eq!(result["rejected"], 1, "{result}");
    assert_eq!(app.snapshot().unwrap().items[0].status, "当前");
}

#[test]
fn merge_cannot_recombine_digits_or_drop_a_number_even_if_each_character_exists() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = client(&app, "整理助手");
    travel_items(
        &app,
        &mut c,
        &["出行要准备 1 台相机", "出行要准备 2 个镜头"],
    );
    let work = sheet(&app, &mut c);
    let operations = json!([
        {"op":"merge","items":["P1","P2"],"text":"出行要准备 12 台相机、2 个镜头"},
        {"op":"merge","items":["P1","P2"],"text":"出行要准备 1 台相机、镜头"},
        {"op":"merge","items":["P1","P2"],"text":"出行要准备 1 台相机、2 个镜头"}
    ]);
    let before = app.snapshot().unwrap();
    let preview = app
        .call(
            &mut c,
            "tidy",
            json!({"action":"preview","sheet":work["sheet"],"ops":operations}),
        )
        .unwrap();
    assert_eq!(preview["results"][0]["status"], "拒收", "{preview}");
    assert_eq!(preview["results"][1]["status"], "拒收");
    assert_eq!(preview["results"][2]["status"], "可执行");
    assert_eq!(app.snapshot().unwrap(), before);
    let result = submit(&app, &mut c, &work, operations);
    assert_eq!(result["results"][2]["status"], "合并", "{result}");
    assert_eq!(
        app.snapshot().unwrap().items.last().unwrap().text,
        "出行要准备 1 台相机、2 个镜头"
    );
}

#[test]
fn evidence_in_doubt_can_be_reviewed_and_replaced_only_with_new_valid_evidence() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = client(&app, "整理助手");
    let old = record(&app, &mut c, "用户原来会在夜里读书", &[]);
    let p=app.call(&mut c,"remember",json!({"items":[{"part":"习惯","text":"习惯在晚上阅读","basis":"用户明说","scenes":[old]}]})).unwrap();
    assert_eq!(p["accepted"], 1);
    app.apply(&json!({"type":"delete","id":old})).unwrap();
    assert_eq!(app.snapshot().unwrap().items[0].status, "存疑");
    let new = record(&app, &mut c, "用户明确改成每天早起阅读", &[]);
    let work = sheet(&app, &mut c);
    let result = submit(
        &app,
        &mut c,
        &work,
        json!([
            {"op":"keep","items":["P1"]},
            {"op":"replace","items":["P1"],"based_on":[old],"text":"每天早起阅读"},
            {"op":"replace","items":["P1"],"based_on":[new],"text":"每天早起阅读"}
        ]),
    );
    assert_eq!(result["accepted"], 2, "{result}");
    let state = app.snapshot().unwrap();
    assert_eq!(state.items[0].status, "已取代");
    assert_eq!(state.items[1].status, "当前");
    assert_eq!(state.items[1].scenes, [new]);
}

#[test]
fn same_day_duplicate_diaries_can_be_merged_and_undone_without_inventing_evidence() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = client(&app, "整理助手");
    let title = "用户去江边练习拍鸟";
    let a = record(&app, &mut c, title, &[]);
    let b = record(&app, &mut c, title, &[]);
    let work = sheet(&app, &mut c);
    let ops = json!([{"op":"merge","items":[a,b],"text":"用户在法国拍鸟"},{"op":"merge","items":[a,b],"text":title}]);
    let result = submit(&app, &mut c, &work, ops);
    assert_eq!(result["rejected"], 1, "{result}");
    let query = || json!({"query":"拍鸟"});
    assert_eq!(
        app.call(&mut c, "search_timeline", query()).unwrap()["scenes"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let state = app.snapshot().unwrap();
    let restored = app
        .apply(&json!({"type":"undo","id":state.changes.last().unwrap().id}))
        .unwrap();
    assert_eq!(
        restored
            .scenes
            .iter()
            .filter(|r| r.status == "有效")
            .count(),
        2
    );
}

// 代码审查 7：补写触发的自动取代也要核对工作单和改动上限。
#[test]
fn review07_add_cannot_supersede_an_item_outside_the_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let app = Store::open(dir.path().into()).unwrap();
    let mut c = client(&app, "整理助手");
    let s1 = record(&app, &mut c, "用户说常去海边骑车", &[]);
    let r = app
        .call(
            &mut c,
            "remember",
            json!({"items":[{"part":"习惯","text":"常去海边骑车","basis":"用户明说","scenes":[s1]}]}),
        )
        .unwrap();
    assert_eq!(r["accepted"], 1, "{r}");
    let s2 = record(&app, &mut c, "用户说周末常去海边骑车", &[]);
    let work = sheet(&app, &mut c);
    let rows: Vec<_> = work["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["id"].clone())
        .collect();
    assert_eq!(rows, [json!(s2)], "{work}");
    let ops = json!([{"op":"add","part":"习惯","text":"周末常去海边骑车","basis":"用户明说","based_on":[s2]}]);
    let preview = app
        .call(
            &mut c,
            "tidy",
            json!({"action":"preview","sheet":work["sheet"],"ops":ops}),
        )
        .unwrap();
    assert_eq!(preview["rejected"], 1, "{preview}");
    assert!(preview.to_string().contains("P1"), "{preview}");
    let result = submit(&app, &mut c, &work, ops);
    assert_eq!(result["rejected"], 1, "{result}");
    let state = app.snapshot().unwrap();
    assert_eq!(state.items.len(), 1);
    assert_eq!(state.items[0].status, "当前");
}
