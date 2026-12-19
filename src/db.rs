use crate::device::DeviceSnapshot;
use crate::error::AppResult;
use crate::models::{DeviceInfo, Settings, SettingsUpdate, SyncResult};
use chrono::Datelike;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::time::Duration;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS employees (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    pin TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    department TEXT NOT NULL DEFAULT '',
    role TEXT NOT NULL DEFAULT '',
    active INTEGER NOT NULL DEFAULT 1,
    rule_type TEXT NOT NULL DEFAULT 'single',
    required_minutes INTEGER,
    hourly_rate REAL,
    overtime_rate REAL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS shifts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    start_time TEXT NOT NULL,
    end_time TEXT NOT NULL,
    crosses_midnight INTEGER NOT NULL DEFAULT 0,
    color TEXT NOT NULL DEFAULT '#3b82f6',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS employee_shifts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    employee_id INTEGER NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
    shift_id INTEGER NOT NULL REFERENCES shifts(id) ON DELETE CASCADE,
    day_of_week INTEGER,
    effective_date TEXT,
    effective_from TEXT NOT NULL,
    effective_to TEXT,
    created_at TEXT NOT NULL,
    UNIQUE(employee_id, day_of_week, effective_date, effective_from)
);

CREATE TABLE IF NOT EXISTS leave_types (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE,
    color TEXT NOT NULL DEFAULT '#8b5cf6',
    requires_approval INTEGER NOT NULL DEFAULT 1,
    paid INTEGER NOT NULL DEFAULT 1,
    max_days_per_year INTEGER,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS leave_requests (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    employee_id INTEGER NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
    leave_type_id INTEGER NOT NULL REFERENCES leave_types(id) ON DELETE CASCADE,
    from_date TEXT NOT NULL,
    to_date TEXT NOT NULL,
    reason TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'pending',
    approver TEXT,
    approved_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS holidays (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    date TEXT NOT NULL,
    is_recurring INTEGER NOT NULL DEFAULT 0,
    description TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    UNIQUE(date, name)
);

CREATE TABLE IF NOT EXISTS admin_users (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    username TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    totp_secret TEXT,
    role TEXT NOT NULL DEFAULT 'admin',
    active INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    last_login_at TEXT
);

CREATE TABLE IF NOT EXISTS attendance_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    pin TEXT NOT NULL,
    punch_time TEXT NOT NULL,
    source TEXT NOT NULL DEFAULT 'device',
    verify_mode TEXT NOT NULL DEFAULT '',
    punch_state INTEGER,
    note TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    UNIQUE(pin, punch_time, source)
);

CREATE TABLE IF NOT EXISTS sessions (
    token TEXT PRIMARY KEY,
    admin_user_id INTEGER,
    created_at TEXT NOT NULL,
    expires_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS audit_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    at TEXT NOT NULL,
    actor TEXT NOT NULL DEFAULT 'admin',
    action TEXT NOT NULL,
    entity TEXT NOT NULL DEFAULT '',
    entity_id TEXT NOT NULL DEFAULT '',
    details TEXT NOT NULL DEFAULT ''
);

CREATE INDEX IF NOT EXISTS idx_logs_time ON attendance_logs(punch_time);
CREATE INDEX IF NOT EXISTS idx_logs_pin_time ON attendance_logs(pin, punch_time);
CREATE INDEX IF NOT EXISTS idx_audit_at ON audit_logs(at);
CREATE INDEX IF NOT EXISTS idx_employee_shifts_emp ON employee_shifts(employee_id);
CREATE INDEX IF NOT EXISTS idx_employee_shifts_date ON employee_shifts(effective_from, effective_to);
CREATE INDEX IF NOT EXISTS idx_leave_requests_emp ON leave_requests(employee_id);
CREATE INDEX IF NOT EXISTS idx_leave_requests_status ON leave_requests(status);
CREATE INDEX IF NOT EXISTS idx_leave_requests_dates ON leave_requests(from_date, to_date);
CREATE INDEX IF NOT EXISTS idx_holidays_date ON holidays(date);
"#;

const DEFAULT_SETTINGS: &[(&str, &str)] = &[
    ("device_ip", ""),
    ("device_port", "4370"),
    ("comm_key", "0"),
    ("timeout_seconds", "10"),
    ("auto_sync", "false"),
    ("sync_interval_minutes", "5"),
    ("workday_start", "09:00"),
    ("late_after", "09:15"),
    ("workday_end", "18:00"),
    ("workdays", "1,2,3,4,5"),
    ("required_minutes", "480"),
    ("hourly_rate", "0"),
    ("overtime_rate", "0"),
    ("currency", "USD"),
    ("backup_enabled", "false"),
    ("backup_interval", "daily"),
    ("backup_keep", "14"),
];

fn ensure_column(conn: &Connection, table: &str, column: &str, definition: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let exists = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .filter_map(Result::ok)
        .any(|name| name == column);
    if !exists {
        conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {definition}"))?;
    }
    Ok(())
}

/// Create the database file and schema once at startup.
pub fn init(db_path: &Path) -> rusqlite::Result<()> {
    let conn = Connection::open(db_path)?;
    conn.busy_timeout(Duration::from_secs(5))?;
    conn.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(()))?;
    conn.execute_batch("PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;")?;
    conn.execute_batch(SCHEMA)?;

    // Older databases get the new employee columns added in place.
    ensure_column(&conn, "employees", "rule_type", "TEXT NOT NULL DEFAULT 'single'")?;
    ensure_column(&conn, "employees", "required_minutes", "INTEGER")?;
    ensure_column(&conn, "employees", "hourly_rate", "REAL")?;
    ensure_column(&conn, "employees", "overtime_rate", "REAL")?;

    // Create shifts and employee_shifts tables if they don't exist (for older DBs)
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS shifts (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            start_time TEXT NOT NULL,
            end_time TEXT NOT NULL,
            crosses_midnight INTEGER NOT NULL DEFAULT 0,
            color TEXT NOT NULL DEFAULT '#3b82f6',
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS employee_shifts (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            employee_id INTEGER NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
            shift_id INTEGER NOT NULL REFERENCES shifts(id) ON DELETE CASCADE,
            day_of_week INTEGER,
            effective_date TEXT,
            effective_from TEXT NOT NULL,
            effective_to TEXT,
            created_at TEXT NOT NULL,
            UNIQUE(employee_id, day_of_week, effective_date, effective_from)
        );
        CREATE INDEX IF NOT EXISTS idx_employee_shifts_emp ON employee_shifts(employee_id);
        CREATE INDEX IF NOT EXISTS idx_employee_shifts_date ON employee_shifts(effective_from, effective_to);"
    )?;

    // Create leave/holiday tables if they don't exist (for older DBs)
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS leave_types (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL UNIQUE,
            color TEXT NOT NULL DEFAULT '#8b5cf6',
            requires_approval INTEGER NOT NULL DEFAULT 1,
            paid INTEGER NOT NULL DEFAULT 1,
            max_days_per_year INTEGER,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS leave_requests (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            employee_id INTEGER NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
            leave_type_id INTEGER NOT NULL REFERENCES leave_types(id) ON DELETE CASCADE,
            from_date TEXT NOT NULL,
            to_date TEXT NOT NULL,
            reason TEXT NOT NULL DEFAULT '',
            status TEXT NOT NULL DEFAULT 'pending',
            approver TEXT,
            approved_at TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS holidays (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            date TEXT NOT NULL,
            is_recurring INTEGER NOT NULL DEFAULT 0,
            description TEXT NOT NULL DEFAULT '',
            created_at TEXT NOT NULL,
            UNIQUE(date, name)
        );
        CREATE INDEX IF NOT EXISTS idx_leave_requests_emp ON leave_requests(employee_id);
        CREATE INDEX IF NOT EXISTS idx_leave_requests_status ON leave_requests(status);
        CREATE INDEX IF NOT EXISTS idx_leave_requests_dates ON leave_requests(from_date, to_date);
        CREATE INDEX IF NOT EXISTS idx_holidays_date ON holidays(date);"
    )?;

    // Create admin_users table if it doesn't exist (for older DBs)
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS admin_users (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            username TEXT NOT NULL UNIQUE,
            password_hash TEXT NOT NULL,
            totp_secret TEXT,
            role TEXT NOT NULL DEFAULT 'admin',
            active INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            last_login_at TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_admin_users_username ON admin_users(username);"
    )?;

    let tx = conn.unchecked_transaction()?;
    for (key, value) in DEFAULT_SETTINGS {
        tx.execute(
            "INSERT OR IGNORE INTO settings(key, value) VALUES (?1, ?2)",
            params![key, value],
        )?;
    }
    // Migrate legacy admin settings to admin_users table
    ensure_column(&conn, "sessions", "admin_user_id", "INTEGER")?;
    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    migrate_legacy_admin(&tx, &now)?;
    // Old role names map onto the read/write permission roles.
    tx.execute_batch(
        "UPDATE admin_users SET role = 'read_write' WHERE role IN ('admin', 'manager');
         UPDATE admin_users SET role = 'read_only' WHERE role = 'viewer';",
    )?;
    tx.commit()?;
    Ok(())
}

/// Open a short-lived connection for one request.
pub fn open(db_path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(db_path)?;
    conn.busy_timeout(Duration::from_secs(5))?;
    conn.execute_batch("PRAGMA foreign_keys=ON; PRAGMA synchronous=NORMAL;")?;
    Ok(conn)
}

pub fn get_setting(conn: &Connection, key: &str) -> String {
    conn.query_row(
        "SELECT value FROM settings WHERE key = ?1",
        params![key],
        |row| row.get::<_, String>(0),
    )
    .optional()
    .ok()
    .flatten()
    .unwrap_or_default()
}

pub fn get_optional_setting(conn: &Connection, key: &str) -> Option<String> {
    let value = get_setting(conn, key);
    if value.trim().is_empty() {
        None
    } else {
        Some(value)
    }
}

pub fn set_setting(conn: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO settings(key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

fn parse_bool(value: &str) -> bool {
    matches!(value.trim(), "true" | "1" | "yes")
}

pub fn load_settings(conn: &Connection) -> Settings {
    let workdays = get_setting(conn, "workdays")
        .split(',')
        .filter_map(|part| part.trim().parse::<u8>().ok())
        .filter(|d| *d <= 6)
        .collect::<Vec<_>>();
    let required_minutes = get_setting(conn, "required_minutes")
        .parse::<i64>()
        .ok()
        .filter(|v| *v > 0)
        .unwrap_or(480);

    Settings {
        device_ip: get_setting(conn, "device_ip"),
        device_port: get_setting(conn, "device_port").parse().unwrap_or(4370),
        comm_key: get_setting(conn, "comm_key").parse().unwrap_or(0),
        timeout_seconds: get_setting(conn, "timeout_seconds").parse().unwrap_or(10),
        auto_sync: parse_bool(&get_setting(conn, "auto_sync")),
        sync_interval_minutes: get_setting(conn, "sync_interval_minutes").parse().unwrap_or(5),
        workday_start: get_setting(conn, "workday_start"),
        late_after: get_setting(conn, "late_after"),
        workday_end: get_setting(conn, "workday_end"),
        workdays: if workdays.is_empty() { vec![1, 2, 3, 4, 5] } else { workdays },
        required_minutes,
        hourly_rate: get_setting(conn, "hourly_rate").parse().unwrap_or(0.0),
        overtime_rate: get_setting(conn, "overtime_rate").parse().unwrap_or(0.0),
        currency: {
            let value = get_setting(conn, "currency");
            if value.trim().is_empty() { "USD".to_string() } else { value }
        },
        backup_enabled: parse_bool(&get_setting(conn, "backup_enabled")),
        backup_interval: {
            let value = get_setting(conn, "backup_interval");
            if value == "hourly" { "hourly".to_string() } else { "daily".to_string() }
        },
        backup_keep: get_setting(conn, "backup_keep").parse().unwrap_or(14),
        last_backup_at: get_optional_setting(conn, "last_backup_at"),
        last_backup_message: get_optional_setting(conn, "last_backup_message"),
        last_sync_at: get_optional_setting(conn, "last_sync_at"),
        last_success_at: get_optional_setting(conn, "last_success_at"),
        last_sync_status: get_optional_setting(conn, "last_sync_status"),
        last_sync_message: get_optional_setting(conn, "last_sync_message"),
        last_attempt_at: get_optional_setting(conn, "last_attempt_at"),
        device_info: get_optional_setting(conn, "device_info")
            .and_then(|raw| serde_json::from_str::<DeviceInfo>(&raw).ok()),
    }
}

/// Save only the user-editable settings. Sync status and device info are kept.
pub fn save_settings(conn: &mut Connection, value: &SettingsUpdate) -> rusqlite::Result<Settings> {
    let tx = conn.transaction()?;
    let workdays = value
        .workdays
        .iter()
        .map(|d| d.to_string())
        .collect::<Vec<_>>()
        .join(",");

    let pairs: [(&str, String); 17] = [
        ("device_ip", value.device_ip.clone()),
        ("device_port", value.device_port.to_string()),
        ("comm_key", value.comm_key.to_string()),
        ("timeout_seconds", value.timeout_seconds.to_string()),
        ("auto_sync", value.auto_sync.to_string()),
        ("sync_interval_minutes", value.sync_interval_minutes.to_string()),
        ("workday_start", value.workday_start.clone()),
        ("late_after", value.late_after.clone()),
        ("workday_end", value.workday_end.clone()),
        ("workdays", workdays),
        ("required_minutes", value.required_minutes.to_string()),
        ("hourly_rate", value.hourly_rate.to_string()),
        ("overtime_rate", value.overtime_rate.to_string()),
        ("currency", value.currency.clone()),
        ("backup_enabled", value.backup_enabled.to_string()),
        ("backup_interval", value.backup_interval.clone()),
        ("backup_keep", value.backup_keep.to_string()),
    ];
    for (key, val) in pairs {
        set_setting(&tx, key, &val)?;
    }
    tx.commit()?;
    Ok(load_settings(conn))
}

pub fn save_device_info(conn: &Connection, info: &DeviceInfo) -> rusqlite::Result<()> {
    let raw = serde_json::to_string(info)
        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
    set_setting(conn, "device_info", &raw)?;
    Ok(())
}

/// Write one line to the audit log. Failures never stop the main action.
pub fn log_action(
    conn: &Connection,
    actor: &str,
    action: &str,
    entity: &str,
    entity_id: &str,
    details: &str,
) {
    let at = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    let _ = conn.execute(
        "INSERT INTO audit_logs(at, actor, action, entity, entity_id, details)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![at, actor, action, entity, entity_id, details],
    );
}

/// Store a complete device sync in one SQLite transaction.
/// A failure rolls everything back, so the local database never holds half a sync.
pub fn apply_sync(
    conn: &mut Connection,
    snapshot: &DeviceSnapshot,
    attempt_at: &str,
    synced_at: &str,
) -> AppResult<SyncResult> {
    let tx = conn.transaction()?;
    let mut users_added = 0usize;
    let mut logs_added = 0usize;

    for user in &snapshot.users {
        let pin = user.pin.trim();
        if pin.is_empty() {
            continue;
        }
        let exists: Option<i64> = tx
            .query_row("SELECT id FROM employees WHERE pin = ?1", params![pin], |row| row.get(0))
            .optional()?;
        if exists.is_some() {
            // Keep the name edited by the user. Only fill a blank name.
            tx.execute(
                "UPDATE employees
                 SET name = CASE WHEN trim(name) = '' THEN ?2 ELSE name END,
                     updated_at = ?3
                 WHERE pin = ?1 AND trim(name) = ''",
                params![pin, user.name, synced_at],
            )?;
        } else {
            tx.execute(
                "INSERT INTO employees(pin, name, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
                params![pin, user.name, synced_at],
            )?;
            users_added += 1;
        }
    }

    for log in &snapshot.logs {
        let pin = log.pin.trim();
        if pin.is_empty() {
            continue;
        }
        // Never lose a punch because its user was missing from the user download.
        let known: Option<i64> = tx
            .query_row("SELECT id FROM employees WHERE pin = ?1", params![pin], |row| row.get(0))
            .optional()?;
        if known.is_none() {
            let fallback = format!("User {pin}");
            tx.execute(
                "INSERT OR IGNORE INTO employees(pin, name, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
                params![pin, fallback, synced_at],
            )?;
            if tx.changes() > 0 {
                users_added += 1;
            }
        }

        let changed = tx.execute(
            "INSERT OR IGNORE INTO attendance_logs
                (pin, punch_time, source, verify_mode, punch_state, note, created_at)
             VALUES (?1, ?2, 'device', ?3, ?4, '', ?5)",
            params![pin, log.timestamp, log.verify_mode, log.punch_state, synced_at],
        )?;
        logs_added += changed;
    }

    let users_found = snapshot.users.len();
    let logs_found = snapshot.logs.len();
    let message = if logs_added > 0 {
        format!(
            "Synced {logs_added} new {} and {users_added} new {} from the terminal.",
            if logs_added == 1 { "punch" } else { "punches" },
            if users_added == 1 { "employee" } else { "employees" }
        )
    } else {
        "Everything is up to date. No new punches were found.".to_string()
    };

    if let Ok(raw) = serde_json::to_string(&snapshot.info) {
        set_setting(&tx, "device_info", &raw)?;
    }
    set_setting(&tx, "last_attempt_at", attempt_at)?;
    set_setting(&tx, "last_sync_at", synced_at)?;
    set_setting(&tx, "last_success_at", synced_at)?;
    set_setting(&tx, "last_sync_status", "success")?;
    set_setting(&tx, "last_sync_message", &message)?;
    if logs_added > 0 || users_added > 0 {
        log_action(
            &tx,
            "system",
            "device_sync",
            "device",
            &snapshot.info.serial,
            &format!("{logs_added} new punches, {users_added} new employees"),
        );
    }
    tx.commit()?;

    Ok(SyncResult {
        ok: true,
        message,
        users_found,
        users_added,
        logs_found,
        logs_added,
        synced_at: synced_at.to_string(),
        info: snapshot.info.clone(),
    })
}

/// Remember that a sync attempt failed, without touching the last successful sync.
pub fn record_sync_failure(conn: &mut Connection, message: &str, at: &str) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    set_setting(&tx, "last_attempt_at", at)?;
    set_setting(&tx, "last_sync_at", at)?;
    set_setting(&tx, "last_sync_status", "error")?;
    set_setting(&tx, "last_sync_message", message)?;
    tx.commit()?;
    Ok(())
}

// ============================================================
// Shifts
// ============================================================

#[derive(Debug, Clone)]
pub struct ShiftRow {
    pub id: i64,
    pub name: String,
    pub start_time: String,
    pub end_time: String,
    pub crosses_midnight: bool,
    pub color: String,
    pub created_at: String,
    pub updated_at: String,
}

pub fn list_shifts(conn: &Connection) -> rusqlite::Result<Vec<ShiftRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, start_time, end_time, crosses_midnight, color, created_at, updated_at
         FROM shifts ORDER BY name"
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(ShiftRow {
            id: row.get(0)?,
            name: row.get(1)?,
            start_time: row.get(2)?,
            end_time: row.get(3)?,
            crosses_midnight: row.get::<_, i64>(4)? != 0,
            color: row.get(5)?,
            created_at: row.get(6)?,
            updated_at: row.get(7)?,
        })
    })?;
    rows.collect()
}

