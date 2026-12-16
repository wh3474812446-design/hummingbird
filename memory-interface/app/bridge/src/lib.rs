//! Shared by the two executables. This crate never opens the memory database.
pub mod identity;
pub mod rules;

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::{
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

pub const BRIDGE: &str = "hummingbird-bridge";
pub const APP: &str = "hummingbird";
pub const APPROVAL: &str = "请在 Hummingbird 里批准";
pub const TOOLS: [&str; 10] = [
    "recall",
    "record_scene",
    "remember",
    "manage_stage",
    "update_model",
    "search_timeline",
    "forget",
    "tidy",
    "import",
    "read_rules",
];

/// Where the library lives. The app and the bridge must always resolve the same directory.
pub fn data_dir() -> io::Result<PathBuf> {
    match std::env::var_os("HUMMINGBIRD_HOME") {
        Some(dir) => Ok(PathBuf::from(dir)),
        None => std::env::home_dir()
            .map(|home| home.join("Library/Application Support/Hummingbird"))
            .ok_or_else(|| io::Error::other("找不到用户目录")),
    }
}

pub fn socket_path(dir: &Path) -> PathBuf {
    dir.join("mcp.sock")
}

// A session lives on one socket. There is deliberately no client, session,
// permission, or database parameter on a call.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Request {
    Connect {
        token: String,
    },
    Call {
        tool: String,
        args: Value,
        token: String,
    },
}
pub type Reply = Result<Value, String>;

const MAX_FRAME: usize = 4 * 1024 * 1024;

pub fn send(mut out: impl Write, message: &impl Serialize) -> io::Result<()> {
    let data = serde_json::to_vec(message)?;
    if data.len() > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "单次请求或结果超过 4 MiB，请分批",
        ));
    }
    out.write_all(&(data.len() as u32).to_be_bytes())?;
    out.write_all(&data)
}

pub fn receive<T: DeserializeOwned>(mut input: impl Read) -> io::Result<T> {
    let mut len = [0; 4];
    input.read_exact(&mut len)?;
    let len = u32::from_be_bytes(len) as usize;
    if len == 0 || len > MAX_FRAME {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "消息长度无效"));
    }
    let mut data = vec![0; len];
    input.read_exact(&mut data)?;
    Ok(serde_json::from_slice(&data)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_bounded_and_do_not_accept_a_claimed_identity() {
        let mut data = Vec::new();
        send(
            &mut data,
            &Request::Connect {
                token: "abc".into(),
            },
        )
        .unwrap();
        send(
            &mut data,
            &serde_json::json!({"Connect":{"token":"abc","client":"Codex"}}),
        )
        .unwrap();
        let mut input = &data[..];
        assert!(
            matches!(receive::<Request>(&mut input), Ok(Request::Connect { token }) if token == "abc")
        );
        assert!(receive::<Request>(&mut input).is_err());
        assert_eq!(
            receive::<Value>(&u32::MAX.to_be_bytes()[..])
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
    }
}
