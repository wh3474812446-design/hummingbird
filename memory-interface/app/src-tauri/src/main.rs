use hummingbird::Store;
use serde_json::{json, Value};
use std::{env, path::PathBuf};
use tauri::{
    image::Image,
    menu::{Menu, MenuItem},
    tray::{MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Listener, Manager, RunEvent, State, WindowEvent,
};

#[tauri::command]
fn snapshot(db: State<Store>) -> Result<Value, String> {
    db.snapshot().map(|s| json!(s))
}
#[tauri::command]
fn search(db: State<Store>, query: String) -> Result<Vec<String>, String> {
    db.search(&query)
}
#[tauri::command]
fn preview(db: State<Store>, action: Value) -> Result<Value, String> {
    db.preview(&action)
}
#[tauri::command]
fn apply(app: AppHandle, db: State<Store>, action: Value) -> Result<Value, String> {
    let state = db.apply(&action)?;
    if matches!(
        action["type"].as_str(),
        Some("settings" | "restore" | "seen")
    ) {
        report(refresh(&app));
    }
    Ok(json!(state))
}
#[tauri::command]
fn export_library(db: State<Store>, path: String, format: String) -> Result<String, String> {
    db.export_to(std::path::Path::new(&path), &format)
        .map(|p| p.display().to_string())
}
#[tauri::command]
async fn check_updates(app: AppHandle) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Store>().check_updates(|url| {
            // Invoke the system HTTPS client without user curl config or request body.
            let data = std::process::Command::new("/usr/bin/curl")
                .args([
                    "-q",
                    "--silent",
                    "--show-error",
                    "--proto",
                    "=https",
                    "--max-time",
                    "10",
                    "--max-filesize",
                    "1048576",
                    "--user-agent",
                    "Hummingbird",
                    "--write-out",
                    "\n%{response_code}",
                    url,
                ])
                .output()
                .map_err(error)?;
            if !data.status.success() {
                return Err(format!(
                    "检查更新失败，{}",
                    String::from_utf8_lossy(&data.stderr).trim()
                ));
            }
            let raw = String::from_utf8(data.stdout).map_err(error)?;
            let (body, status) = raw.rsplit_once('\n').ok_or("无法读取更新状态")?;
            match status {
                "404" => Ok(None),
                "200" => serde_json::from_str::<Value>(body).map_err(error)?["tag_name"]
                    .as_str()
                    .map(|s| Some(s.to_owned()))
                    .ok_or_else(|| "未提供版本号".into()),
                _ => Err(format!("检查更新失败，HTTP {status}")),
            }
        })
    })
    .await
    .map_err(error)?
}
fn report(result: Result<(), String>) {
    if let Err(e) = result {
        eprintln!("Hummingbird：{e}")
    }
}
fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn open(app: &AppHandle, route: &str) -> Result<(), String> {
    let win = app.get_webview_window("main").ok_or("主窗口不可用")?;
    win.show()
        .and_then(|_| win.unminimize())
        .and_then(|_| win.set_focus())
        .map_err(error)?;
    if !route.is_empty() {
        win.emit("navigate", route).map_err(error)?;
    }
    Ok(())
}
fn refresh(app: &AppHandle) -> Result<(), String> {
    let tray = app.tray_by_id("bird").ok_or("找不到菜单栏图标")?;
    let state = app.state::<Store>().snapshot()?;
    let menu = Menu::new(app).map_err(error)?;
    let add = |id: &str, title: &str, shortcut: Option<&str>| -> Result<(), String> {
        let item = MenuItem::with_id(app, id, title, true, shortcut).map_err(error)?;
        menu.append(&item).map_err(error)
    };
    for read in state.reads.iter().filter(|r| r.running) {
        add(
            &format!("reads:{}", read.id),
            &format!("🟡 {} 正在查你的时间线", read.agent),
            None,
        )?;
    }
    let seen = if state.settings.seen_at.is_empty() {
        None
    } else {
        Some(chrono::DateTime::parse_from_rfc3339(&state.settings.seen_at).map_err(error)?)
    };
    let mut unread = Vec::new();
    for row in &state.writes {
        let at = chrono::DateTime::parse_from_rfc3339(&row.at).map_err(error)?;
        if seen.is_none_or(|last| at > last) {
            unread.push((at, row));
        }
    }
    unread.sort_by_key(|(at, _)| *at);
    tray.set_title((!unread.is_empty()).then(|| unread.len().to_string()))
        .map_err(error)?;
    for (_, entry) in unread.iter().rev() {
        add(
            &format!("writes:{}", entry.id),
            &format!(
                "{} · {}  {}",
                entry.agent,
                entry.title,
                entry.at.get(11..16).unwrap_or_default()
            ),
            None,
        )?;
    }
    let paused = state.settings.paused;
    add(
        "pause",
        if paused {
            "恢复读写"
        } else {
            "暂停读写"
        },
        None,
    )?;
    add("open", "打开 Hummingbird", None)?;
    add("settings", "设置…", Some("CmdOrCtrl+,"))?;
    add("quit", "退出 Hummingbird", Some("CmdOrCtrl+Q"))?;
    tray.set_menu(Some(menu)).map_err(error)?;
    let mut bird = Image::from_bytes(include_bytes!("../icons/36x36.png")).map_err(error)?;
    if paused {
        let mut rgba = bird.rgba().to_vec();
        for px in rgba.chunks_exact_mut(4) {
            px[3] /= 2;
        }
        bird = Image::new_owned(rgba, 36, 36);
    }
    tray.set_icon_templated(Some(bird)).map_err(error)
}
fn handle_menu(app: &AppHandle, id: &str) -> Result<(), String> {
    match id {
        "quit" => app.exit(0),
        "pause" => {
            let db = app.state::<Store>();
            let paused = db.snapshot()?.settings.paused;
            db.apply(&json!({"type":"settings","data":{"paused":!paused}}))?;
            app.emit("changed", ()).map_err(error)?;
            refresh(app)?;
        }
        route if route.starts_with("writes:") || route.starts_with("reads:") => open(app, route)?,
        "open" => open(app, "")?,
        "settings" => open(app, "settings")?,
        _ => {}
    }
    Ok(())
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::{fs, os::unix::fs::OpenOptionsExt};
    let dir = match env::var_os("HUMMINGBIRD_HOME") {
        Some(path) => PathBuf::from(path),
        None => env::home_dir()
            .ok_or("找不到用户目录")?
            .join("Library/Application Support/Hummingbird"),
    };
    // Concurrent bridges can both see a cold App. Only the lock holder may
    // open the library or own the socket, including during Tauri setup.
    if dir.is_symlink() {
        return Err("数据目录不能是符号链接".into());
    }
    fs::create_dir_all(&dir)?;
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(dir.join("instance.lock"))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(fs::TryLockError::WouldBlock) => return Ok(()),
        Err(fs::TryLockError::Error(e)) => return Err(e.into()),
    }
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            snapshot,
            search,
            preview,
            apply,
            export_library,
            check_updates
        ])
        .setup(move |app| {
            app.manage(Store::open(dir)?);
            hummingbird::serve(app.handle().clone(), app.state::<Store>().dir.clone())?;
            let window = app.get_webview_window("main").ok_or("无法加载主窗口")?;
            window_vibrancy::apply_vibrancy(
                &window,
                window_vibrancy::NSVisualEffectMaterial::Sidebar,
                None,
                None,
            )?;
            TrayIconBuilder::with_id("bird")
                .icon_templated(Image::from_bytes(include_bytes!("../icons/36x36.png"))?)
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        let db = app.state::<Store>();
                        report(db.apply(&json!({"type":"seen"})).and_then(|_| {
                            tray.set_title(None::<String>).map_err(error)?;
                            app.emit_to("main", "changed", ()).map_err(error)
                        }));
                    }
                })
                .on_menu_event(|app, event| report(handle_menu(app, event.id.as_ref())))
                .build(app)?;
            refresh(app.handle())?;
            let handle = app.handle().clone();
            app.listen("changed", move |_| report(refresh(&handle)));
            if !env::args().any(|arg| arg == "--background") {
                open(app.handle(), "")?;
            }
            Ok(())
        })
        .on_window_event(|win, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                report(win.hide().map_err(error));
            }
        })
        .build(tauri::generate_context!())?;
    app.run(|app, event| {
        if let RunEvent::Reopen { .. } = event {
            report(open(app, ""))
        }
    });
    Ok(())
}