pub fn get_shift(conn: &Connection, id: i64) -> rusqlite::Result<Option<ShiftRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, start_time, end_time, crosses_midnight, color, created_at, updated_at
         FROM shifts WHERE id = ?1"
    )?;
    stmt.query_row([id], |row| {
        Ok(ShiftRow {
            id: row.get(0)?,
            name: row.get(1)?,
            start_time: row.get(2)?,
            end_time: row.get(3)?,
            crosses_midnight: row.get::<_, i64>(4)? != 0,
            color: row.get(5)?,
            created_at: row.get(6)?,
            updated_at: row.get(7)?,
        })
    }).optional()
}

pub fn create_shift(
    conn: &mut Connection,
    name: &str,
    start_time: &str,
    end_time: &str,
    crosses_midnight: bool,
    color: &str,
    now: &str,
) -> rusqlite::Result<i64> {
    conn.execute(
        "INSERT INTO shifts(name, start_time, end_time, crosses_midnight, color, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        params![name, start_time, end_time, if crosses_midnight { 1 } else { 0 }, color, now],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn update_shift(
    conn: &mut Connection,
    id: i64,
    name: &str,
    start_time: &str,
    end_time: &str,
    crosses_midnight: bool,
    color: &str,
    now: &str,
) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE shifts SET name = ?1, start_time = ?2, end_time = ?3, crosses_midnight = ?4, color = ?5, updated_at = ?6
         WHERE id = ?7",
        params![name, start_time, end_time, if crosses_midnight { 1 } else { 0 }, color, now, id],
    )?;
    Ok(())
}

