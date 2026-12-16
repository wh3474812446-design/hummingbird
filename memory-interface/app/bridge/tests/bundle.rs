//! Run only after packaging. This starts the real macOS app in an empty, disposable home.
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
    thread,
    time::Duration,
};
struct Running(Child);
impl Drop for Running {
    fn drop(&mut self) {
        if self.0.try_wait().unwrap().is_none() {
            self.0.kill().unwrap();
        }
        self.0.wait().unwrap();
    }
}
#[test]
#[ignore = "requires a packaged Hummingbird.app and a macOS login session"]
fn bundled_mcp_bridge_reports_pending_approval_without_disclosing_memories() {
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    let bin = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../target/debug/bundle/macos/Hummingbird.app/Contents/MacOS");
    let start = |name: &str| {
        Running(
            Command::new(bin.join(name))
                .arg("--background")
                .args(["-ApplePersistenceIgnoreState", "YES"])
                .env("HUMMINGBIRD_HOME", dir.path())
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap(),
        )
    };
    let mut app = start("hummingbird");
    let mut second = start("hummingbird");
    for _ in 0..160 {
        if app.0.try_wait().unwrap().is_some() || second.0.try_wait().unwrap().is_some() {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    if app.0.try_wait().unwrap().is_some() {
        std::mem::swap(&mut app, &mut second);
    }
    assert!(
        second
            .0
            .try_wait()
            .unwrap()
            .is_some_and(|status| status.success()),
        "重复启动应正常结束"
    );
    assert!(app.0.try_wait().unwrap().is_none(), "首个实例应保持运行");
    // Bundle readiness is verified by actually using the MCP endpoint below.
    for _ in 0..100 {
        if dir.path().join("mcp.sock").exists() {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    let mut bridge = start("hummingbird-bridge");
    let input = bridge.0.stdin.as_mut().unwrap();
    let out = BufReader::new(bridge.0.stdout.take().unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        for line in out.lines() {
            tx.send(serde_json::from_str::<Value>(&line.unwrap()).unwrap())
                .unwrap()
        }
    });
    let read = || rx.recv_timeout(Duration::from_secs(12)).unwrap();
    writeln!(input,"{}",json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"Codex","version":"1"}}})).unwrap();
    assert!(read()["result"]["instructions"].is_string());
    writeln!(
        input,
        "{}",
        json!({"jsonrpc":"2.0","method":"notifications/initialized"})
    )
    .unwrap();
    writeln!(input,"{}",json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"recall","arguments":{}}})).unwrap();
    let denied = read();
    assert_eq!(
        denied["result"]["content"][0]["text"],
        "请在 Hummingbird 里批准"
    );
    assert!(denied["result"]["structuredContent"].is_null());
    drop(bridge.0.stdin.take());
    for _ in 0..40 {
        if let Some(status) = bridge.0.try_wait().unwrap() {
            assert!(status.success());
            assert!(app.0.try_wait().unwrap().is_none());
            return;
        }
        thread::sleep(Duration::from_millis(50));
    }
    panic!("bridge did not exit after stdin closed");
}
