//! Local database backups. A backup is a full SQLite copy written with VACUUM INTO.

use chrono::Local;
use rusqlite::Connection;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub fn backups_dir(db_path: &Path) -> PathBuf {
    db_path
        .parent()
        .map(|parent| parent.join("backups"))
        .unwrap_or_else(|| PathBuf::from("backups"))
}

fn sql_quote(path: &Path) -> String {
    path.display().to_string().replace('\'', "''")
}

pub fn create_backup(db_path: &Path) -> Result<String, String> {
    let dir = backups_dir(db_path);
    fs::create_dir_all(&dir).map_err(|err| format!("Could not create the backup folder: {err}"))?;
    let stamp = Local::now().format("%Y%m%d-%H%M%S").to_string();
    let mut name = format!("tempo-backup-{stamp}.db");
    let mut n = 1;
    while dir.join(&name).exists() {
        n += 1;
        name = format!("tempo-backup-{stamp}-{n}.db");
    }
    let target = dir.join(&name);
    let conn = Connection::open(db_path).map_err(|err| format!("Could not open the database: {err}"))?;
    conn.busy_timeout(Duration::from_secs(10))
        .map_err(|err| format!("Could not open the database: {err}"))?;
    let _: String = conn
        .query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |row| row.get(0))
        .unwrap_or_default();
    let sql = format!("VACUUM INTO '{}'", sql_quote(&target));
    conn.execute_batch(&sql)
        .map_err(|err| format!("Could not write the backup file: {err}"))?;
    Ok(name)
}

pub fn list_backups(db_path: &Path) -> Vec<(String, u64, String)> {
    let dir = backups_dir(db_path);
    let mut items = Vec::new();
    let Ok(entries) = fs::read_dir(&dir) else {
        return items;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("db") {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let meta = entry.metadata().ok();
        let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let modified = meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| {
                chrono::DateTime::<chrono::Local>::from(std::time::UNIX_EPOCH + d)
                    .format("%Y-%m-%dT%H:%M:%S")
                    .to_string()
            })
            .unwrap_or_default();
        items.push((name.to_string(), size, modified));
    }
    items.sort_by(|a, b| b.0.cmp(&a.0));
    items
}

pub fn prune_backups(db_path: &Path, keep: usize) {
    let keep = keep.max(1);
    let dir = backups_dir(db_path);
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    let mut files: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("db") {
                return None;
            }
            let name = path.file_name()?.to_str()?.to_string();
            Some((name, path))
        })
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in files.into_iter().skip(keep) {
        let _ = fs::remove_file(path);
    }
}

fn valid_backup_name(name: &str) -> bool {
    !name.is_empty()
        && name.ends_with(".db")
        && !name.contains('/')
        && !name.contains('\\')
        && name != "."
        && name != ".."
}

pub fn restore_backup(db_path: &Path, name: &str) -> Result<(), String> {
    if !valid_backup_name(name) {
        return Err("Choose a valid backup file.".to_string());
    }
    let source = backups_dir(db_path).join(name);
    if !source.is_file() {
        return Err("This backup file no longer exists.".to_string());
    }
    // Check that the backup is a readable SQLite file before replacing anything.
    let check = Connection::open(&source).map_err(|_| "This backup file is not a valid database.".to_string())?;
    let check_result: Result<i64, _> = check.query_row("SELECT COUNT(*) FROM employees", [], |row| row.get(0));
    drop(check);
    if check_result.is_err() {
        return Err("This backup file does not contain Tempo data.".to_string());
    }

    let temp = db_path.with_extension("restore.tmp");
    let _ = fs::remove_file(&temp);
    {
        let conn = Connection::open(&source).map_err(|err| format!("Could not open the backup: {err}"))?;
        let sql = format!("VACUUM INTO '{}'", sql_quote(&temp));
        conn.execute_batch(&sql)
            .map_err(|err| format!("Could not prepare the restore: {err}"))?;
    }
    let wal = db_path.with_extension("db-wal");
    let shm = db_path.with_extension("db-shm");
    let _ = fs::remove_file(&wal);
    let _ = fs::remove_file(&shm);
    fs::rename(&temp, db_path).map_err(|err| {
        let _ = fs::remove_file(&temp);
        format!("Could not replace the database: {err}")
    })?;
    Ok(())
}
