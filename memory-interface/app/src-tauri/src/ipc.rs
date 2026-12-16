//! The only external entry point into the app. Bind a session to one verified
//! local stream; never pass the GUI's mutation interface through to MCP.
use crate::Store;
use hummingbird_bridge::{
    identity::{self, Client},
    receive, send, socket_path, Reply, Request, APPROVAL, BRIDGE, TOOLS,
};
use serde_json::Value;
use std::{
    env, fs,
    io::{self, ErrorKind, Write},
    os::unix::{
        fs::{FileTypeExt, OpenOptionsExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    thread,
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager};

pub fn rules(args: Value) -> Reply {
    hummingbird_bridge::rules::read(args)
}

pub fn set_token(dir: &Path, client: &str, token: &str) -> Result<(), String> {
    identity::set_token(dir, client, token).map_err(|e| format!("保存接入配置失败，{e}"))
}

fn onboarding(bridge: &Path) -> io::Result<()> {
    if env::var_os("HUMMINGBIRD_HOME").is_some() {
        return Ok(());
    }
    let dir = env::home_dir()
        .ok_or_else(|| io::Error::other("找不到用户目录"))?
        .join(".hummingbird");
    fs::create_dir_all(&dir)?;
    let mut file = match fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(dir.join("README.md"))
    {
        Err(e) if e.kind() == ErrorKind::AlreadyExists => return Ok(()),
        result => result?,
    };
    let path = bridge
        .to_str()
        .ok_or_else(|| io::Error::other("接口路径无效"))?;
    let quoted = path.replace('\'', "'\\''");
    writeln!(file, "# Hummingbird 本机接入\n
只走本机 MCP 接口，不要直接读写数据文件。请由 Agent 主程序直接启动接口，勿通过 shell 包装。\n
- Codex 登记命令为 `codex mcp add hummingbird -- '{quoted}'`。
- DeepSeek Harness 在 `~/.dsh/profiles/desktop/cordis.patch.yml` 中登记名为 hummingbird 的 stdio 服务，command 填 `{path}`，再重启。\n
首次连接请用户在 Hummingbird 里批准。令牌由 App 管理。会话开始时调用 recall，拿不准时调用 read_rules。")?;
    file.sync_all()
}

fn bind(path: &Path) -> io::Result<UnixListener> {
    let listener = match UnixListener::bind(path) {
        Err(e) if e.kind() == ErrorKind::AddrInUse => {
            // Only unlink a stale socket. Never replace a file, a symlink,
            // another live instance's socket, or a path we cannot inspect.
            if !fs::symlink_metadata(path)?.file_type().is_socket()
                || !matches!(UnixStream::connect(path), Err(ref err) if err.kind() == ErrorKind::ConnectionRefused)
            {
                return Err(e);
            }
            fs::remove_file(path)?;
            UnixListener::bind(path)?
        }
        other => other?,
    };
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

fn bridge_path() -> Result<PathBuf, String> {
    env::current_exe()
        .map(|exe| exe.with_file_name(BRIDGE))
        .map_err(|e| format!("无法定位蜂鸟接口，{e}"))
}

pub fn connection_info() -> Result<Value, String> {
    let bridge = bridge_path()?;
    let file = bridge
        .metadata()
        .map_err(|e| format!("找不到蜂鸟接口程序，{e}"))?;
    if !file.is_file() || file.permissions().mode() & 0o111 == 0 {
        return Err("蜂鸟接口程序不可执行，请检查安装。".into());
    }
    let command = bridge.to_str().ok_or("接口路径无效")?;
    // The clipboard needs the executable, never the database directory or credentials.
    Ok(serde_json::json!({"command":command,"isolated":env::var_os("HUMMINGBIRD_HOME").is_some()}))
}

pub fn start(app: AppHandle, dir: PathBuf) -> Result<(), String> {
    let bridge = bridge_path()?;
    let listener = bind(&socket_path(&dir)).map_err(|e| format!("无法启用本机 MCP 接口，{e}"))?;
    onboarding(&bridge).map_err(|e| format!("接入说明创建失败，{e}"))?;
    thread::Builder::new()
        .name("mcp-listener".into())
        .spawn(move || {
            for incoming in listener.incoming() {
                let socket = match incoming {
                    Ok(socket) => socket,
                    Err(e) => {
                        eprintln!("本机连接失败，{e}");
                        thread::sleep(Duration::from_millis(250));
                        continue;
                    }
                };
                let app = app.clone();
                let bridge = bridge.clone();
                let task = thread::Builder::new()
                    .name("mcp-session".into())
                    .spawn(move || {
                        if let Err(e) = serve(&app, &socket, &bridge) {
                            if !matches!(
                                e.kind(),
                                ErrorKind::UnexpectedEof
                                    | ErrorKind::BrokenPipe
                                    | ErrorKind::ConnectionReset
                            ) {
                                eprintln!("本机接口连接终止，{e}");
                            }
                        }
                    });
                if let Err(e) = task {
                    eprintln!("无法启动本机会话，{e}");
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn changed(app: &AppHandle) {
    if let Err(e) = app.emit("changed", ()) {
        eprintln!("通知窗口更新失败，{e}");
    }
}

fn serve(app: &AppHandle, socket: &UnixStream, bridge: &Path) -> io::Result<()> {
    socket.set_write_timeout(Some(Duration::from_secs(10)))?;
    socket.set_read_timeout(Some(Duration::from_secs(10)))?;
    let pid = identity::peer(socket, bridge)?;
    let client = Client::from_bridge(pid)?;
    let Request::Connect { token } = receive(socket)? else {
        return Err(io::Error::other("请先建立连接"));
    };
    let db = app.state::<Store>();
    let mut request = String::new();
    let mut session = db.begin_connection(
        &client.id,
        &client.name,
        &client.path,
        &token,
        &mut request,
        false,
    );
    changed(app);
    let initial: Reply = session.as_ref().map(|_| Value::Null).map_err(Clone::clone);
    send(socket, &initial)?;
    if let Err(reason) = initial {
        if reason != APPROVAL {
            return Ok(());
        }
        if let Some(window) = app.get_webview_window("main") {
            if let Err(e) = window.show().and_then(|_| window.set_focus()) {
                eprintln!("接入请求窗口打开失败，{e}");
            }
        }
    }
    socket.set_read_timeout(None)?;
    loop {
        let Request::Call { tool, args, token } = receive(socket)? else {
            return Err(io::Error::other("不可重复握手"));
        };
        if identity::peer(socket, bridge)? != pid || Client::from_bridge(pid)? != client {
            return Err(io::Error::new(
                ErrorKind::PermissionDenied,
                "接入程序已变化",
            ));
        }
        if matches!(&session, Err(msg) if msg == APPROVAL) {
            // Only an approval may complete the pending handshake. A denial
            // is final for this stream; further calls cannot prompt again.
            session = match db.status(&client.id).as_deref() {
                Ok("待批准") => Err(APPROVAL.into()),
                Ok("已批准") if !token.is_empty() => {
                    db.complete_approval(&client.id, &client.name, &client.path, &token, &request)
                }
                Ok("已批准") => Err("令牌缺失，请重新连接".into()),
                Ok("已拒绝") => Err("用户没有批准".into()),
                Ok("已暂停") => Err("用户已暂停读写".into()),
                Ok("已撤销") => Err("用户已撤销授权".into()),
                _ => Err("无法核对授权状态".into()),
            };
        }
        let result = match &mut session {
            Err(e) => Err(e.clone()),
            Ok(_) if !TOOLS.contains(&tool.as_str()) || !args.is_object() => {
                Err("工具或参数无效".into())
            }
            Ok(sess) if tool == "search_timeline" => {
                db.begin_timeline(sess, &args).and_then(|_| {
                    changed(app);
                    db.call(sess, &tool, args)
                })
            }
            Ok(sess) => db.call(sess, &tool, args),
        };
        changed(app);
        send(socket, &result)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_replace_files_or_live_socket() {
        let dir = tempfile::tempdir().unwrap();
        let path = socket_path(dir.path());
        fs::write(&path, "existing").unwrap();
        assert!(bind(&path).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "existing");
        fs::remove_file(&path).unwrap();
        let listener = bind(&path).unwrap();
        assert!(bind(&path).is_err());
        drop(listener);
        assert!(bind(&path).is_ok());
    }
}