pub fn delete_shift(conn: &mut Connection, id: i64) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM shifts WHERE id = ?1", params![id])?;
    Ok(())
}

// ============================================================
// Employee Shifts (Roster)
// ============================================================

#[derive(Debug, Clone)]
pub struct EmployeeShiftRow {
    pub id: i64,
    pub employee_id: i64,
    pub shift_id: i64,
    pub day_of_week: Option<i64>,
    pub effective_date: Option<String>,
    pub effective_from: String,
    pub effective_to: Option<String>,
    pub created_at: String,
}

pub fn list_employee_shifts(conn: &Connection, employee_id: i64) -> rusqlite::Result<Vec<EmployeeShiftRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, employee_id, shift_id, day_of_week, effective_date, effective_from, effective_to, created_at
         FROM employee_shifts WHERE employee_id = ?1 ORDER BY effective_from DESC"
    )?;
    let rows = stmt.query_map([employee_id], |row| {
        Ok(EmployeeShiftRow {
            id: row.get(0)?,
            employee_id: row.get(1)?,
            shift_id: row.get(2)?,
            day_of_week: row.get(3)?,
            effective_date: row.get(4)?,
            effective_from: row.get(5)?,
            effective_to: row.get(6)?,
            created_at: row.get(7)?,
        })
    })?;
    rows.collect()
}

