// Test-only transport for the React window, forwarding commands to an isolated Store.
use hummingbird::Store;
use serde_json::{json, Value};
fn main() {
    let root = std::env::args_os().nth(1).unwrap();
    let db = Store::open(root.into()).unwrap();
    let req: Value = serde_json::from_reader(std::io::stdin()).unwrap();
    let args = &req["args"];
    let result = match req["command"].as_str().unwrap() {
        "connection_info" => hummingbird::connection_info(),
        "export_library" => db
            .export_to(
                std::path::Path::new(args["path"].as_str().unwrap()),
                args["format"].as_str().unwrap(),
            )
            .map(|path| json!(path)),
        "check_updates" => db.check_updates(|_| Ok(None)).map(|tag| json!(tag)),
        "snapshot" => db.snapshot().map(|v| json!(v)),
        "test_connect" => db
            .connect("test-client", "测试助手", "/tmp/test-client", "")
            .map(|_| Value::Null),
        "test_write" | "test_tools" => {
            let token = hummingbird_bridge::identity::read_token(&db.dir, "test-client").unwrap();
            let mut c = db
                .connect("test-client", "测试助手", "/tmp/test-client", &token)
                .unwrap();
            if req["command"] == "test_tools" {
                let outputs = args["calls"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|call| {
                        db.call(
                            &mut c,
                            call["name"].as_str().unwrap(),
                            call["arguments"].clone(),
                        )
                    })
                    .collect::<Result<Vec<_>, _>>();
                outputs.map(Value::Array)
            } else {
                db.call(&mut c, "record_scene", args.clone())
            }
        }
        "search" => db.search(args["query"].as_str().unwrap()).map(|v| json!(v)),
        "preview" => db.preview(&args["action"]),
        "apply" => db.apply(&args["action"]).map(|v| json!(v)),
        _ => Err("未知操作".to_string()),
    };
    println!("{}", json!(result));
}
