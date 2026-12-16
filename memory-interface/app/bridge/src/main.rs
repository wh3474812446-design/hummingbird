mod schema;

use hummingbird_bridge::{
    APP, APPROVAL, Reply, Request, TOOLS,
    identity::{self, Client},
    receive, rules, send, socket_path,
};
use rmcp::{
    ServerHandler, ServiceExt,
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ErrorData,
        Implementation, ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig,
    },
    service::{RequestContext, RoleServer},
};
use serde_json::Value;
use std::{
    env,
    io::{self, ErrorKind},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

fn connect(dir: &Path) -> io::Result<UnixStream> {
    let app = env::current_exe()?.with_file_name(APP);
    let path = socket_path(dir);
    let stream = match UnixStream::connect(&path) {
        Ok(s) => s,
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused) => {
            // Never inherit the MCP reader/writer into the GUI process.
            let mut child = Command::new(&app)
                .arg("--background")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?;
            let mut result = Err(e);
            for _ in 0..50 {
                thread::sleep(Duration::from_millis(100));
                result = UnixStream::connect(&path);
                if !matches!(&result,Err(e) if matches!(e.kind(),ErrorKind::NotFound|ErrorKind::ConnectionRefused))
                {
                    break;
                }
                if let Some(status) = child.try_wait()? {
                    if !status.success() {
                        return Err(io::Error::other(format!("Hummingbird 启动失败 ({status})")));
                    }
                    // Another launcher won the startup lock. Wait for its socket.
                }
            }
            result?
        }
        Err(e) => return Err(e),
    };
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    identity::peer(&stream, &app)?;
    Ok(stream)
}

struct Link {
    socket: UnixStream,
    dir: PathBuf,
    client: Client,
}

impl Link {
    fn open() -> io::Result<Self> {
        let client = Client::from_bridge(std::process::id() as i32)?;
        let dir = match env::var_os("HUMMINGBIRD_HOME") {
            Some(d) => PathBuf::from(d),
            None => env::home_dir()
                .ok_or_else(|| io::Error::other("找不到用户目录"))?
                .join("Library/Application Support/Hummingbird"),
        };
        let socket = connect(&dir)?;
        let token = identity::read_token(&dir, &client.id)?;
        send(&socket, &Request::Connect { token })?;
        match receive::<Reply>(&socket)? {
            Ok(_) => {}
            Err(msg) if msg == APPROVAL => {}
            Err(msg) => return Err(io::Error::new(ErrorKind::PermissionDenied, msg)),
        }
        Ok(Self {
            socket,
            dir,
            client,
        })
    }

    fn call(&self, tool: String, args: Value) -> io::Result<Reply> {
        let token = identity::read_token(&self.dir, &self.client.id)?;
        send(&self.socket, &Request::Call { tool, args, token })?;
        receive(&self.socket)
    }
}

struct Server(Arc<Mutex<Result<Link, String>>>);

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        let info = ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(
                "hummingbird",
                env!("CARGO_PKG_VERSION"),
            ));
        match rules::chapter("A.1") {
            Ok(text) => info.with_instructions(text),
            Err(e) => {
                eprintln!("Hummingbird 服务说明不可用，{e}");
                info
            }
        }
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(schema::definitions()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        if !TOOLS.contains(&request.name.as_ref()) {
            return Err(ErrorData::invalid_params("未知的 Hummingbird 工具", None));
        }
        let connection = self.0.clone();
        let response = tokio::task::spawn_blocking(move || -> Reply {
            let mut guard = connection.lock().map_err(|_| "本次连接失效，请重新连接")?;
            let link = guard.as_ref().map_err(Clone::clone)?;
            let args = Value::Object(request.arguments.unwrap_or_default());
            match link.call(request.name.into_owned(), args) {
                Ok(result) => result,
                Err(e) => {
                    // A timed-out response must never become the next request's data.
                    // Do not retry writes automatically.
                    let error = format!(
                        "与 Hummingbird 的连接中断，操作结果未知，请先在 App 核对再重新连接（{e}）"
                    );
                    *guard = Err(error.clone());
                    Err(error)
                }
            }
        })
        .await
        .map_err(|_| ErrorData::internal_error("Hummingbird 转发任务中断", None))?;

        let reminder = format!("（规范 {}）{}", rules::VERSION, rules::REMINDER);
        let result = match response {
            Ok(mut data) => {
                if let Some(obj) = data.as_object_mut() {
                    obj.insert("reminder".into(), Value::String(reminder));
                    CallToolResult::structured(data)
                } else {
                    CallToolResult::success(vec![ContentBlock::text(format!("{data}\n{reminder}"))])
                }
            }
            Err(mut message) => {
                if message != APPROVAL && message != "用户没有批准" {
                    message.push_str(&format!("\n{reminder}"));
                }
                CallToolResult::error(vec![ContentBlock::text(message)])
            }
        };
        Ok(result.into())
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Keep discovery available even if the service or its instructions fail.
    let link = Link::open().map_err(|e| format!("Hummingbird 连接失败，{e}"));
    let server = Server(Arc::new(Mutex::new(link)));
    server
        .serve(rmcp::transport::stdio())
        .await?
        .waiting()
        .await?;
    Ok(())
}