pub fn get_employee_shift(conn: &Connection, id: i64) -> rusqlite::Result<Option<EmployeeShiftRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, employee_id, shift_id, day_of_week, effective_date, effective_from, effective_to, created_at
         FROM employee_shifts WHERE id = ?1"
    )?;
    stmt.query_row([id], |row| {
        Ok(EmployeeShiftRow {
            id: row.get(0)?,
            employee_id: row.get(1)?,
            shift_id: row.get(2)?,
            day_of_week: row.get(3)?,
            effective_date: row.get(4)?,
            effective_from: row.get(5)?,
            effective_to: row.get(6)?,
            created_at: row.get(7)?,
        })
    }).optional()
}

/// Get the shift assigned to an employee on a specific date.
/// Priority: specific date override > day-of-week recurring > none
pub fn get_shift_for_employee_on_date(
    conn: &Connection,
    employee_id: i64,
    date: &str, // YYYY-MM-DD
) -> rusqlite::Result<Option<(ShiftRow, EmployeeShiftRow)>> {
    let weekday = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map(|d| d.weekday().num_days_from_sunday() as i64)
        .unwrap_or(-1);

    // First try specific date override
    let mut stmt = conn.prepare(
        "SELECT s.id, s.name, s.start_time, s.end_time, s.crosses_midnight, s.color, s.created_at, s.updated_at,
                es.id, es.employee_id, es.shift_id, es.day_of_week, es.effective_date,
                es.effective_from, es.effective_to, es.created_at
         FROM employee_shifts es
         JOIN shifts s ON s.id = es.shift_id
         WHERE es.employee_id = ?1
           AND es.effective_date = ?2
           AND es.effective_from <= ?2
           AND (es.effective_to IS NULL OR es.effective_to >= ?2)
         ORDER BY es.effective_from DESC
         LIMIT 1"
    )?;
    if let Some(row) = stmt.query_row(params![employee_id, date], |row| {
        Ok((
            ShiftRow {
                id: row.get(0)?,
                name: row.get(1)?,
                start_time: row.get(2)?,
                end_time: row.get(3)?,
                crosses_midnight: row.get::<_, i64>(4)? != 0,
                color: row.get(5)?,
                created_at: row.get(6)?,
                updated_at: row.get(7)?,
            },
            EmployeeShiftRow {
                id: row.get(8)?,
                employee_id: row.get(9)?,
                shift_id: row.get(10)?,
                day_of_week: row.get(11)?,
                effective_date: row.get(12)?,
                effective_from: row.get(13)?,
                effective_to: row.get(14)?,
                created_at: row.get(15)?,
            },
        ))
    }).optional()? {
        return Ok(Some(row));
    }

    // Then try recurring day-of-week
    let mut stmt = conn.prepare(
        "SELECT s.id, s.name, s.start_time, s.end_time, s.crosses_midnight, s.color, s.created_at, s.updated_at,
                es.id, es.employee_id, es.shift_id, es.day_of_week, es.effective_date,
                es.effective_from, es.effective_to, es.created_at
         FROM employee_shifts es
         JOIN shifts s ON s.id = es.shift_id
         WHERE es.employee_id = ?1
           AND es.day_of_week = ?2
           AND es.effective_date IS NULL
           AND es.effective_from <= ?3
           AND (es.effective_to IS NULL OR es.effective_to >= ?3)
         ORDER BY es.effective_from DESC
         LIMIT 1"
    )?;
    stmt.query_row(params![employee_id, weekday, date], |row| {
        Ok((
            ShiftRow {
                id: row.get(0)?,
                name: row.get(1)?,
                start_time: row.get(2)?,
                end_time: row.get(3)?,
                crosses_midnight: row.get::<_, i64>(4)? != 0,
                color: row.get(5)?,
                created_at: row.get(6)?,
                updated_at: row.get(7)?,
            },
            EmployeeShiftRow {
                id: row.get(8)?,
                employee_id: row.get(9)?,
                shift_id: row.get(10)?,
                day_of_week: row.get(11)?,
                effective_date: row.get(12)?,
                effective_from: row.get(13)?,
                effective_to: row.get(14)?,
                created_at: row.get(15)?,
            },
        ))
    }).optional()
}

