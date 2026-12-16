//! macOS provides both sides of a local socket with the peer PID. The app
//! resolves the bridge's parent itself. MCP clientInfo is never an identity.
use sha2::{Digest, Sha256};
use std::{
    ffi::OsString,
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    mem::{MaybeUninit, size_of},
    os::{
        fd::AsRawFd,
        unix::{
            ffi::OsStringExt,
            fs::{MetadataExt, OpenOptionsExt},
            net::UnixStream,
        },
    },
    path::{Path, PathBuf},
};

fn denied(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, reason)
}

fn uid() -> u32 {
    // SAFETY: geteuid has no input and always returns the calling process's uid.
    unsafe { libc::geteuid() }
}

pub fn peer(stream: &UnixStream, expected: &Path) -> io::Result<i32> {
    let mut owner = 0;
    let mut group = 0;
    let mut pid: libc::pid_t = 0;
    let mut size = size_of::<libc::pid_t>() as libc::socklen_t;
    // SAFETY: the fd is borrowed from a live socket and both calls receive
    // writable pointers to properly sized native values.
    unsafe {
        if libc::getpeereid(stream.as_raw_fd(), &mut owner, &mut group) != 0
            || libc::getsockopt(
                stream.as_raw_fd(),
                libc::SOL_LOCAL,
                libc::LOCAL_PEERPID,
                (&mut pid as *mut libc::pid_t).cast(),
                &mut size,
            ) != 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    if owner != uid()
        || size as usize != size_of::<libc::pid_t>()
        || executable(pid)? != expected.canonicalize()?
    {
        return Err(denied("本机通信对端与安装的程序不一致"));
    }
    Ok(pid)
}

fn executable(pid: i32) -> io::Result<PathBuf> {
    if pid <= 1 {
        return Err(denied("无法确定程序"));
    }
    let mut path = [0_u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: proc_pidpath writes at most path.len() bytes including its nul.
    let n = unsafe { libc::proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32) };
    if n <= 0 || n as usize >= path.len() {
        return Err(denied("无法核对本机进程路径"));
    }
    PathBuf::from(OsString::from_vec(path[..n as usize].to_vec())).canonicalize()
}

fn process(pid: i32) -> io::Result<libc::proc_bsdinfo> {
    let mut info = MaybeUninit::<libc::proc_bsdinfo>::uninit();
    let size = size_of::<libc::proc_bsdinfo>() as i32;
    // SAFETY: PROC_PIDTBSDINFO returns exactly this native struct. We only
    // read the output on a complete write.
    let info = unsafe {
        if libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        ) != size
        {
            return Err(denied("无法核对本机进程信息"));
        }
        info.assume_init()
    };
    if info.pbi_uid != uid() || info.pbi_pid != pid as u32 {
        return Err(denied("连接来自其他用户"));
    }
    Ok(info)
}

#[derive(PartialEq, Eq, Debug)]
pub struct Client {
    pub id: String,
    pub name: String,
    pub path: String,
    pid: i32,
    started: (u64, u64),
}

impl Client {
    pub fn from_bridge(bridge_pid: i32) -> io::Result<Self> {
        let pid = process(bridge_pid)?.pbi_ppid as i32;
        let path = executable(pid)?;
        let info = process(pid)?;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| denied("客户端路径无效"))?;
        // Shared interpreters cannot uniquely identify the script that
        // launched us. Granting all scripts using that interpreter is unsafe.
        let lower = name.to_ascii_lowercase();
        if lower.starts_with("python")
            || matches!(
                lower.as_str(),
                "sh" | "bash"
                    | "zsh"
                    | "fish"
                    | "dash"
                    | "ksh"
                    | "node"
                    | "nodejs"
                    | "ruby"
                    | "perl"
                    | "deno"
                    | "bun"
                    | "java"
                    | "php"
                    | "osascript"
            )
        {
            return Err(denied(
                "只能识别到共享解释器，请由 Agent 主程序直接启动 Hummingbird 接口",
            ));
        }
        let file = fs::metadata(&path)?;
        let path = path.to_str().ok_or_else(|| denied("客户端路径无效"))?;
        // A replacement executable at the same path must request approval
        // again. The PID and start time below only identify the live session.
        let identity = format!(
            "{path}\0{}:{}:{}:{}:{}",
            file.dev(),
            file.ino(),
            file.len(),
            file.mtime(),
            file.mtime_nsec()
        );
        Ok(Self {
            id: format!("{:x}", Sha256::digest(identity.as_bytes())),
            name: name.to_string(),
            path: path.to_string(),
            pid,
            started: (info.pbi_start_tvsec, info.pbi_start_tvusec),
        })
    }
}

fn token_path(dir: &Path, client: &str) -> io::Result<PathBuf> {
    if client.is_empty() {
        return Err(denied("缺少客户端身份"));
    }
    // Only a fixed length hash is ever used as a file name.
    Ok(dir.join(format!("mcp-{:x}.token", Sha256::digest(client.as_bytes()))))
}

pub fn set_token(dir: &Path, client: &str, token: &str) -> io::Result<()> {
    let path = token_path(dir, client)?;
    if token.is_empty() {
        return match fs::remove_file(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        };
    }
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(token.as_bytes())?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}

pub fn read_token(dir: &Path, client: &str) -> io::Result<String> {
    let path = token_path(dir, client)?;
    let mut file = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
    {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(String::new()),
        result => result?,
    };
    let meta = file.metadata()?;
    if !meta.is_file()
        || meta.uid() != uid()
        || meta.mode() & 0o077 != 0
        || !(1..=4096).contains(&meta.len())
    {
        return Err(denied("令牌文件异常，已拒绝连接"));
    }
    let mut token = String::new();
    file.read_to_string(&mut token)?;
    Ok(token)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_is_private_scoped_rotatable_and_revocable() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let id = "../foo";
        assert_eq!(read_token(dir, id).unwrap(), "");
        set_token(dir, id, "first").unwrap();
        assert_eq!(read_token(dir, id).unwrap(), "first");
        assert_eq!(read_token(dir, "other").unwrap(), "");
        assert_eq!(token_path(dir, id).unwrap().parent(), Some(dir));
        set_token(dir, id, "second").unwrap();
        assert_eq!(read_token(dir, id).unwrap(), "second");
        set_token(dir, id, "").unwrap();
        assert_eq!(read_token(dir, id).unwrap(), "");
        std::os::unix::fs::symlink("other", token_path(dir, id).unwrap()).unwrap();
        assert_eq!(
            read_token(dir, id).unwrap_err().raw_os_error(),
            Some(libc::ELOOP)
        );
    }

    #[test]
    fn real_socket_peer_is_verified_against_installed_binary() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("test");
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let client = UnixStream::connect(&path).unwrap();
        let (server, _) = listener.accept().unwrap();
        let exe = std::env::current_exe().unwrap();
        for socket in [&server, &client] {
            assert_eq!(peer(socket, &exe).unwrap(), std::process::id() as i32);
            assert_eq!(
                peer(socket, Path::new("/bin/sh")).unwrap_err().kind(),
                io::ErrorKind::PermissionDenied
            );
        }
    }
}
