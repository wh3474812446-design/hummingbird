#![cfg(feature = "stdio")]
//! Protocol integration tests: a real independent stdio process against a
//! private test socket, without touching the user's running app or clients.
use hummingbird_bridge::{
    APP, APPROVAL, BRIDGE, Reply, Request, TOOLS,
    identity::{Client, peer, set_token},
    receive, rules, send, socket_path,
};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::{fs::symlink, net::UnixListener},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

fn exercise(modern: bool) {
    let home = tempfile::tempdir_in("/tmp").unwrap();
    let dir = home.path();
    let bridge = dir.join(BRIDGE);
    fs::copy(env!("CARGO_BIN_EXE_hummingbird-bridge"), &bridge).unwrap();
    symlink(std::env::current_exe().unwrap(), dir.join(APP)).unwrap();
    let listener = UnixListener::bind(socket_path(dir)).unwrap();
    let mut child = Command::new(&bridge)
        .env("HUMMINGBIRD_HOME", dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let timeout = Duration::from_secs(10);
    let (tx, rx) = mpsc::channel();
    let reader = thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let line = line.unwrap();
            tx.send(serde_json::from_str::<Value>(&line).unwrap())
                .unwrap();
        }
    });
    let (accepted, socket) = mpsc::channel();
    thread::spawn(move || accepted.send(listener.accept()).unwrap());
    let (stream, _) = socket.recv_timeout(timeout).unwrap().unwrap();
    stream.set_read_timeout(Some(timeout)).unwrap();
    let pid = peer(&stream, &bridge).unwrap();
    assert_eq!(pid as u32, child.id());
    let client = Client::from_bridge(pid).unwrap();
    assert_eq!(
        std::path::Path::new(&client.path),
        std::env::current_exe().unwrap()
    );
    assert!(
        matches!(receive::<Request>(&stream).unwrap(),Request::Connect{token} if token.is_empty())
    );
    send(&stream, &Reply::Err(APPROVAL.into())).unwrap();

    let meta = json!({
        "io.modelcontextprotocol/protocolVersion":"2026-07-28",
        "io.modelcontextprotocol/clientInfo":{"name":"claimed-name","version":"1"},
        "io.modelcontextprotocol/clientCapabilities":{}
    });
    let request =
        |stdin: &mut std::process::ChildStdin, id: usize, method: &str, mut params: Value| {
            if modern {
                params["_meta"] = meta.clone();
            }
            writeln!(
                stdin,
                "{}",
                json!({"jsonrpc":"2.0","method":method,"params":params,"id":id})
            )
            .unwrap();
        };
    if modern {
        request(&mut stdin, 1, "server/discover", json!({}));
    } else {
        request(
            &mut stdin,
            1,
            "initialize",
            json!({
                "protocolVersion":"2025-11-25","clientInfo":{"name":"claimed-name","version":"1.0"},"capabilities":{}
            }),
        );
    }
    let reply = || rx.recv_timeout(timeout).unwrap();
    let info = reply();
    assert_eq!(
        info["result"]["instructions"],
        rules::chapter("A.1").unwrap(),
        "{info}"
    );
    assert_ne!(client.name, "claimed-name");
    if !modern {
        writeln!(
            stdin,
            "{}",
            json!({"jsonrpc":"2.0","method":"notifications/initialized"})
        )
        .unwrap();
    }
    request(&mut stdin, 2, "tools/list", json!({}));
    let list = reply();
    let names: Vec<_> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, TOOLS);
    request(
        &mut stdin,
        3,
        "tools/call",
        json!({"name":"unlisted","arguments":{}}),
    );
    assert_eq!(reply()["error"]["code"], -32602);
    let call = |stdin: &mut std::process::ChildStdin, id: usize| {
        request(
            stdin,
            id,
            "tools/call",
            json!({"name":"recall","arguments":{}}),
        );
        let Request::Call { tool, args, token } = receive::<Request>(&stream).unwrap() else {
            panic!("expected a call")
        };
        assert_eq!(tool, "recall");
        assert_eq!(args, json!({}));
        token
    };
    assert!(call(&mut stdin, 4).is_empty());
    send(&stream, &Reply::Err(APPROVAL.into())).unwrap();
    let denied = reply();
    assert_eq!(denied["result"]["isError"], true);
    assert_eq!(denied["result"]["content"][0]["text"], APPROVAL);
    assert!(denied["result"].get("structuredContent").is_none());

    set_token(dir, &client.id, "test-only-token").unwrap();
    assert_eq!(call(&mut stdin, 5), "test-only-token");
    send(&stream, &Reply::Ok(json!({"model":"verified"}))).unwrap();
    let ok = reply();
    assert_eq!(ok["result"]["structuredContent"]["model"], "verified");
    assert!(
        ok["result"]["structuredContent"]["reminder"]
            .as_str()
            .unwrap()
            .contains(rules::REMINDER)
    );
    assert!(!ok.to_string().contains("test-only-token"));
    set_token(dir, &client.id, "").unwrap();
    assert!(call(&mut stdin, 6).is_empty());
    send(&stream, &Reply::Err("用户没有批准".into())).unwrap();
    let revoked = reply();
    assert_eq!(revoked["result"]["isError"], true);
    assert!(!revoked.to_string().contains("verified"));
    drop(stdin);
    assert!(child.wait().unwrap().success());
    reader.join().unwrap();
}

#[test]
fn legacy_initialize_and_authenticated_calls() {
    exercise(false)
}
#[test]
fn modern_discover_and_authenticated_calls() {
    exercise(true)
}