pub fn create_employee_shift(
    conn: &mut Connection,
    employee_id: i64,
    shift_id: i64,
    day_of_week: Option<i64>,
    effective_date: Option<&str>,
    effective_from: &str,
    effective_to: Option<&str>,
    now: &str,
) -> rusqlite::Result<i64> {
    conn.execute(
        "INSERT INTO employee_shifts(employee_id, shift_id, day_of_week, effective_date, effective_from, effective_to, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![employee_id, shift_id, day_of_week, effective_date, effective_from, effective_to, now],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Assign shifts to several employees, shifts and weekdays in one transaction.
pub fn create_employee_shifts_bulk(
    conn: &mut Connection,
    employee_ids: &[i64],
    shift_ids: &[i64],
    days_of_week: &[i64],
    effective_date: Option<&str>,
    effective_from: &str,
    effective_to: Option<&str>,
    now: &str,
) -> rusqlite::Result<usize> {
    let tx = conn.transaction()?;
    let mut written = 0;
    for &employee_id in employee_ids {
        for &shift_id in shift_ids {
            for &day_of_week in days_of_week {
                written += upsert_shift_slot(
                    &tx,
                    employee_id,
                    shift_id,
                    Some(day_of_week),
                    None,
                    effective_from,
                    effective_to,
                    now,
                )?;
            }
            if let Some(date) = effective_date {
                written += upsert_shift_slot(
                    &tx,
                    employee_id,
                    shift_id,
                    None,
                    Some(date),
                    effective_from,
                    effective_to,
                    now,
                )?;
            }
        }
    }
    tx.commit()?;
    Ok(written)
}

fn upsert_shift_slot(
    conn: &Connection,
    employee_id: i64,
    shift_id: i64,
    day_of_week: Option<i64>,
    effective_date: Option<&str>,
    effective_from: &str,
    effective_to: Option<&str>,
    now: &str,
) -> rusqlite::Result<usize> {
    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM employee_shifts
             WHERE employee_id = ?1 AND day_of_week IS ?2 AND effective_date IS ?3 AND effective_from = ?4
             LIMIT 1",
            params![employee_id, day_of_week, effective_date, effective_from],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(id) = existing {
        conn.execute(
            "UPDATE employee_shifts SET shift_id = ?1, effective_to = ?2
             WHERE id = ?3 AND (shift_id != ?1 OR effective_to IS NOT ?2)",
            params![shift_id, effective_to, id],
        )
    } else {
        conn.execute(
            "INSERT INTO employee_shifts(employee_id, shift_id, day_of_week, effective_date, effective_from, effective_to, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![employee_id, shift_id, day_of_week, effective_date, effective_from, effective_to, now],
        )
    }
}

pub fn delete_employee_shift(conn: &mut Connection, id: i64) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM employee_shifts WHERE id = ?1", params![id])?;
    Ok(())
}

/// Get all roster entries for a date range (for calendar view)
pub fn get_roster_for_range(
    conn: &Connection,
    from: &str,
    to: &str,
) -> rusqlite::Result<Vec<(EmployeeShiftRow, ShiftRow, String, String)>> {
    // Returns (employee_shift, shift, employee_pin, employee_name)
    let mut stmt = conn.prepare(
        "SELECT es.id, es.employee_id, es.shift_id, es.day_of_week, es.effective_date,
                es.effective_from, es.effective_to, es.created_at,
                s.id, s.name, s.start_time, s.end_time, s.crosses_midnight, s.color, s.created_at, s.updated_at,
                e.pin, e.name
         FROM employee_shifts es
         JOIN shifts s ON s.id = es.shift_id
         JOIN employees e ON e.id = es.employee_id
         WHERE es.effective_from <= ?2
           AND (es.effective_to IS NULL OR es.effective_to >= ?1)
           AND e.active = 1
         ORDER BY e.name, es.effective_from"
    )?;
    let rows = stmt.query_map(params![from, to], |row| {
        Ok((
            EmployeeShiftRow {
                id: row.get(0)?,
                employee_id: row.get(1)?,
                shift_id: row.get(2)?,
                day_of_week: row.get(3)?,
                effective_date: row.get(4)?,
                effective_from: row.get(5)?,
                effective_to: row.get(6)?,
                created_at: row.get(7)?,
            },
            ShiftRow {
                id: row.get(8)?,
                name: row.get(9)?,
                start_time: row.get(10)?,
                end_time: row.get(11)?,
                crosses_midnight: row.get::<_, i64>(12)? != 0,
                color: row.get(13)?,
                created_at: row.get(14)?,
                updated_at: row.get(15)?,
            },
            row.get::<_, String>(16)?, // employee pin
            row.get::<_, String>(17)?, // employee name
        ))
    })?;
    rows.collect()
}

// ============================================================
// Leave Types
// ============================================================

#[derive(Debug, Clone)]
pub struct LeaveTypeRow {
    pub id: i64,
    pub name: String,
    pub color: String,
    pub requires_approval: bool,
    pub paid: bool,
    pub max_days_per_year: Option<i64>,
    pub created_at: String,
    pub updated_at: String,
}

pub fn list_leave_types(conn: &Connection) -> rusqlite::Result<Vec<LeaveTypeRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, color, requires_approval, paid, max_days_per_year, created_at, updated_at
         FROM leave_types ORDER BY name"
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(LeaveTypeRow {
            id: row.get(0)?,
            name: row.get(1)?,
            color: row.get(2)?,
            requires_approval: row.get::<_, i64>(3)? != 0,
            paid: row.get::<_, i64>(4)? != 0,
            max_days_per_year: row.get(5)?,
            created_at: row.get(6)?,
            updated_at: row.get(7)?,
        })
    })?;
    rows.collect()
}

