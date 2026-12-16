//! Snapshot through SQLite so committed WAL pages are included. Never replace
//! an existing file or rotate the pre-restore safety copy.
use chrono::{DateTime, Utc};
use rusqlite::{Connection, MAIN_DB};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

type Error = Box<dyn std::error::Error>;
const WEEK: i64 = 7 * 24 * 60 * 60;
const KEEP: usize = 5;

fn snapshot(conn: &Connection, dir: &Path) -> Result<NamedTempFile, Error> {
    let tmp = NamedTempFile::new_in(dir)?;
    conn.backup(MAIN_DB, tmp.path(), None)?;
    {
        let copy = Connection::open(tmp.path())?;
        copy.execute_batch("PRAGMA journal_mode=DELETE")?;
        let check: String = copy.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
        if check != "ok" {
            return Err("备份完整性检查失败".into());
        }
    }
    tmp.as_file()
        .set_permissions(fs::Permissions::from_mode(0o400))?;
    tmp.as_file().sync_all()?;
    Ok(tmp)
}

pub fn backup(conn: &Connection, path: &Path) -> Result<(), String> {
    let dir = path.parent().ok_or("备份文件路径无效")?;
    let copy = snapshot(conn, dir).map_err(|e| format!("导回前备份失败，{e}"))?;
    copy.persist_noclobber(path)
        .map_err(|e| format!("无法保存备份，未覆盖现有文件（{e}）"))?;
    Ok(())
}

fn digest(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut sha = Sha256::new();
    io::copy(&mut file, &mut sha)?;
    Ok(format!("{:x}", sha.finalize()))
}

fn prefix(conn: &Connection) -> Result<String, Error> {
    // Backups of other databases in a shared folder have a separate rotation.
    let owner = match conn.path().filter(|p| !p.is_empty()) {
        Some(path) => {
            let info = fs::metadata(path)?;
            format!("{}-{}", info.dev(), info.ino())
        }
        None => "memory".into(),
    };
    Ok(format!("Hummingbird-weekly-{owner}-"))
}

fn rotate(conn: &Connection, dir: &Path, now: i64) -> Result<(), Error> {
    let prefix = prefix(conn)?;
    let mut owned: Vec<(i64, PathBuf, String)> = vec![];
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let name = entry.file_name();
        let Some((stamp, hash)) = name
            .to_str()
            .and_then(|s| s.strip_prefix(&prefix))
            .and_then(|s| s.strip_suffix(".sqlite3"))
            .and_then(|s| s.split_once('-'))
        else {
            continue;
        };
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let Ok(stamp) = DateTime::parse_from_str(stamp, "%Y%m%dT%H%M%S%z") else {
            continue;
        };
        owned.push((stamp.timestamp(), entry.path(), hash.to_owned()));
    }
    owned.sort_by_key(|entry| entry.0);
    if owned.last().is_none_or(|(t, _, _)| now - t >= WEEK) {
        let tmp = snapshot(conn, dir)?;
        let hash = digest(tmp.path())?;
        let stamp = DateTime::<Utc>::from_timestamp(now, 0)
            .ok_or("备份时间无效")?
            .format("%Y%m%dT%H%M%S%z");
        let path = dir.join(format!("{prefix}{stamp}-{hash}.sqlite3"));
        tmp.persist_noclobber(&path)?;
        owned.push((now, path, hash));
    }
    // Never remove anything until a new copy has been successfully published.
    for (_, path, hash) in owned.iter().take(owned.len().saturating_sub(KEEP)) {
        let metadata = fs::symlink_metadata(path)?;
        if !metadata.is_file() || metadata.mode() & 0o777 != 0o400 || digest(path)? != *hash {
            return Err(format!("备份已被修改，保留文件并停止轮换：{}", path.display()).into());
        }
        fs::remove_file(path)?;
    }
    Ok(())
}

pub fn weekly(conn: &Connection, dir: &Path) -> Result<(), String> {
    rotate(conn, dir, Utc::now().timestamp()).map_err(|e| format!("每周备份失败，{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(path: &Path) -> i64 {
        let db =
            Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        db.query_row("SELECT count(*) FROM entries", [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn six_weeks_keep_five_consistent_snapshots_and_preserve_other_files() {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join("weekly");
        fs::create_dir(&dir).unwrap();
        let db = Connection::open(home.path().join("memory.sqlite3")).unwrap();
        db.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE entries(id INTEGER)")
            .unwrap();
        let other = dir.join("Hummingbird-weekly-user.sqlite3");
        let restore = dir.join("restore.sqlite3");
        fs::write(&other, b"existing").unwrap();
        backup(&db, &restore).unwrap();
        let start = 1_760_000_000;
        for i in 0..6 {
            db.execute("INSERT INTO entries VALUES(?)", [i]).unwrap();
            rotate(&db, &dir, start + i * WEEK).unwrap();
            rotate(&db, &dir, start + i * WEEK + WEEK - 1).unwrap();
        }
        let mut counts = vec![];
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path != restore && path != other {
                assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o400);
                counts.push(value(&path));
            }
        }
        counts.sort_unstable();
        assert_eq!(counts, vec![2, 3, 4, 5, 6]);
        assert_eq!(value(&restore), 0);
        assert!(backup(&db, &other).is_err());
        assert_eq!(fs::read(&other).unwrap(), b"existing");
        assert!(weekly(&db, &dir.join("missing")).is_err());
    }

    #[test]
    fn backup_failure_never_removes_the_five_existing_copies() {
        let dir = tempfile::tempdir().unwrap();
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE entries(id INTEGER)")
            .unwrap();
        for i in 0..5 {
            rotate(&db, dir.path(), 1_760_000_000 + i * WEEK).unwrap();
        }
        db.execute_batch("BEGIN IMMEDIATE; INSERT INTO entries VALUES(7)")
            .unwrap();
        assert!(rotate(&db, dir.path(), 1_760_000_000 + 5 * WEEK).is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 5);
        db.execute_batch("ROLLBACK").unwrap();
    }
}