pub fn get_leave_type(conn: &Connection, id: i64) -> rusqlite::Result<Option<LeaveTypeRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, color, requires_approval, paid, max_days_per_year, created_at, updated_at
         FROM leave_types WHERE id = ?1"
    )?;
    stmt.query_row([id], |row| {
        Ok(LeaveTypeRow {
            id: row.get(0)?,
            name: row.get(1)?,
            color: row.get(2)?,
            requires_approval: row.get::<_, i64>(3)? != 0,
            paid: row.get::<_, i64>(4)? != 0,
            max_days_per_year: row.get(5)?,
            created_at: row.get(6)?,
            updated_at: row.get(7)?,
        })
    }).optional()
}

pub fn create_leave_type(
    conn: &mut Connection,
    name: &str,
    color: &str,
    requires_approval: bool,
    paid: bool,
    max_days_per_year: Option<i64>,
    now: &str,
) -> rusqlite::Result<i64> {
    conn.execute(
        "INSERT INTO leave_types(name, color, requires_approval, paid, max_days_per_year, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        params![name, color, if requires_approval { 1 } else { 0 }, if paid { 1 } else { 0 }, max_days_per_year, now],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn update_leave_type(
    conn: &mut Connection,
    id: i64,
    name: &str,
    color: &str,
    requires_approval: bool,
    paid: bool,
    max_days_per_year: Option<i64>,
    now: &str,
) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE leave_types SET name = ?1, color = ?2, requires_approval = ?3, paid = ?4, max_days_per_year = ?5, updated_at = ?6
         WHERE id = ?7",
        params![name, color, if requires_approval { 1 } else { 0 }, if paid { 1 } else { 0 }, max_days_per_year, now, id],
    )?;
    Ok(())
}

pub fn delete_leave_type(conn: &mut Connection, id: i64) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM leave_types WHERE id = ?1", params![id])?;
    Ok(())
}

// ============================================================
// Leave Requests
// ============================================================

#[derive(Debug, Clone)]
pub struct LeaveRequestRow {
    pub id: i64,
    pub employee_id: i64,
    pub leave_type_id: i64,
    pub from_date: String,
    pub to_date: String,
    pub reason: String,
    pub status: String,
    pub approver: Option<String>,
    pub approved_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

pub fn list_leave_requests(
    conn: &Connection,
    employee_id: Option<i64>,
    status: Option<&str>,
    from: Option<&str>,
    to: Option<&str>,
) -> rusqlite::Result<Vec<LeaveRequestRow>> {
    let mut query = String::from(
        "SELECT id, employee_id, leave_type_id, from_date, to_date, reason, status, approver, approved_at, created_at, updated_at
         FROM leave_requests WHERE 1=1"
    );
    let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

    if let Some(eid) = employee_id {
        query.push_str(" AND employee_id = ?");
        params_vec.push(Box::new(eid));
    }
    if let Some(st) = status {
        query.push_str(" AND status = ?");
        params_vec.push(Box::new(st.to_string()));
    }
    if let Some(fr) = from {
        query.push_str(" AND to_date >= ?");
        params_vec.push(Box::new(fr.to_string()));
    }
    if let Some(t) = to {
        query.push_str(" AND from_date <= ?");
        params_vec.push(Box::new(t.to_string()));
    }
    query.push_str(" ORDER BY from_date DESC, id DESC");

    let mut stmt = conn.prepare(&query)?;
    let param_refs: Vec<&dyn rusqlite::ToSql> = params_vec.iter().map(|b| b.as_ref()).collect();
    let rows = stmt.query_map(param_refs.as_slice(), |row| {
        Ok(LeaveRequestRow {
            id: row.get(0)?,
            employee_id: row.get(1)?,
            leave_type_id: row.get(2)?,
            from_date: row.get(3)?,
            to_date: row.get(4)?,
            reason: row.get(5)?,
            status: row.get(6)?,
            approver: row.get(7)?,
            approved_at: row.get(8)?,
            created_at: row.get(9)?,
            updated_at: row.get(10)?,
        })
    })?;
    rows.collect()
}

pub fn get_leave_request(conn: &Connection, id: i64) -> rusqlite::Result<Option<LeaveRequestRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, employee_id, leave_type_id, from_date, to_date, reason, status, approver, approved_at, created_at, updated_at
         FROM leave_requests WHERE id = ?1"
    )?;
    stmt.query_row([id], |row| {
        Ok(LeaveRequestRow {
            id: row.get(0)?,
            employee_id: row.get(1)?,
            leave_type_id: row.get(2)?,
            from_date: row.get(3)?,
            to_date: row.get(4)?,
            reason: row.get(5)?,
            status: row.get(6)?,
            approver: row.get(7)?,
            approved_at: row.get(8)?,
            created_at: row.get(9)?,
            updated_at: row.get(10)?,
        })
    }).optional()
}

pub fn create_leave_request(
    conn: &mut Connection,
    employee_id: i64,
    leave_type_id: i64,
    from_date: &str,
    to_date: &str,
    reason: &str,
    now: &str,
) -> rusqlite::Result<i64> {
    conn.execute(
        "INSERT INTO leave_requests(employee_id, leave_type_id, from_date, to_date, reason, status, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 'pending', ?6, ?6)",
        params![employee_id, leave_type_id, from_date, to_date, reason, now],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn update_leave_request_status(
    conn: &mut Connection,
    id: i64,
    status: &str,
    approver: &str,
    now: &str,
) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE leave_requests SET status = ?1, approver = ?2, approved_at = ?3, updated_at = ?3 WHERE id = ?4",
        params![status, approver, now, id],
    )?;
    Ok(())
}

pub fn delete_leave_request(conn: &mut Connection, id: i64) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM leave_requests WHERE id = ?1", params![id])?;
    Ok(())
}

// Get leave requests with joined employee and leave type info
pub fn list_leave_requests_with_details(
    conn: &Connection,
    employee_id: Option<i64>,
    status: Option<&str>,
    from: Option<&str>,
    to: Option<&str>,
) -> rusqlite::Result<Vec<(LeaveRequestRow, String, String, String, String)>> {
    // Returns (leave_request, employee_name, employee_pin, leave_type_name, leave_type_color)
    let mut query = String::from(
        "SELECT lr.id, lr.employee_id, lr.leave_type_id, lr.from_date, lr.to_date, lr.reason, lr.status, lr.approver, lr.approved_at, lr.created_at, lr.updated_at,
                e.name, e.pin, lt.name, lt.color
         FROM leave_requests lr
         JOIN employees e ON e.id = lr.employee_id
         JOIN leave_types lt ON lt.id = lr.leave_type_id
         WHERE 1=1"
    );
    let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

    if let Some(eid) = employee_id {
        query.push_str(" AND lr.employee_id = ?");
        params_vec.push(Box::new(eid));
    }
    if let Some(st) = status {
        query.push_str(" AND lr.status = ?");
        params_vec.push(Box::new(st.to_string()));
    }
    if let Some(fr) = from {
        query.push_str(" AND lr.to_date >= ?");
        params_vec.push(Box::new(fr.to_string()));
    }
    if let Some(t) = to {
        query.push_str(" AND lr.from_date <= ?");
        params_vec.push(Box::new(t.to_string()));
    }
    query.push_str(" ORDER BY lr.from_date DESC, lr.id DESC");

    let mut stmt = conn.prepare(&query)?;
    let param_refs: Vec<&dyn rusqlite::ToSql> = params_vec.iter().map(|b| b.as_ref()).collect();
    let rows = stmt.query_map(param_refs.as_slice(), |row| {
        Ok((
            LeaveRequestRow {
                id: row.get(0)?,
                employee_id: row.get(1)?,
                leave_type_id: row.get(2)?,
                from_date: row.get(3)?,
                to_date: row.get(4)?,
                reason: row.get(5)?,
                status: row.get(6)?,
                approver: row.get(7)?,
                approved_at: row.get(8)?,
                created_at: row.get(9)?,
                updated_at: row.get(10)?,
            },
            row.get::<_, String>(11)?, // employee name
            row.get::<_, String>(12)?, // employee pin
            row.get::<_, String>(13)?, // leave type name
            row.get::<_, String>(14)?, // leave type color
        ))
    })?;
    rows.collect()
}

// ============================================================
// Holidays
// ============================================================

#[derive(Debug, Clone)]
pub struct HolidayRow {
    pub id: i64,
    pub name: String,
    pub date: String,
    pub is_recurring: bool,
    pub description: String,
    pub created_at: String,
}

pub fn list_holidays(conn: &Connection) -> rusqlite::Result<Vec<HolidayRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, date, is_recurring, description, created_at
         FROM holidays ORDER BY date"
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(HolidayRow {
            id: row.get(0)?,
            name: row.get(1)?,
            date: row.get(2)?,
            is_recurring: row.get::<_, i64>(3)? != 0,
            description: row.get(4)?,
            created_at: row.get(5)?,
        })
    })?;
    rows.collect()
}

pub fn get_holiday(conn: &Connection, id: i64) -> rusqlite::Result<Option<HolidayRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, date, is_recurring, description, created_at
         FROM holidays WHERE id = ?1"
    )?;
    stmt.query_row([id], |row| {
        Ok(HolidayRow {
            id: row.get(0)?,
            name: row.get(1)?,
            date: row.get(2)?,
            is_recurring: row.get::<_, i64>(3)? != 0,
            description: row.get(4)?,
            created_at: row.get(5)?,
        })
    }).optional()
}

pub fn create_holiday(
    conn: &mut Connection,
    name: &str,
    date: &str,
    is_recurring: bool,
    description: &str,
    now: &str,
) -> rusqlite::Result<i64> {
    conn.execute(
        "INSERT INTO holidays(name, date, is_recurring, description, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![name, date, if is_recurring { 1 } else { 0 }, description, now],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn update_holiday(
    conn: &mut Connection,
    id: i64,
    name: &str,
    date: &str,
    is_recurring: bool,
    description: &str,
    now: &str,
) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE holidays SET name = ?1, date = ?2, is_recurring = ?3, description = ?4 WHERE id = ?5",
        params![name, date, if is_recurring { 1 } else { 0 }, description, id],
    )?;
    Ok(())
}

pub fn delete_holiday(conn: &mut Connection, id: i64) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM holidays WHERE id = ?1", params![id])?;
    Ok(())
}

// Check if a date is a holiday (including recurring)
pub fn is_holiday(conn: &Connection, date: &str) -> rusqlite::Result<bool> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM holidays WHERE date = ?1 OR (is_recurring = 1 AND strftime('%m-%d', date) = strftime('%m-%d', ?1))",
        params![date],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

// Get holidays for a date range
pub fn get_holidays_for_range(conn: &Connection, from: &str, to: &str) -> rusqlite::Result<Vec<HolidayRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, date, is_recurring, description, created_at
         FROM holidays
         WHERE date BETWEEN ?1 AND ?2
            OR (is_recurring = 1 AND date BETWEEN ?1 AND ?2)
         ORDER BY date"
    )?;
    let rows = stmt.query_map(params![from, to], |row| {
        Ok(HolidayRow {
            id: row.get(0)?,
            name: row.get(1)?,
            date: row.get(2)?,
            is_recurring: row.get::<_, i64>(3)? != 0,
            description: row.get(4)?,
            created_at: row.get(5)?,
        })
    })?;
    rows.collect()
}

// ============================================================
// Admin Users
// ============================================================

#[derive(Debug, Clone)]
pub struct AdminUserRow {
    pub id: i64,
    pub username: String,
    pub password_hash: String,
    pub totp_secret: Option<String>,
    pub role: String,
    pub active: bool,
    pub created_at: String,
    pub updated_at: String,
    pub last_login_at: Option<String>,
}

pub fn list_admin_users(conn: &Connection) -> rusqlite::Result<Vec<AdminUserRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, username, password_hash, totp_secret, role, active, created_at, updated_at, last_login_at
         FROM admin_users ORDER BY role, username"
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(AdminUserRow {
            id: row.get(0)?,
            username: row.get(1)?,
            password_hash: row.get(2)?,
            totp_secret: row.get(3)?,
            role: row.get(4)?,
            active: row.get::<_, i64>(5)? != 0,
            created_at: row.get(6)?,
            updated_at: row.get(7)?,
            last_login_at: row.get(8)?,
        })
    })?;
    rows.collect()
}

pub fn get_admin_user(conn: &Connection, id: i64) -> rusqlite::Result<Option<AdminUserRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, username, password_hash, totp_secret, role, active, created_at, updated_at, last_login_at
         FROM admin_users WHERE id = ?1"
    )?;
    stmt.query_row([id], |row| {
        Ok(AdminUserRow {
            id: row.get(0)?,
            username: row.get(1)?,
            password_hash: row.get(2)?,
            totp_secret: row.get(3)?,
            role: row.get(4)?,
            active: row.get::<_, i64>(5)? != 0,
            created_at: row.get(6)?,
            updated_at: row.get(7)?,
            last_login_at: row.get(8)?,
        })
    }).optional()
}

pub fn get_admin_user_by_username(conn: &Connection, username: &str) -> rusqlite::Result<Option<AdminUserRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, username, password_hash, totp_secret, role, active, created_at, updated_at, last_login_at
         FROM admin_users WHERE username = ?1"
    )?;
    stmt.query_row([username], |row| {
        Ok(AdminUserRow {
            id: row.get(0)?,
            username: row.get(1)?,
            password_hash: row.get(2)?,
            totp_secret: row.get(3)?,
            role: row.get(4)?,
            active: row.get::<_, i64>(5)? != 0,
            created_at: row.get(6)?,
            updated_at: row.get(7)?,
            last_login_at: row.get(8)?,
        })
    }).optional()
}

pub fn create_admin_user(
    conn: &mut Connection,
    username: &str,
    password_hash: &str,
    role: &str,
    now: &str,
) -> rusqlite::Result<i64> {
    conn.execute(
        "INSERT INTO admin_users(username, password_hash, role, active, created_at, updated_at)
         VALUES (?1, ?2, ?3, 1, ?4, ?4)",
        params![username, password_hash, role, now],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn update_admin_user(
    conn: &mut Connection,
    id: i64,
    username: &str,
    role: &str,
    active: bool,
    now: &str,
) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE admin_users SET username = ?1, role = ?2, active = ?3, updated_at = ?4 WHERE id = ?5",
        params![username, role, if active { 1 } else { 0 }, now, id],
    )?;
    Ok(())
}

pub fn update_admin_user_password(
    conn: &mut Connection,
    id: i64,
    password_hash: &str,
    now: &str,
) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE admin_users SET password_hash = ?1, updated_at = ?2 WHERE id = ?3",
        params![password_hash, now, id],
    )?;
    Ok(())
}

pub fn update_admin_user_last_login(conn: &mut Connection, id: i64, now: &str) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE admin_users SET last_login_at = ?1 WHERE id = ?2",
        params![now, id],
    )?;
    Ok(())
}

pub fn delete_admin_user(conn: &mut Connection, id: i64) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM admin_users WHERE id = ?1", params![id])?;
    Ok(())
}

// Check if any admin user exists
pub fn has_admin_users(conn: &Connection) -> rusqlite::Result<bool> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM admin_users", [], |row| row.get(0))?;
    Ok(count > 0)
}

// Migrate legacy admin settings to admin_users table
pub fn migrate_legacy_admin(conn: &Connection, now: &str) -> rusqlite::Result<()> {
    // Check if admin_users table is empty and legacy settings exist
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM admin_users", [], |row| row.get(0))?;
    if count == 0 {
        let password_hash: String = conn.query_row(
            "SELECT value FROM settings WHERE key = 'admin_password_hash'",
            [],
            |row| row.get(0),
        ).unwrap_or_default();
        if !password_hash.trim().is_empty() {
            conn.execute(
                "INSERT INTO admin_users(username, password_hash, role, active, created_at, updated_at)
                 VALUES ('admin', ?1, 'super_admin', 1, ?2, ?2)",
                params![password_hash, now],
            )?;
        }
    }
    Ok(())
}
