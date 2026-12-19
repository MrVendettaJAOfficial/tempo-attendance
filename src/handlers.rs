mod embedded_assets {
    include!(concat!(env!("OUT_DIR"), "/embedded_assets.rs"));
}

use crate::attendance::{
    build_day, format_date, format_datetime, parse_date, parse_local_datetime, range_dates,
    status_is_attended, week_start_monday, DayRecord, EmployeeLite, PunchLog, Schedule,
};
use crate::auth;
use crate::backup;
use crate::db;
use crate::device;
use crate::error::{AppError, AppResult};
use crate::export;
use crate::models::{
    hhmm_to_minutes, validate_username, AdminPasswordChangeInput, AdminRole, AdminUser,
    AdminUserInput, AdminUserUpdateInput, DeviceCredentials, EmployeePayload, EmployeeShift,
    EmployeeShiftInput, Holiday, HolidayInput, LeaveApprovalInput, LeaveRequest,
    LeaveRequestInput, LeaveType, LeaveTypeInput, LoginInput, ManualPunchInput, PunchEditInput,
    ServerAccess, Settings, SettingsUpdate, Shift, ShiftInput, SyncResult,
};
use axum::{
    extract::{Path, Query, Request, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode, Uri},
    middleware::Next,
    response::{IntoResponse, Response},
    Extension, Json,
};
use chrono::{Datelike, Duration, Local, NaiveDate, NaiveDateTime};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Mutex;

#[derive(Clone)]
pub struct AppState {
    pub db_path: Arc<PathBuf>,
    pub static_dir: Arc<PathBuf>,
    pub access: ServerAccess,
    pub sync_lock: Arc<Mutex<()>>,
}

impl AppState {
    pub fn new(db_path: PathBuf, static_dir: PathBuf, access: ServerAccess) -> Self {
        Self {
            db_path: Arc::new(db_path),
            static_dir: Arc::new(static_dir),
            access,
            sync_lock: Arc::new(Mutex::new(())),
        }
    }
}

/// Run one short database task on the blocking thread pool.
async fn with_db<T, F>(state: &AppState, work: F) -> AppResult<T>
where
    T: Send + 'static,
    F: FnOnce(&mut Connection) -> AppResult<T> + Send + 'static,
{
    let path = (*state.db_path).clone();
    tokio::task::spawn_blocking(move || {
        let mut conn = db::open(&path)?;
        work(&mut conn)
    })
    .await
    .map_err(|err| AppError::internal("The local database task stopped unexpectedly.", err))?
}

fn local_now() -> NaiveDateTime {
    Local::now().naive_local()
}

fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn load_employees(conn: &Connection) -> rusqlite::Result<Vec<EmployeeLite>> {
    let mut stmt = conn.prepare(
        "SELECT id, pin, name, department, role, active, rule_type, required_minutes, hourly_rate, overtime_rate
         FROM employees ORDER BY name COLLATE NOCASE, id",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(EmployeeLite {
            id: row.get(0)?,
            pin: row.get(1)?,
            name: row.get(2)?,
            department: row.get::<_, String>(3).unwrap_or_default(),
            role: row.get::<_, String>(4).unwrap_or_default(),
            active: row.get::<_, i64>(5)? != 0,
            rule_type: row.get::<_, String>(6).unwrap_or_else(|_| "single".to_string()),
            required_minutes: row.get::<_, Option<i64>>(7).unwrap_or(None),
            hourly_rate: row.get::<_, Option<f64>>(8).unwrap_or(None),
            overtime_rate: row.get::<_, Option<f64>>(9).unwrap_or(None),
        })
    })?;
    rows.collect()
}

type PunchMap = HashMap<(String, String), Vec<PunchLog>>;

/// Logs for one employee and day, with a small extra rule for multiple sessions:
/// an odd last punch after 16:00 can pair with the first punch of the next day
/// (before 12:00), so a shift such as 22:00 to 01:00 is counted as one session.
fn effective_day_logs(
    emp: &EmployeeLite,
    date: NaiveDate,
    logs: &PunchMap,
    consumed: &mut HashSet<i64>,
) -> Vec<PunchLog> {
    let mut list: Vec<PunchLog> = logs
        .get(&key_for(date, &emp.pin))
        .map(|items| items.iter().filter(|l| !consumed.contains(&l.id)).cloned().collect())
        .unwrap_or_default();
    if emp.is_multiple() && list.len() % 2 == 1 {
        let last_clock = list
            .last()
            .and_then(|l| l.punch_time.get(11..16))
            .unwrap_or("")
            .to_string();
        if last_clock.as_str() >= "16:00" {
            let next_key = key_for(date + Duration::days(1), &emp.pin);
            if let Some(next_logs) = logs.get(&next_key) {
                if let Some(first) = next_logs
                    .iter()
                    .filter(|l| !consumed.contains(&l.id))
                    .min_by(|a, b| a.punch_time.cmp(&b.punch_time))
                {
                    let first_clock = first.punch_time.get(11..16).unwrap_or("").to_string();
                    if first_clock.as_str() <= "12:00" {
                        consumed.insert(first.id);
                        list.push(first.clone());
                    }
                }
            }
        }
    }
    list
}

/// Compute a day record for every (employee, date) in the range.
/// Punches are de-duplicated across midnight via `consumed`, so the whole
/// intended range must be passed in one call. Callers filter the results.
fn compute_day_records(
    conn: &Connection,
    employees: &[EmployeeLite],
    from: NaiveDate,
    to: NaiveDate,
    now: NaiveDateTime,
    settings: &Settings,
) -> rusqlite::Result<Vec<DayRecord>> {
    let global_schedule = Schedule::from_settings(settings);
    let to_inclusive = (to + Duration::days(1)).min(now.date() + Duration::days(1));
    let logs = load_logs(conn, from, to_inclusive)?;
    let mut consumed: HashSet<i64> = HashSet::new();
    let mut records: Vec<DayRecord> = Vec::new();

    let get_schedule = |emp: &EmployeeLite, date: NaiveDate| -> Schedule {
        let date_str = format_date(date);
        if let Ok(Some((shift_row, _))) = db::get_shift_for_employee_on_date(conn, emp.id, &date_str) {
            let shift = Shift {
                id: shift_row.id,
                name: shift_row.name,
                start_time: shift_row.start_time,
                end_time: shift_row.end_time,
                crosses_midnight: shift_row.crosses_midnight,
                color: shift_row.color,
                created_at: shift_row.created_at,
                updated_at: shift_row.updated_at,
            };
            Schedule::from_shift(&shift, global_schedule.workdays.clone(), emp.required_minutes.unwrap_or(0))
        } else {
            global_schedule.clone()
        }
    };

    for date in range_dates(from, to) {
        for emp in employees {
            let schedule = get_schedule(emp, date);
            let day_logs = effective_day_logs(emp, date, &logs, &mut consumed);
            records.push(build_day(emp, &day_logs, date, now, &schedule));
        }
    }
    Ok(records)
}

fn load_logs(conn: &Connection, from: NaiveDate, to: NaiveDate) -> rusqlite::Result<PunchMap> {
    let mut map: PunchMap = HashMap::new();
    if to < from {
        return Ok(map);
    }
    let mut stmt = conn.prepare(
        "SELECT id, pin, punch_time, source, verify_mode, note
         FROM attendance_logs
         WHERE substr(punch_time, 1, 10) BETWEEN ?1 AND ?2
         ORDER BY punch_time ASC, id ASC",
    )?;
    let from_str = format_date(from);
    let to_str = format_date(to);
    let rows = stmt.query_map(params![from_str, to_str], |row| {
        Ok(PunchLog {
            id: row.get(0)?,
            pin: row.get(1)?,
            punch_time: row.get(2)?,
            source: row.get(3)?,
            verify_mode: row.get::<_, String>(4).unwrap_or_default(),
            note: row.get::<_, String>(5).unwrap_or_default(),
        })
    })?;
    for row in rows {
        let log = row?;
        let date = log.punch_time.get(0..10).unwrap_or("").to_string();
        map.entry((date, log.pin.clone())).or_default().push(log);
    }
    Ok(map)
}

fn key_for(date: NaiveDate, pin: &str) -> (String, String) {
    (format_date(date), pin.to_string())
}

fn credentials_from_settings(settings: &Settings) -> AppResult<DeviceCredentials> {
    if settings.device_ip.trim().is_empty() {
        return Err(AppError::bad_request(
            "Add the terminal IP address in Device settings, then try again.",
        ));
    }
    Ok(DeviceCredentials {
        ip: settings.device_ip.trim().to_string(),
        port: settings.device_port,
        comm_key: settings.comm_key,
        timeout_seconds: settings.timeout_seconds,
    })
}

fn schedule_json(schedule: &Schedule) -> Value {
    json!({
        "workdayStart": schedule.start,
        "lateAfter": schedule.late_after,
        "workdayEnd": schedule.end,
        "workdays": schedule.workdays,
    })
}

// ---------------------------------------------------------------------------
// Health and settings
// ---------------------------------------------------------------------------

pub async fn health(State(state): State<AppState>) -> Json<Value> {
    Json(json!({
        "status": "ok",
        "version": env!("CARGO_PKG_VERSION"),
        "serverTime": format_datetime(local_now()),
        "access": state.access,
    }))
}

pub async fn get_settings(State(state): State<AppState>) -> AppResult<Json<Settings>> {
    let settings = with_db(&state, |conn| Ok(db::load_settings(conn))).await?;
    Ok(Json(settings))
}

pub async fn update_settings(
    State(state): State<AppState>,
    Json(input): Json<SettingsUpdate>,
) -> AppResult<Json<Settings>> {
    let clean = input.validated().map_err(AppError::bad_request)?;
    let summary = format!(
        "device {}:{}; schedule {}-{} late after {}; duty {} min; rate {}/h OT {}; currency {}; backup {} {} keep {}",
        clean.device_ip,
        clean.device_port,
        clean.workday_start,
        clean.workday_end,
        clean.late_after,
        clean.required_minutes,
        clean.hourly_rate,
        clean.overtime_rate,
        clean.currency,
        if clean.backup_enabled { "on" } else { "off" },
        clean.backup_interval,
        clean.backup_keep
    );
    let settings = with_db(&state, move |conn| {
        let saved = db::save_settings(conn, &clean)?;
        db::log_action(conn, "admin", "update_settings", "settings", "main", &summary);
        Ok(saved)
    })
    .await?;
    Ok(Json(settings))
}

// ---------------------------------------------------------------------------
// Device connection and sync
// ---------------------------------------------------------------------------

pub async fn test_device(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let cfg = with_db(&state, |conn| {
        credentials_from_settings(&db::load_settings(conn))
    })
    .await?;

    let result = tokio::task::spawn_blocking(move || device::test_connection(&cfg))
        .await
        .map_err(|err| AppError::internal("The device test stopped unexpectedly.", err))?;

    match result {
        Ok(info) => {
            let saved = info.clone();
            with_db(&state, move |conn| {
                db::save_device_info(conn, &saved)?;
                Ok(())
            })
            .await?;

            let label = if info.device_name.is_empty() {
                "ZKTeco terminal".to_string()
            } else {
                info.device_name.clone()
            };
            Ok(Json(json!({
                "ok": true,
                "message": format!("Connected to {label}."),
                "info": info,
            })))
        }
        Err(err) => Err(AppError::bad_gateway(device::describe_error(&err))),
    }
}

/// Sync users and punches from the terminal into the local database.
/// Only one sync can run at a time. A database failure rolls the whole sync back.
pub async fn run_sync(state: &AppState) -> AppResult<SyncResult> {
    let sync_lock = state.sync_lock.clone();
    let _guard = sync_lock
        .try_lock()
        .map_err(|_| AppError::conflict("A device sync is already running. Wait for it to finish."))?;

    let cfg = with_db(state, |conn| {
        credentials_from_settings(&db::load_settings(conn))
    })
    .await?;

    let attempt_at = format_datetime(local_now());
    let attempt_key = attempt_at.clone();
    with_db(state, move |conn| {
        db::set_setting(conn, "last_attempt_at", &attempt_key)?;
        Ok(())
    })
    .await?;

    let result = tokio::task::spawn_blocking(move || device::fetch_all(&cfg))
        .await
        .map_err(|err| AppError::internal("The device sync stopped unexpectedly.", err))?;

    match result {
        Ok(snapshot) => {
            let synced_at = format_datetime(local_now());
            let result = with_db(state, move |conn| {
                db::apply_sync(conn, &snapshot, &attempt_at, &synced_at)
            })
            .await?;
            tracing::info!(
                "Sync complete: {} new punches, {} new employees",
                result.logs_added,
                result.users_added
            );
            Ok(result)
        }
        Err(err) => {
            let message = device::describe_error(&err);
            let failed_at = format_datetime(local_now());
            let message_for_db = message.clone();
            let _ = with_db(state, move |conn| {
                db::record_sync_failure(conn, &message_for_db, &failed_at)?;
                Ok(())
            })
            .await;
            tracing::warn!("Sync failed: {message}");
            Err(AppError::bad_gateway(message))
        }
    }
}

pub async fn sync_device(State(state): State<AppState>) -> AppResult<Json<SyncResult>> {
    Ok(Json(run_sync(&state).await?))
}

fn should_auto_sync(settings: &Settings) -> bool {
    if !settings.auto_sync || settings.device_ip.trim().is_empty() {
        return false;
    }
    let now = local_now();
    match settings
        .last_attempt_at
        .as_deref()
        .and_then(parse_local_datetime)
    {
        Some(last) => {
            let elapsed = (now - last).num_seconds();
            // A negative value means the PC clock moved back. Sync again after a minute.
            elapsed < -60 || elapsed >= settings.sync_interval_minutes as i64 * 60
        }
        None => true,
    }
}

/// Background tick. The server checks every 15 seconds whether auto sync is due.
pub async fn auto_sync_tick(state: AppState) {
    let due = with_db(&state, |conn| {
        Ok(should_auto_sync(&db::load_settings(conn)))
    })
    .await
    .unwrap_or(false);

    if !due {
        return;
    }

    match run_sync(&state).await {
        Ok(result) => tracing::info!("Auto sync: {}", result.message),
        Err(err) if err.status == StatusCode::CONFLICT => {}
        Err(err) => tracing::info!("Auto sync did not complete: {}", err.message),
    }
}

// ---------------------------------------------------------------------------
// Shifts & Roster
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ShiftQuery {
    employee_id: Option<i64>,
    date: Option<String>,
}

fn shift_row_to_model(row: db::ShiftRow) -> Shift {
    Shift {
        id: row.id,
        name: row.name,
        start_time: row.start_time,
        end_time: row.end_time,
        crosses_midnight: row.crosses_midnight,
        color: row.color,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }
}

pub async fn list_shifts(State(state): State<AppState>) -> AppResult<Json<Vec<Shift>>> {
    let shifts = with_db(&state, |conn| Ok(db::list_shifts(conn)?.into_iter().map(shift_row_to_model).collect::<Vec<_>>())).await?;
    Ok(Json(shifts))
}

pub async fn get_shift(State(state): State<AppState>, Path(id): Path<i64>) -> AppResult<Json<Shift>> {
    let shift = with_db(&state, move |conn| Ok(db::get_shift(conn, id)?.map(shift_row_to_model))).await?
        .ok_or_else(|| AppError::not_found("Shift not found"))?;
    Ok(Json(shift))
}

pub async fn create_shift(
    State(state): State<AppState>,
    Json(input): Json<ShiftInput>,
) -> AppResult<Json<Shift>> {
    let clean = input.validated().map_err(AppError::bad_request)?;
    let name = clean.name.clone();
    let now = format_datetime(local_now());
    let id = with_db(&state, move |conn| Ok(db::create_shift(conn, &clean.name, &clean.start_time, &clean.end_time, clean.crosses_midnight, &clean.color, &now)?)).await?;
    let shift = with_db(&state, move |conn| Ok(db::get_shift(conn, id)?.map(shift_row_to_model))).await?
        .ok_or_else(|| AppError::internal("Shift created but not found", ""))?;
    with_db(&state, move |conn| {
        db::log_action(conn, "admin", "create_shift", "shift", &id.to_string(), &format!("Created shift {}", name));
        Ok(())
    }).await?;
    Ok(Json(shift))
}

pub async fn update_shift(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<ShiftInput>,
) -> AppResult<Json<Shift>> {
    let clean = input.validated().map_err(AppError::bad_request)?;
    let name = clean.name.clone();
    let now = format_datetime(local_now());
    with_db(&state, move |conn| Ok(db::update_shift(conn, id, &clean.name, &clean.start_time, &clean.end_time, clean.crosses_midnight, &clean.color, &now)?)).await?;
    let shift = with_db(&state, move |conn| Ok(db::get_shift(conn, id)?.map(shift_row_to_model))).await?
        .ok_or_else(|| AppError::not_found("Shift not found"))?;
    with_db(&state, move |conn| {
        db::log_action(conn, "admin", "update_shift", "shift", &id.to_string(), &format!("Updated shift {}", name));
        Ok(())
    }).await?;
    Ok(Json(shift))
}

pub async fn delete_shift(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    with_db(&state, move |conn| {
        db::delete_shift(conn, id)?;
        db::log_action(conn, "admin", "delete_shift", "shift", &id.to_string(), "Deleted shift");
        Ok(())
    }).await?;
    Ok(Json(json!({"ok": true, "message": "Shift deleted"})))
}

// Employee shift assignments (roster)
pub async fn list_employee_shifts(
    State(state): State<AppState>,
    Path(employee_id): Path<i64>,
) -> AppResult<Json<Vec<EmployeeShift>>> {
    let shifts = with_db(&state, move |conn| {
        let rows = db::list_employee_shifts(conn, employee_id)?;
        let result: Vec<EmployeeShift> = rows.into_iter().map(|es| EmployeeShift {
            id: es.id,
            employee_id: es.employee_id,
            shift_id: es.shift_id,
            day_of_week: es.day_of_week,
            effective_date: es.effective_date,
            effective_from: es.effective_from,
            effective_to: es.effective_to,
            created_at: es.created_at,
        }).collect();
        Ok(result)
    }).await?;
    Ok(Json(shifts))
}

pub async fn create_employee_shift(
    State(state): State<AppState>,
    Path(employee_id): Path<i64>,
    Json(input): Json<EmployeeShiftInput>,
) -> AppResult<Json<EmployeeShift>> {
    if input.employee_id != employee_id {
        return Err(AppError::bad_request("Employee ID mismatch"));
    }
    let now = format_datetime(local_now());
    let id = with_db(&state, move |conn| Ok(db::create_employee_shift(
        conn,
        input.employee_id,
        input.shift_id,
        input.day_of_week,
        input.effective_date.as_deref(),
        &input.effective_from,
        input.effective_to.as_deref(),
        &now,
    )?)).await?;
    let shift_row = with_db(&state, move |conn| Ok(db::get_employee_shift(conn, id)?)).await?
        .ok_or_else(|| AppError::internal("Employee shift created but not found", ""))?;
    let shift = EmployeeShift {
        id: shift_row.id,
        employee_id: shift_row.employee_id,
        shift_id: shift_row.shift_id,
        day_of_week: shift_row.day_of_week,
        effective_date: shift_row.effective_date,
        effective_from: shift_row.effective_from,
        effective_to: shift_row.effective_to,
        created_at: shift_row.created_at,
    };
    with_db(&state, move |conn| {
        db::log_action(conn, "admin", "create_employee_shift", "employee_shift", &id.to_string(), &format!("Assigned shift {} to employee {}", input.shift_id, employee_id));
        Ok(())
    }).await?;
    Ok(Json(shift))
}

pub async fn delete_employee_shift(
    State(state): State<AppState>,
    Path((_employee_id, id)): Path<(i64, i64)>,
) -> AppResult<Json<Value>> {
    with_db(&state, move |conn| {
        db::delete_employee_shift(conn, id)?;
        db::log_action(conn, "admin", "delete_employee_shift", "employee_shift", &id.to_string(), "Removed shift assignment");
        Ok(())
    }).await?;
    Ok(Json(json!({"ok": true, "message": "Shift assignment removed"})))
}

// Roster calendar view
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RosterQuery {
    pub from: String,
    pub to: String,
}

pub async fn get_roster(
    State(state): State<AppState>,
    Query(query): Query<RosterQuery>,
) -> AppResult<Json<Vec<crate::models::RosterEntry>>> {
    let entries = with_db(&state, move |conn| Ok(db::get_roster_for_range(conn, &query.from, &query.to)?)).await?;
    let result: Vec<crate::models::RosterEntry> = entries.into_iter().map(|(es, s, pin, name)| {
        crate::models::RosterEntry {
            employee_shift: crate::models::EmployeeShift {
                id: es.id,
                employee_id: es.employee_id,
                shift_id: es.shift_id,
                day_of_week: es.day_of_week,
                effective_date: es.effective_date,
                effective_from: es.effective_from,
                effective_to: es.effective_to,
                created_at: es.created_at,
            },
            shift: crate::models::Shift {
                id: s.id,
                name: s.name,
                start_time: s.start_time,
                end_time: s.end_time,
                crosses_midnight: s.crosses_midnight,
                color: s.color,
                created_at: s.created_at,
                updated_at: s.updated_at,
            },
            employee_pin: pin,
            employee_name: name,
        }
    }).collect();
    Ok(Json(result))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkRosterInput {
    pub employee_ids: Vec<i64>,
    pub shift_ids: Vec<i64>,
    #[serde(default)]
    pub days_of_week: Vec<i64>,
    pub effective_date: Option<String>,
    pub effective_from: String,
    pub effective_to: Option<String>,
}

pub async fn bulk_assign_shifts(
    State(state): State<AppState>,
    Json(input): Json<BulkRosterInput>,
) -> AppResult<Json<Value>> {
    if input.employee_ids.is_empty() {
        return Err(AppError::bad_request("Select at least one employee."));
    }
    if input.shift_ids.is_empty() {
        return Err(AppError::bad_request("Select at least one shift."));
    }
    let mut days = input.days_of_week;
    days.sort_unstable();
    days.dedup();
    if days.iter().any(|d| !(0..=6).contains(d)) {
        return Err(AppError::bad_request("Weekdays must be between Sunday (0) and Saturday (6)."));
    }
    let effective_date = input
        .effective_date
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if days.is_empty() && effective_date.is_none() {
        return Err(AppError::bad_request("Choose at least one weekday or a specific date."));
    }
    let effective_from = input.effective_from.trim().to_string();
    let from_date = NaiveDate::parse_from_str(&effective_from, "%Y-%m-%d")
        .map_err(|_| AppError::bad_request("Start date must be a valid date."))?;
    let effective_to = input
        .effective_to
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if let Some(to) = &effective_to {
        let to_date = NaiveDate::parse_from_str(to, "%Y-%m-%d")
            .map_err(|_| AppError::bad_request("End date must be a valid date."))?;
        if to_date < from_date {
            return Err(AppError::bad_request("End date cannot be earlier than the start date."));
        }
    }
    if let Some(date) = &effective_date {
        let date_value = NaiveDate::parse_from_str(date, "%Y-%m-%d")
            .map_err(|_| AppError::bad_request("Specific date must be a valid date."))?;
        let after_end = effective_to
            .as_deref()
            .and_then(|to| NaiveDate::parse_from_str(to, "%Y-%m-%d").ok())
            .is_some_and(|to| date_value > to);
        if date_value < from_date || after_end {
            return Err(AppError::bad_request("Specific date must be within the start and end date."));
        }
    }
    let employee_ids = input.employee_ids;
    let shift_ids = input.shift_ids;
    let now = format_datetime(local_now());
    let created = with_db(&state, move |conn| {
        let created = db::create_employee_shifts_bulk(
            conn,
            &employee_ids,
            &shift_ids,
            &days,
            effective_date.as_deref(),
            &effective_from,
            effective_to.as_deref(),
            &now,
        )?;
        if created > 0 {
            db::log_action(
                conn,
                "admin",
                "bulk_assign_shifts",
                "employee_shift",
                "",
                &format!("Assigned {} shift slot(s)", created),
            );
        }
        Ok(created)
    })
    .await?;
    let message = if created == 0 {
        "Those assignments already exist.".to_string()
    } else {
        format!("Assigned {} shift {}.", created, if created == 1 { "slot" } else { "slots" })
    };
    Ok(Json(json!({"ok": true, "created": created, "message": message})))
}

// Helper: get shift for employee on date (for attendance calculation)
async fn get_shift_for_employee_on_date(
    state: &AppState,
    employee_id: i64,
    date: String,
) -> AppResult<Option<Shift>> {
    let result = with_db(state, move |conn| Ok(db::get_shift_for_employee_on_date(conn, employee_id, &date)?)).await?;
    Ok(result.map(|(shift, _)| shift_row_to_model(shift)))
}

// ---------------------------------------------------------------------------
// Leave Types
// ---------------------------------------------------------------------------

fn leave_type_row_to_model(row: db::LeaveTypeRow) -> LeaveType {
    LeaveType {
        id: row.id,
        name: row.name,
        color: row.color,
        requires_approval: row.requires_approval,
        paid: row.paid,
        max_days_per_year: row.max_days_per_year,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }
}

pub async fn list_leave_types(State(state): State<AppState>) -> AppResult<Json<Vec<LeaveType>>> {
    let types = with_db(&state, |conn| Ok(db::list_leave_types(conn)?.into_iter().map(leave_type_row_to_model).collect::<Vec<_>>())).await?;
    Ok(Json(types))
}

pub async fn get_leave_type(State(state): State<AppState>, Path(id): Path<i64>) -> AppResult<Json<LeaveType>> {
    let lt = with_db(&state, move |conn| Ok(db::get_leave_type(conn, id)?.map(leave_type_row_to_model))).await?
        .ok_or_else(|| AppError::not_found("Leave type not found"))?;
    Ok(Json(lt))
}

pub async fn create_leave_type(
    State(state): State<AppState>,
    Json(input): Json<LeaveTypeInput>,
) -> AppResult<Json<LeaveType>> {
    let clean = input.validated().map_err(AppError::bad_request)?;
    let name = clean.name.clone();
    let now = format_datetime(local_now());
    let id = with_db(&state, move |conn| Ok(db::create_leave_type(conn, &clean.name, &clean.color, clean.requires_approval, clean.paid, clean.max_days_per_year, &now)?)).await?;
    let lt = with_db(&state, move |conn| Ok(db::get_leave_type(conn, id)?.map(leave_type_row_to_model))).await?
        .ok_or_else(|| AppError::internal("Leave type created but not found", ""))?;
    with_db(&state, move |conn| {
        db::log_action(conn, "admin", "create_leave_type", "leave_type", &id.to_string(), &format!("Created leave type {}", name));
        Ok(())
    }).await?;
    Ok(Json(lt))
}

pub async fn update_leave_type(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<LeaveTypeInput>,
) -> AppResult<Json<LeaveType>> {
    let clean = input.validated().map_err(AppError::bad_request)?;
    let name = clean.name.clone();
    let now = format_datetime(local_now());
    with_db(&state, move |conn| Ok(db::update_leave_type(conn, id, &clean.name, &clean.color, clean.requires_approval, clean.paid, clean.max_days_per_year, &now)?)).await?;
    let lt = with_db(&state, move |conn| Ok(db::get_leave_type(conn, id)?.map(leave_type_row_to_model))).await?
        .ok_or_else(|| AppError::not_found("Leave type not found"))?;
    with_db(&state, move |conn| {
        db::log_action(conn, "admin", "update_leave_type", "leave_type", &id.to_string(), &format!("Updated leave type {}", name));
        Ok(())
    }).await?;
    Ok(Json(lt))
}

pub async fn delete_leave_type(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    with_db(&state, move |conn| {
        db::delete_leave_type(conn, id)?;
        db::log_action(conn, "admin", "delete_leave_type", "leave_type", &id.to_string(), "Deleted leave type");
        Ok(())
    }).await?;
    Ok(Json(json!({"ok": true, "message": "Leave type deleted"})))
}

// ---------------------------------------------------------------------------
// Leave Requests
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeaveRequestQuery {
    pub employee_id: Option<i64>,
    pub status: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
}

pub async fn list_leave_requests(
    State(state): State<AppState>,
    Query(query): Query<LeaveRequestQuery>,
) -> AppResult<Json<Vec<LeaveRequest>>> {
    let requests = with_db(&state, move |conn| {
        let rows = db::list_leave_requests_with_details(conn, query.employee_id, query.status.as_deref(), query.from.as_deref(), query.to.as_deref())?;
        let result: Vec<LeaveRequest> = rows.into_iter().map(|(lr, emp_name, emp_pin, lt_name, lt_color)| {
            LeaveRequest {
                id: lr.id,
                employee_id: lr.employee_id,
                leave_type_id: lr.leave_type_id,
                from_date: lr.from_date,
                to_date: lr.to_date,
                reason: lr.reason,
                status: lr.status,
                approver: lr.approver,
                approved_at: lr.approved_at,
                created_at: lr.created_at,
                updated_at: lr.updated_at,
                employee_name: Some(emp_name),
                employee_pin: Some(emp_pin),
                leave_type_name: Some(lt_name),
                leave_type_color: Some(lt_color),
            }
        }).collect();
        Ok(result)
    }).await?;
    Ok(Json(requests))
}

pub async fn get_leave_request(State(state): State<AppState>, Path(id): Path<i64>) -> AppResult<Json<LeaveRequest>> {
    let request = with_db(&state, move |conn| {
        let rows = db::list_leave_requests_with_details(conn, None, None, None, None)?;
        let opt = rows.into_iter().find(|(lr, _, _, _, _)| lr.id == id).map(|(lr, emp_name, emp_pin, lt_name, lt_color)| {
            LeaveRequest {
                id: lr.id,
                employee_id: lr.employee_id,
                leave_type_id: lr.leave_type_id,
                from_date: lr.from_date,
                to_date: lr.to_date,
                reason: lr.reason,
                status: lr.status,
                approver: lr.approver,
                approved_at: lr.approved_at,
                created_at: lr.created_at,
                updated_at: lr.updated_at,
                employee_name: Some(emp_name),
                employee_pin: Some(emp_pin),
                leave_type_name: Some(lt_name),
                leave_type_color: Some(lt_color),
            }
        });
        Ok(opt)
    }).await?
    .ok_or_else(|| AppError::not_found("Leave request not found"))?;
    Ok(Json(request))
}

pub async fn create_leave_request(
    State(state): State<AppState>,
    Json(input): Json<LeaveRequestInput>,
) -> AppResult<Json<LeaveRequest>> {
    let clean = input.validated().map_err(AppError::bad_request)?;
    let from_date = clean.from_date.clone();
    let to_date = clean.to_date.clone();
    let emp_id = clean.employee_id;
    let now = format_datetime(local_now());
    let id = with_db(&state, move |conn| Ok(db::create_leave_request(conn, clean.employee_id, clean.leave_type_id, &clean.from_date, &clean.to_date, &clean.reason, &now)?)).await?;
    with_db(&state, move |conn| {
        db::log_action(conn, "admin", "create_leave_request", "leave_request", &id.to_string(), &format!("Leave request for employee {} from {} to {}", emp_id, from_date, to_date));
        Ok(())
    }).await?;
    // Return the created request with details
    let request = with_db(&state, move |conn| {
        let rows = db::list_leave_requests_with_details(conn, Some(clean.employee_id), None, None, None)?;
        let opt = rows.into_iter().find(|(lr, _, _, _, _)| lr.id == id).map(|(lr, emp_name, emp_pin, lt_name, lt_color)| {
            LeaveRequest {
                id: lr.id,
                employee_id: lr.employee_id,
                leave_type_id: lr.leave_type_id,
                from_date: lr.from_date,
                to_date: lr.to_date,
                reason: lr.reason,
                status: lr.status,
                approver: lr.approver,
                approved_at: lr.approved_at,
                created_at: lr.created_at,
                updated_at: lr.updated_at,
                employee_name: Some(emp_name),
                employee_pin: Some(emp_pin),
                leave_type_name: Some(lt_name),
                leave_type_color: Some(lt_color),
            }
        });
        Ok(opt)
    }).await?
    .ok_or_else(|| AppError::internal("Leave request created but not found", ""))?;
    Ok(Json(request))
}

pub async fn approve_leave_request(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<LeaveApprovalInput>,
) -> AppResult<Json<LeaveRequest>> {
    let status = input.status.trim().to_lowercase();
    if status != "approved" && status != "rejected" {
        return Err(AppError::bad_request("Status must be 'approved' or 'rejected'."));
    }
    let status_for_log = status.clone();
    let now = format_datetime(local_now());
    with_db(&state, move |conn| Ok(db::update_leave_request_status(conn, id, &status, "admin", &now)?)).await?;
    with_db(&state, move |conn| {
        db::log_action(conn, "admin", "approve_leave_request", "leave_request", &id.to_string(), &format!("Leave request {}", status_for_log));
        Ok(())
    }).await?;
    let request = with_db(&state, move |conn| {
        let rows = db::list_leave_requests_with_details(conn, None, None, None, None)?;
        let opt = rows.into_iter().find(|(lr, _, _, _, _)| lr.id == id).map(|(lr, emp_name, emp_pin, lt_name, lt_color)| {
            LeaveRequest {
                id: lr.id,
                employee_id: lr.employee_id,
                leave_type_id: lr.leave_type_id,
                from_date: lr.from_date,
                to_date: lr.to_date,
                reason: lr.reason,
                status: lr.status,
                approver: lr.approver,
                approved_at: lr.approved_at,
                created_at: lr.created_at,
                updated_at: lr.updated_at,
                employee_name: Some(emp_name),
                employee_pin: Some(emp_pin),
                leave_type_name: Some(lt_name),
                leave_type_color: Some(lt_color),
            }
        });
        Ok(opt)
    }).await?
    .ok_or_else(|| AppError::not_found("Leave request not found"))?;
    Ok(Json(request))
}

pub async fn delete_leave_request(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    with_db(&state, move |conn| {
        db::delete_leave_request(conn, id)?;
        db::log_action(conn, "admin", "delete_leave_request", "leave_request", &id.to_string(), "Deleted leave request");
        Ok(())
    }).await?;
    Ok(Json(json!({"ok": true, "message": "Leave request deleted"})))
}

// ---------------------------------------------------------------------------
// Holidays
// ---------------------------------------------------------------------------

fn holiday_row_to_model(row: db::HolidayRow) -> Holiday {
    Holiday {
        id: row.id,
        name: row.name,
        date: row.date,
        is_recurring: row.is_recurring,
        description: row.description,
        created_at: row.created_at,
    }
}

pub async fn list_holidays(State(state): State<AppState>) -> AppResult<Json<Vec<Holiday>>> {
    let holidays = with_db(&state, |conn| Ok(db::list_holidays(conn)?.into_iter().map(holiday_row_to_model).collect::<Vec<_>>())).await?;
    Ok(Json(holidays))
}

pub async fn get_holiday(State(state): State<AppState>, Path(id): Path<i64>) -> AppResult<Json<Holiday>> {
    let holiday = with_db(&state, move |conn| Ok(db::get_holiday(conn, id)?.map(holiday_row_to_model))).await?
        .ok_or_else(|| AppError::not_found("Holiday not found"))?;
    Ok(Json(holiday))
}

pub async fn create_holiday(
    State(state): State<AppState>,
    Json(input): Json<HolidayInput>,
) -> AppResult<Json<Holiday>> {
    let clean = input.validated().map_err(AppError::bad_request)?;
    let name = clean.name.clone();
    let now = format_datetime(local_now());
    let id = with_db(&state, move |conn| Ok(db::create_holiday(conn, &clean.name, &clean.date, clean.is_recurring, &clean.description, &now)?)).await?;
    let holiday = with_db(&state, move |conn| Ok(db::get_holiday(conn, id)?.map(holiday_row_to_model))).await?
        .ok_or_else(|| AppError::internal("Holiday created but not found", ""))?;
    with_db(&state, move |conn| {
        db::log_action(conn, "admin", "create_holiday", "holiday", &id.to_string(), &format!("Created holiday {}", name));
        Ok(())
    }).await?;
    Ok(Json(holiday))
}

pub async fn update_holiday(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<HolidayInput>,
) -> AppResult<Json<Holiday>> {
    let clean = input.validated().map_err(AppError::bad_request)?;
    let name = clean.name.clone();
    let now = format_datetime(local_now());
    with_db(&state, move |conn| Ok(db::update_holiday(conn, id, &clean.name, &clean.date, clean.is_recurring, &clean.description, &now)?)).await?;
    let holiday = with_db(&state, move |conn| Ok(db::get_holiday(conn, id)?.map(holiday_row_to_model))).await?
        .ok_or_else(|| AppError::not_found("Holiday not found"))?;
    with_db(&state, move |conn| {
        db::log_action(conn, "admin", "update_holiday", "holiday", &id.to_string(), &format!("Updated holiday {}", name));
        Ok(())
    }).await?;
    Ok(Json(holiday))
}

pub async fn delete_holiday(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    with_db(&state, move |conn| {
        db::delete_holiday(conn, id)?;
        db::log_action(conn, "admin", "delete_holiday", "holiday", &id.to_string(), "Deleted holiday");
        Ok(())
    }).await?;
    Ok(Json(json!({"ok": true, "message": "Holiday deleted"})))
}

pub async fn get_holidays_for_range(
    State(state): State<AppState>,
    Query(query): Query<RosterQuery>,
) -> AppResult<Json<Vec<Holiday>>> {
    let holidays = with_db(&state, move |conn| Ok(db::get_holidays_for_range(conn, &query.from, &query.to)?.into_iter().map(holiday_row_to_model).collect::<Vec<_>>())).await?;
    Ok(Json(holidays))
}

// ---------------------------------------------------------------------------
// Dashboard
// ---------------------------------------------------------------------------

pub async fn dashboard(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let payload = with_db(&state, |conn| {
        let now = local_now();
        let today = now.date();
        let settings = db::load_settings(conn);
        let global_schedule = Schedule::from_settings(&settings);
        let all_employees = load_employees(conn)?;
        let active: Vec<EmployeeLite> = all_employees.iter().filter(|e| e.active).cloned().collect();
        let today_key = format_date(today);

        let week_start = week_start_monday(today);
        let week_end = week_start + Duration::days(6);
        let logs = load_logs(conn, week_start, today)?;

        // Helper to get schedule for employee on date
        let get_schedule = |emp: &EmployeeLite, date: NaiveDate| -> Schedule {
            let date_str = format_date(date);
            if let Ok(Some((shift_row, _))) = db::get_shift_for_employee_on_date(conn, emp.id, &date_str) {
                let shift = Shift {
                    id: shift_row.id,
                    name: shift_row.name,
                    start_time: shift_row.start_time,
                    end_time: shift_row.end_time,
                    crosses_midnight: shift_row.crosses_midnight,
                    color: shift_row.color,
                    created_at: shift_row.created_at,
                    updated_at: shift_row.updated_at,
                };
                Schedule::from_shift(&shift, global_schedule.workdays.clone(), emp.required_minutes.unwrap_or(0))
            } else {
                global_schedule.clone()
            }
        };

        let mut today_records: Vec<DayRecord> = Vec::with_capacity(active.len());
        for emp in &active {
            let key = (today_key.clone(), emp.pin.clone());
            let empty = Vec::new();
            let schedule = get_schedule(emp, today);
            today_records.push(build_day(
                emp,
                logs.get(&key).unwrap_or(&empty),
                today,
                now,
                &schedule,
            ));
        }

        let employee_count = active.len();
        let checked_in = today_records
            .iter()
            .filter(|r| !r.punches.is_empty())
            .count();
        let late = today_records.iter().filter(|r| r.is_late).count();
        let on_time = checked_in.saturating_sub(late);
        let absent = today_records.iter().filter(|r| r.status == "absent").count();
        let pending = today_records.iter().filter(|r| r.status == "pending").count();
        let not_checked_out = today_records
            .iter()
            .filter(|r| r.punches.len() == 1)
            .count();
        let today_workday = global_schedule.is_workday(today);
        let expected = if today_workday { employee_count } else { 0 };
        let attendance_rate = if expected > 0 {
            round1(checked_in as f64 / expected as f64 * 100.0)
        } else {
            0.0
        };
        let on_time_rate = if checked_in > 0 {
            round1(on_time as f64 / checked_in as f64 * 100.0)
        } else {
            0.0
        };

        // Current week, Monday to Sunday.
        let mut week_days = Vec::with_capacity(7);
        for offset in 0..7 {
            let date = week_start + Duration::days(offset);
            let key_date = format_date(date);
            let workday = global_schedule.is_workday(date);
            let future = date > today;
            let (day_checked_in, day_on_time, day_late, day_absent, day_pending) = if future {
                (0, 0, 0, 0, 0)
            } else {
                let mut checked = 0;
                let mut on_time_count = 0;
                let mut late_count = 0;
                let mut absent_count = 0;
                let mut pending_count = 0;
                for emp in &active {
                    let key = (key_date.clone(), emp.pin.clone());
                    let empty = Vec::new();
                    let schedule = get_schedule(emp, date);
                    let rec = build_day(emp, logs.get(&key).unwrap_or(&empty), date, now, &schedule);
                    if !rec.punches.is_empty() {
                        checked += 1;
                        if rec.is_late {
                            late_count += 1;
                        } else {
                            on_time_count += 1;
                        }
                    }
                    if rec.status == "absent" {
                        absent_count += 1;
                    }
                    if rec.status == "pending" {
                        pending_count += 1;
                    }
                }
                (checked, on_time_count, late_count, absent_count, pending_count)
            };
            week_days.push(json!({
                "date": key_date,
                "weekday": crate::attendance::weekday_number(date),
                "isWorkday": workday,
                "isToday": date == today,
                "isFuture": future,
                "checkedIn": day_checked_in,
                "onTime": day_on_time,
                "late": day_late,
                "absent": day_absent,
                "pending": day_pending,
            }));
        }

        // Recent punches with enough context to say check-in or check-out.
        let mut recent = Vec::new();
        {
            let mut stmt = conn.prepare(
                "SELECT l.id, l.pin, l.punch_time, l.source, l.verify_mode,
                        COALESCE(e.name, 'User ' || l.pin), COALESCE(e.department, ''),
                        (SELECT COUNT(*) FROM attendance_logs l2
                          WHERE l2.pin = l.pin AND substr(l2.punch_time, 1, 10) = substr(l.punch_time, 1, 10)),
                        (SELECT MIN(punch_time) FROM attendance_logs l2
                          WHERE l2.pin = l.pin AND substr(l2.punch_time, 1, 10) = substr(l.punch_time, 1, 10)),
                        (SELECT MAX(punch_time) FROM attendance_logs l2
                          WHERE l2.pin = l.pin AND substr(l2.punch_time, 1, 10) = substr(l.punch_time, 1, 10))
                 FROM attendance_logs l
                 LEFT JOIN employees e ON e.pin = l.pin
                 ORDER BY l.punch_time DESC, l.id DESC
                 LIMIT 8",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4).unwrap_or_default(),
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6).unwrap_or_default(),
                    row.get::<_, i64>(7)?,
                    row.get::<_, Option<String>>(8)?,
                    row.get::<_, Option<String>>(9)?,
                ))
            })?;
            for row in rows {
                let (id, pin, punch_time, source, verify_mode, name, department, count, first, last) = row?;
                let activity_type = if count <= 1 {
                    "in"
                } else if first.as_deref() == Some(punch_time.as_str()) {
                    "in"
                } else if last.as_deref() == Some(punch_time.as_str()) {
                    "out"
                } else {
                    "punch"
                };
                let date_part = punch_time.get(0..10).unwrap_or("");
                let date = parse_date(date_part);
                let punch_minutes = punch_time
                    .get(11..16)
                    .and_then(hhmm_to_minutes)
                    .unwrap_or(0);
                let is_late = date.map(|d| global_schedule.is_workday(d)).unwrap_or(false)
                    && punch_minutes > global_schedule.late_after_min;
                recent.push(json!({
                    "id": id,
                    "pin": pin,
                    "name": name,
                    "department": department,
                    "punchTime": punch_time,
                    "date": date_part,
                    "time": punch_time.get(11..16).unwrap_or(""),
                    "source": source,
                    "verifyMode": verify_mode,
                    "activityType": activity_type,
                    "isLate": is_late,
                }));
            }
        }

        let not_in: Vec<Value> = today_records
            .iter()
            .filter(|r| r.status == "pending" || r.status == "absent")
            .take(6)
            .map(|r| {
                json!({
                    "pin": r.pin,
                    "name": r.name,
                    "department": r.department,
                    "status": r.status,
                })
            })
            .collect();
        let not_in_count = pending + absent;

        Ok(json!({
            "date": today_key,
            "schedule": schedule_json(&global_schedule),
            "stats": {
                "employeeCount": employee_count,
                "checkedIn": checked_in,
                "onTime": on_time,
                "late": late,
                "absent": absent,
                "pending": pending,
                "notCheckedOut": not_checked_out,
                "attendanceRate": attendance_rate,
                "onTimeRate": on_time_rate,
                "isWorkday": today_workday,
                "lateAfter": global_schedule.late_after,
                "workdayStart": global_schedule.start,
                "workdayEnd": global_schedule.end,
            },
            "week": {
                "start": format_date(week_start),
                "end": format_date(week_end),
                "days": week_days,
            },
            "recent": recent,
            "notIn": not_in,
            "notInCount": not_in_count,
            "lastSuccessAt": settings.last_success_at,
            "lastSyncStatus": settings.last_sync_status,
            "lastSyncMessage": settings.last_sync_message,
            "device": {
                "ip": settings.device_ip,
                "port": settings.device_port,
                "configured": !settings.device_ip.trim().is_empty(),
            },
        }))
    })
    .await?;

    Ok(Json(payload))
}

// ---------------------------------------------------------------------------
// Employees
// ---------------------------------------------------------------------------

pub async fn list_employees(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let payload = with_db(&state, |conn| {
        let now = local_now();
        let today = now.date();
        let settings = db::load_settings(conn);
        let schedule = Schedule::from_settings(&settings);
        let employees = load_employees(conn)?;
        let today_logs = load_logs(conn, today, today)?;

        let mut seen: HashMap<String, (String, i64)> = HashMap::new();
        {
            let mut stmt = conn.prepare(
                "SELECT pin, MAX(punch_time), COUNT(*) FROM attendance_logs GROUP BY pin",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            })?;
            for row in rows {
                let (pin, last, count) = row?;
                seen.insert(pin, (last, count));
            }
        }

        let active_count = employees.iter().filter(|e| e.active).count();
        let list: Vec<Value> = employees
            .iter()
            .map(|emp| {
                let (today_status, today_check_in) = if emp.active {
                    let key = (format_date(today), emp.pin.clone());
                    let empty = Vec::new();
                    let rec = build_day(
                        emp,
                        today_logs.get(&key).unwrap_or(&empty),
                        today,
                        now,
                        &schedule,
                    );
                    (rec.status, rec.check_in)
                } else {
                    ("inactive".to_string(), None)
                };
                let (last_seen, total_punches) = match seen.get(&emp.pin) {
                    Some((last, count)) => (Some(last.clone()), *count),
                    None => (None, 0),
                };
                json!({
                    "id": emp.id,
                    "pin": emp.pin,
                    "name": emp.name,
                    "department": emp.department,
                    "role": emp.role,
                    "active": emp.active,
                    "ruleType": emp.rule_type,
                    "requiredMinutes": emp.required_minutes,
                    "hourlyRate": emp.hourly_rate,
                    "overtimeRate": emp.overtime_rate,
                    "todayStatus": today_status,
                    "todayCheckIn": today_check_in,
                    "lastSeen": last_seen,
                    "totalPunches": total_punches,
                })
            })
            .collect();

        Ok(json!({
            "employees": list,
            "total": employees.len(),
            "active": active_count,
        }))
    })
    .await?;

    Ok(Json(payload))
}

pub async fn create_employee(
    State(state): State<AppState>,
    Json(payload): Json<EmployeePayload>,
) -> AppResult<Json<Value>> {
    let value = payload.clean().map_err(AppError::bad_request)?;
    let display_name = value.name.clone();
    let now = format_datetime(local_now());

    let id = with_db(&state, move |conn| {
        let existing: Option<i64> = conn
            .query_row(
                "SELECT id FROM employees WHERE pin = ?1",
                params![value.pin],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(existing_id) = existing {
            let hint = if existing_id > 0 {
                " Edit that employee instead, or use the Inactive tab to find the old record."
            } else {
                ""
            };
            return Err(AppError::conflict(format!(
                "PIN {} already exists.{hint}",
                value.pin
            )));
        }
        conn.execute(
            "INSERT INTO employees(pin, name, department, role, active, rule_type, required_minutes, hourly_rate, overtime_rate, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
            params![
                value.pin,
                value.name,
                value.department,
                value.role,
                if value.active { 1 } else { 0 },
                value.rule_type,
                value.required_minutes,
                value.hourly_rate,
                value.overtime_rate,
                now
            ],
        )?;
        let new_id = conn.last_insert_rowid();
        db::log_action(
            conn,
            "admin",
            "create_employee",
            "employee",
            &value.pin,
            &format!(
                "{}\u{00a0}({}) added; rule {}; duty {}; rate {}; overtime rate {}",
                value.name,
                value.pin,
                value.rule_type,
                value.required_minutes.map(|v| v.to_string()).unwrap_or_else(|| "default".to_string()),
                value.hourly_rate.map(|v| v.to_string()).unwrap_or_else(|| "default".to_string()),
                value.overtime_rate.map(|v| v.to_string()).unwrap_or_else(|| "default".to_string()),
            ),
        );
        Ok(new_id)
    })
    .await?;

    Ok(Json(json!({
        "ok": true,
        "id": id,
        "message": format!("{} was added.", display_name),
    })))
}

pub async fn update_employee(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(payload): Json<EmployeePayload>,
) -> AppResult<Json<Value>> {
    let value = payload.clean().map_err(AppError::bad_request)?;
    let display_name = value.name.clone();
    let now = format_datetime(local_now());

    with_db(&state, move |conn| {
        let old_pin: Option<String> = conn
            .query_row("SELECT pin FROM employees WHERE id = ?1", params![id], |row| {
                row.get(0)
            })
            .optional()?;
        let Some(old_pin) = old_pin else {
            return Err(AppError::not_found("This employee no longer exists."));
        };
        let old_row: Option<(String, String, String, String, i64, String, Option<i64>, Option<f64>, Option<f64>)> = conn
            .query_row(
                "SELECT pin, name, department, role, active, rule_type, required_minutes, hourly_rate, overtime_rate FROM employees WHERE id = ?1",
                params![id],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get::<_, String>(5).unwrap_or_else(|_| "single".to_string()),
                        row.get::<_, Option<i64>>(6).unwrap_or(None),
                        row.get::<_, Option<f64>>(7).unwrap_or(None),
                        row.get::<_, Option<f64>>(8).unwrap_or(None),
                    ))
                },
            )
            .optional()?;

        if old_pin != value.pin {
            let pin_taken: Option<i64> = conn
                .query_row(
                    "SELECT id FROM employees WHERE pin = ?1 AND id <> ?2",
                    params![value.pin, id],
                    |row| row.get(0),
                )
                .optional()?;
            if pin_taken.is_some() {
                return Err(AppError::conflict(format!(
                    "PIN {} already belongs to another employee.",
                    value.pin
                )));
            }
        }

        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE employees
             SET pin = ?1, name = ?2, department = ?3, role = ?4, active = ?5, updated_at = ?6,
                 rule_type = ?8, required_minutes = ?9, hourly_rate = ?10, overtime_rate = ?11
             WHERE id = ?7",
            params![
                value.pin,
                value.name,
                value.department,
                value.role,
                if value.active { 1 } else { 0 },
                now,
                id,
                value.rule_type,
                value.required_minutes,
                value.hourly_rate,
                value.overtime_rate
            ],
        )?;
        if old_pin != value.pin {
            // Attendance rows link to the employee by PIN.
            tx.execute(
                "UPDATE attendance_logs SET pin = ?1 WHERE pin = ?2",
                params![value.pin, old_pin],
            )?;
        }
        let details = match old_row {
            Some((o_pin, o_name, o_dept, o_role, o_active, o_rule, o_req, o_rate, o_ot)) => {
                let mut changes: Vec<String> = Vec::new();
                if o_pin != value.pin { changes.push(format!("pin {} -> {}", o_pin, value.pin)); }
                if o_name != value.name { changes.push(format!("name {} -> {}", o_name, value.name)); }
                if o_dept != value.department { changes.push(format!("department {} -> {}", o_dept, value.department)); }
                if o_role != value.role { changes.push(format!("role {} -> {}", o_role, value.role)); }
                if (o_active != 0) != value.active { changes.push(format!("active {} -> {}", o_active != 0, value.active)); }
                if o_rule != value.rule_type { changes.push(format!("rule {} -> {}", o_rule, value.rule_type)); }
                if o_req != value.required_minutes { changes.push(format!("duty {:?} -> {:?}", o_req, value.required_minutes)); }
                if o_rate != value.hourly_rate { changes.push(format!("rate {:?} -> {:?}", o_rate, value.hourly_rate)); }
                if o_ot != value.overtime_rate { changes.push(format!("overtime rate {:?} -> {:?}", o_ot, value.overtime_rate)); }
                if changes.is_empty() { "saved with no field changes".to_string() } else { changes.join("; ") }
            }
            None => "updated".to_string(),
        };
        db::log_action(&tx, "admin", "update_employee", "employee", &value.pin, &details);
        tx.commit()?;
        Ok(())
    })
    .await?;

    Ok(Json(json!({
        "ok": true,
        "message": format!("{} was updated.", display_name),
    })))
}

pub async fn delete_employee(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    let now = format_datetime(local_now());
    let result = with_db(&state, move |conn| {
        let pin: Option<String> = conn
            .query_row("SELECT pin FROM employees WHERE id = ?1", params![id], |row| {
                row.get(0)
            })
            .optional()?;
        let Some(pin) = pin else {
            return Err(AppError::not_found("This employee no longer exists."));
        };

        let log_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM attendance_logs WHERE pin = ?1",
            params![pin],
            |row| row.get(0),
        )?;

        if log_count > 0 {
            conn.execute(
                "UPDATE employees SET active = 0, updated_at = ?1 WHERE id = ?2",
                params![now, id],
            )?;
            db::log_action(conn, "admin", "deactivate_employee", "employee", &pin, "marked inactive (has attendance history)");
            Ok(json!({
                "ok": true,
                "deleted": false,
                "deactivated": true,
                "message": "This employee has attendance history, so the record was kept and marked inactive.",
            }))
        } else {
            conn.execute("DELETE FROM employees WHERE id = ?1", params![id])?;
            db::log_action(conn, "admin", "delete_employee", "employee", &pin, "removed employee with no attendance history");
            Ok(json!({
                "ok": true,
                "deleted": true,
                "deactivated": false,
                "message": "Employee removed.",
            }))
        }
    })
    .await?;

    Ok(Json(result))
}

// ---------------------------------------------------------------------------
// Attendance
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AttendanceQuery {
    pub from: Option<String>,
    pub to: Option<String>,
    pub pin: Option<String>,
    pub status: Option<String>,
    pub search: Option<String>,
}

fn status_matches(record: &DayRecord, filter: &str) -> bool {
    match filter {
        "" | "all" => true,
        "present" => record.status == "present",
        "late" => record.is_late,
        "early" => record.is_early_leave,
        "absent" => record.status == "absent",
        "incomplete" => record.is_incomplete,
        "pending" => record.status == "pending",
        other => record.status == other,
    }
}

pub async fn list_attendance(
    State(state): State<AppState>,
    Query(query): Query<AttendanceQuery>,
) -> AppResult<Json<Value>> {
    Ok(Json(attendance_payload(&state, &query, 31).await?))
}

async fn attendance_payload(state: &AppState, query: &AttendanceQuery, max_days: i64) -> AppResult<Value> {
    let today = local_now().date();
    let from_raw = query.from.clone().unwrap_or_default();
    let to_raw = query.to.clone().unwrap_or_default();
    let from = if from_raw.trim().is_empty() {
        today
    } else {
        parse_date(&from_raw).ok_or_else(|| AppError::bad_request("The start date is not valid."))?
    };
    let to = if to_raw.trim().is_empty() {
        today
    } else {
        parse_date(&to_raw).ok_or_else(|| AppError::bad_request("The end date is not valid."))?
    };
    if from > to {
        return Err(AppError::bad_request("The start date must be before the end date."));
    }
    if (to - from).num_days() + 1 > max_days {
        let message = if max_days <= 31 {
            "Choose a date range of 31 days or less. Use Reports for longer periods."
        } else {
            "Choose a date range of one year or less."
        };
        return Err(AppError::bad_request(message));
    }

    let query = AttendanceQuery {
        from: query.from.clone(),
        to: query.to.clone(),
        pin: query.pin.clone(),
        status: query.status.clone(),
        search: query.search.clone(),
    };
    let pin_filter = query
        .pin
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty());
    let status_filter = query
        .status
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "all".to_string());
    let search = query
        .search
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty());

    with_db(state, move |conn| {
        let now = local_now();
        let settings = db::load_settings(conn);
        let all_employees = load_employees(conn)?;
        let employees: Vec<EmployeeLite> = all_employees
            .into_iter()
            .filter(|e| match &pin_filter {
                Some(pin) => &e.pin == pin,
                None => e.active,
            })
            .collect();

        let all_records = compute_day_records(conn, &employees, from, to, now, &settings)?;
        let today = format_date(now.date());
        let mut records: Vec<DayRecord> = Vec::new();
        for record in all_records {
            if record.date > today {
                continue;
            }
            if !record.is_workday && record.punches.is_empty() {
                continue;
            }
            if !status_matches(&record, &status_filter) {
                continue;
            }
            if let Some(needle) = &search {
                let haystack = format!(
                    "{} {} {} {}",
                    record.name, record.department, record.pin, record.role
                )
                .to_lowercase();
                if !haystack.contains(needle) {
                    continue;
                }
            }
            records.push(record);
        }

        records.sort_by(|a, b| {
            b.date
                .cmp(&a.date)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                .then_with(|| a.pin.cmp(&b.pin))
        });

        let mut present_days = 0i64;
        let mut late_days = 0i64;
        let mut early_leave_days = 0i64;
        let mut absent_days = 0i64;
        let mut incomplete_days = 0i64;
        let mut worked_minutes = 0i64;
        let mut overtime_minutes = 0i64;
        for record in &records {
            if status_is_attended(&record.status) {
                present_days += 1;
            }
            if record.is_late {
                late_days += 1;
            }
            if record.is_early_leave {
                early_leave_days += 1;
            }
            if record.status == "absent" {
                absent_days += 1;
            }
            if record.is_incomplete {
                incomplete_days += 1;
            }
            worked_minutes += record.worked_minutes;
            overtime_minutes += record.overtime_minutes;
        }

        Ok(json!({
            "from": format_date(from),
            "to": format_date(to),
            "records": records,
            "totals": {
                "records": records.len(),
                "presentDays": present_days,
                "lateDays": late_days,
                "earlyLeaveDays": early_leave_days,
                "absentDays": absent_days,
                "incompleteDays": incomplete_days,
                "workedMinutes": worked_minutes,
                "overtimeMinutes": overtime_minutes,
            },
        }))
    })
    .await
}

fn parse_manual_datetime(value: &str) -> Option<NaiveDateTime> {
    let value = value.trim();
    if let Ok(dt) = NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S") {
        return Some(dt);
    }
    if let Ok(dt) = NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M") {
        return Some(dt);
    }
    if let Ok(dt) = NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S") {
        return Some(dt);
    }
    if let Ok(dt) = NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M") {
        return Some(dt);
    }
    None
}

pub async fn add_manual_punch(
    State(state): State<AppState>,
    Json(input): Json<ManualPunchInput>,
) -> AppResult<Json<Value>> {
    let pin = input.pin.trim().to_string();
    if pin.is_empty() {
        return Err(AppError::bad_request("Choose an employee for this punch."));
    }
    let dt = parse_manual_datetime(&input.punch_time)
        .ok_or_else(|| AppError::bad_request("Enter a valid date and time for the punch."))?;
    let now = local_now();
    if dt > now + Duration::minutes(1) {
        return Err(AppError::bad_request("A manual punch cannot be in the future."));
    }
    let note = input.note.trim().to_string();
    if note.chars().count() > 200 {
        return Err(AppError::bad_request("The note must be 200 characters or fewer."));
    }
    let punch_time = format_datetime(dt);
    let created_at = format_datetime(now);

    let (id, name) = with_db(&state, move |conn| {
        let employee: Option<(String, i64)> = conn
            .query_row(
                "SELECT name, active FROM employees WHERE pin = ?1",
                params![pin],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((name, active)) = employee else {
            return Err(AppError::bad_request(
                "No employee uses this PIN. Add the employee first.",
            ));
        };
        if active == 0 {
            return Err(AppError::bad_request(
                "This employee is inactive. Set them active before adding a punch.",
            ));
        }

        let duplicate: Option<i64> = conn
            .query_row(
                "SELECT id FROM attendance_logs WHERE pin = ?1 AND punch_time = ?2 LIMIT 1",
                params![pin, punch_time],
                |row| row.get(0),
            )
            .optional()?;
        if duplicate.is_some() {
            return Err(AppError::conflict(
                "A punch already exists for this employee at that exact time.",
            ));
        }

        conn.execute(
            "INSERT INTO attendance_logs(pin, punch_time, source, verify_mode, note, created_at)
             VALUES (?1, ?2, 'manual', 'Manual', ?3, ?4)",
            params![pin, punch_time, note, created_at],
        )?;
        let new_id = conn.last_insert_rowid();
        db::log_action(
            conn,
            "admin",
            "add_punch",
            "attendance",
            &new_id.to_string(),
            &format!("manual punch for {name} (PIN {pin}) at {punch_time}; note: {note}"),
        );
        Ok((new_id, name))
    })
    .await?;

    Ok(Json(json!({
        "ok": true,
        "id": id,
        "message": format!("Manual punch added for {name}."),
    })))
}

pub async fn delete_attendance(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    with_db(&state, move |conn| {
        let info: Option<(String, String, String)> = conn
            .query_row(
                "SELECT pin, punch_time, source FROM attendance_logs WHERE id = ?1",
                params![id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        let Some((pin, punch_time, source)) = info else {
            return Err(AppError::not_found("This punch no longer exists."));
        };
        conn.execute("DELETE FROM attendance_logs WHERE id = ?1", params![id])?;
        db::log_action(
            conn,
            "admin",
            "delete_punch",
            "attendance",
            &id.to_string(),
            &format!("deleted {source} punch for PIN {pin} at {punch_time}"),
        );
        Ok(())
    })
    .await?;

    Ok(Json(json!({
        "ok": true,
        "message": "Punch removed and saved to the log.",
    })))
}

pub async fn update_attendance(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<PunchEditInput>,
) -> AppResult<Json<Value>> {
    let dt = parse_manual_datetime(&input.punch_time)
        .ok_or_else(|| AppError::bad_request("Enter a valid date and time for the punch."))?;
    let now = local_now();
    if dt > now + Duration::minutes(1) {
        return Err(AppError::bad_request("A punch cannot be in the future."));
    }
    let note = input.note.trim().to_string();
    if note.chars().count() > 200 {
        return Err(AppError::bad_request("The note must be 200 characters or fewer."));
    }
    let new_time = format_datetime(dt);
    let now_str = format_datetime(now);

    with_db(&state, move |conn| {
        let old: Option<(String, String, String, String)> = conn
            .query_row(
                "SELECT pin, punch_time, source, note FROM attendance_logs WHERE id = ?1",
                params![id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?;
        let Some((pin, old_time, source, old_note)) = old else {
            return Err(AppError::not_found("This punch no longer exists."));
        };
        if old_time != new_time {
            let duplicate: Option<i64> = conn
                .query_row(
                    "SELECT id FROM attendance_logs WHERE pin = ?1 AND punch_time = ?2 AND id <> ?3 LIMIT 1",
                    params![pin, new_time, id],
                    |row| row.get(0),
                )
                .optional()?;
            if duplicate.is_some() {
                return Err(AppError::conflict(
                    "Another punch for this employee already uses that exact time.",
                ));
            }
        }
        conn.execute(
            "UPDATE attendance_logs SET punch_time = ?1, note = ?2 WHERE id = ?3",
            params![new_time, note, id],
        )?;
        db::log_action(
            conn,
            "admin",
            "edit_punch",
            "attendance",
            &id.to_string(),
            &format!(
                "PIN {pin} {source} punch: time {old_time} -> {new_time}; note \"{old_note}\" -> \"{note}\" (edited {now_str})"
            ),
        );
        Ok(())
    })
    .await?;

    Ok(Json(json!({
        "ok": true,
        "message": "Punch updated and saved to the log.",
    })))
}

// ---------------------------------------------------------------------------
// Reports
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ReportQuery {
    pub from: Option<String>,
    pub to: Option<String>,
    pub pin: Option<String>,
}

pub async fn report_summary(
    State(state): State<AppState>,
    Query(query): Query<ReportQuery>,
) -> AppResult<Json<Value>> {
    Ok(Json(report_payload(&state, &query).await?))
}

async fn report_payload(state: &AppState, query: &ReportQuery) -> AppResult<Value> {
    let now = local_now();
    let today = now.date();
    let month_start = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap_or(today);

    let from = match query.from.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
        Some(value) => parse_date(value)
            .ok_or_else(|| AppError::bad_request("The report start date is not valid."))?,
        None => month_start,
    };
    let to = match query.to.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
        Some(value) => parse_date(value)
            .ok_or_else(|| AppError::bad_request("The report end date is not valid."))?,
        None => today,
    };
    if from > to {
        return Err(AppError::bad_request("The start date must be before the end date."));
    }
    if (to - from).num_days() + 1 > 366 {
        return Err(AppError::bad_request("Choose a report period of one year or less."));
    }
    let pin_filter = query
        .pin
        .clone()
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty());

    with_db(state, move |conn| {
        let settings = db::load_settings(conn);
        let global_schedule = Schedule::from_settings(&settings);
        let all_employees = load_employees(conn)?;
        let employees: Vec<EmployeeLite> = all_employees
            .into_iter()
            .filter(|e| match &pin_filter {
                Some(pin) => &e.pin == pin,
                None => e.active,
            })
            .collect();

        let dates = range_dates(from, to);
        let workdays_elapsed = dates
            .iter()
            .filter(|date| **date <= today && global_schedule.is_workday(**date))
            .count();

        let all_records = compute_day_records(conn, &employees, from, to, now, &settings)?;
        let today = format_date(today);
        let mut rows: Vec<Value> = Vec::with_capacity(employees.len());
        let mut total_present = 0i64;
        let mut total_late = 0i64;
        let mut total_early = 0i64;
        let mut total_absent = 0i64;
        let mut total_incomplete = 0i64;
        let mut total_scheduled = 0i64;
        let mut total_worked = 0i64;
        let mut total_overtime = 0i64;

        for emp in &employees {
            let emp_records: Vec<&DayRecord> = all_records
                .iter()
                .filter(|r| r.employee_id == emp.id && r.date <= today)
                .collect();

            let mut present_days = 0i64;
            let mut late_days = 0i64;
            let mut early_leave_days = 0i64;
            let mut absent_days = 0i64;
            let mut incomplete_days = 0i64;
            let mut worked_minutes = 0i64;
            let mut overtime_minutes = 0i64;

            for record in emp_records {
                if status_is_attended(&record.status) {
                    present_days += 1;
                }
                if record.status == "absent" {
                    absent_days += 1;
                }
                if record.is_late {
                    late_days += 1;
                }
                if record.is_early_leave {
                    early_leave_days += 1;
                }
                if record.is_incomplete {
                    incomplete_days += 1;
                }
                worked_minutes += record.worked_minutes;
                overtime_minutes += record.overtime_minutes;
            }

            let scheduled_days = present_days + absent_days;
            let attendance_rate = if scheduled_days > 0 {
                round1(present_days as f64 / scheduled_days as f64 * 100.0)
            } else {
                0.0
            };
            let avg_minutes = if present_days > 0 {
                worked_minutes / present_days
            } else {
                0
            };

            total_present += present_days;
            total_late += late_days;
            total_early += early_leave_days;
            total_absent += absent_days;
            total_incomplete += incomplete_days;
            total_scheduled += scheduled_days;
            total_worked += worked_minutes;
            total_overtime += overtime_minutes;

            rows.push(json!({
                "employeeId": emp.id,
                "pin": emp.pin,
                "name": emp.name,
                "department": emp.department,
                "role": emp.role,
                "active": emp.active,
                "presentDays": present_days,
                "lateDays": late_days,
                "earlyLeaveDays": early_leave_days,
                "absentDays": absent_days,
                "incompleteDays": incomplete_days,
                "scheduledDays": scheduled_days,
                "workedMinutes": worked_minutes,
                "overtimeMinutes": overtime_minutes,
                "avgMinutes": avg_minutes,
                "attendanceRate": attendance_rate,
            }));
        }

        let overall_rate = if total_scheduled > 0 {
            round1(total_present as f64 / total_scheduled as f64 * 100.0)
        } else {
            0.0
        };
        let overall_avg = if total_present > 0 {
            total_worked / total_present
        } else {
            0
        };

        Ok(json!({
            "from": format_date(from),
            "to": format_date(to),
            "workdays": workdays_elapsed,
            "rows": rows,
            "totals": {
                "employees": employees.len(),
                "presentDays": total_present,
                "lateDays": total_late,
                "earlyLeaveDays": total_early,
                "absentDays": total_absent,
                "incompleteDays": total_incomplete,
                "scheduledDays": total_scheduled,
                "workedMinutes": total_worked,
                "overtimeMinutes": total_overtime,
                "avgMinutes": overall_avg,
                "attendanceRate": overall_rate,
            },
        }))
    })
    .await
}

// ---------------------------------------------------------------------------
// Username/password login and session permissions
// ---------------------------------------------------------------------------

const SESSION_COOKIE: &str = "tempo_session";
const SESSION_HOURS: i64 = 12;

#[derive(Clone, Debug)]
pub struct AuthUser {
    pub id: i64,
    pub username: String,
    pub role: String,
}

impl AuthUser {
    fn is_master(&self) -> bool {
        self.role == "super_admin"
    }

    fn can_read(&self) -> bool {
        matches!(self.role.as_str(), "super_admin" | "read_only" | "read_write")
    }

    fn can_write(&self) -> bool {
        matches!(self.role.as_str(), "super_admin" | "write_only" | "read_write")
    }
}

fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    for value in headers.get_all(header::COOKIE) {
        let Ok(text) = value.to_str() else { continue };
        for part in text.split(';') {
            let part = part.trim();
            if let Some((key, val)) = part.split_once('=') {
                if key.trim() == name {
                    let val = val.trim();
                    if !val.is_empty() {
                        return Some(val.to_string());
                    }
                }
            }
        }
    }
    None
}

fn session_cookie(token: &str, max_age: i64) -> String {
    format!(
        "{SESSION_COOKIE}={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age={max_age}"
    )
}

fn attach_cookie(mut response: Response, cookie: &str) -> Response {
    if let Ok(value) = HeaderValue::from_str(cookie) {
        response.headers_mut().insert(header::SET_COOKIE, value);
    }
    response
}

fn session_user(conn: &Connection, token: &str) -> rusqlite::Result<Option<AuthUser>> {
    let now = format_datetime(local_now());
    let _ = conn.execute("DELETE FROM sessions WHERE expires_at <= ?1", params![&now]);
    conn.query_row(
        "SELECT u.id, u.username, u.role
         FROM sessions s
         JOIN admin_users u ON u.id = s.admin_user_id
         WHERE s.token = ?1 AND s.expires_at > ?2 AND u.active = 1",
        params![token, &now],
        |row| {
            Ok(AuthUser {
                id: row.get(0)?,
                username: row.get(1)?,
                role: row.get(2)?,
            })
        },
    )
    .optional()
}

/// Middleware that protects data routes and enforces read/write permissions.
pub async fn require_auth(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Result<Response, AppError> {
    let token = cookie_value(request.headers(), SESSION_COOKIE).ok_or_else(|| {
        AppError::new(StatusCode::UNAUTHORIZED, "Admin login required.")
    })?;
    let user = with_db(&state, move |conn| Ok(session_user(conn, &token)?)).await?
        .ok_or_else(|| {
            AppError::new(StatusCode::UNAUTHORIZED, "Your session ended. Log in again.")
        })?;
    let raw_path = request.uri().path().to_string();
    let path = raw_path.strip_prefix("/api").unwrap_or(&raw_path);
    let method = request.method().clone();
    if path.starts_with("/admin-users") {
        if !user.is_master() {
            return Err(AppError::new(
                StatusCode::FORBIDDEN,
                "Only the master admin can manage admin users.",
            ));
        }
    } else if path != "/auth/change-password" {
        let needs_write = !matches!(method, Method::GET | Method::HEAD | Method::OPTIONS);
        if needs_write && !user.can_write() {
            return Err(AppError::new(
                StatusCode::FORBIDDEN,
                "This account does not have write permission.",
            ));
        }
        if !needs_write && !user.can_read() {
            return Err(AppError::new(
                StatusCode::FORBIDDEN,
                "This account does not have read permission.",
            ));
        }
    }
    request.extensions_mut().insert(user);
    Ok(next.run(request).await)
}

pub async fn auth_status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<Json<Value>> {
    let token = cookie_value(&headers, SESSION_COOKIE);
    let (configured, user) = with_db(&state, move |conn| {
        let configured = db::has_admin_users(conn).unwrap_or(false);
        let user = match token {
            Some(token) => session_user(conn, &token)?,
            None => None,
        };
        Ok((configured, user))
    })
    .await?;
    let authenticated = user.is_some();
    let user_json = user.map(|u| {
        json!({
            "id": u.id,
            "username": u.username,
            "role": u.role,
            "canRead": u.can_read(),
            "canWrite": u.can_write(),
            "isMaster": u.is_master(),
        })
    });
    Ok(Json(json!({
        "setupRequired": !configured,
        "authenticated": configured && authenticated,
        "user": if authenticated { user_json } else { None },
    })))
}

pub async fn auth_setup(
    State(state): State<AppState>,
    Json(input): Json<LoginInput>,
) -> AppResult<Response> {
    let username = validate_username(&input.username).map_err(AppError::bad_request)?;
    let password = input.password;
    if password.chars().count() < 8 {
        return Err(AppError::bad_request(
            "Use an admin password with at least 8 characters.",
        ));
    }
    if password.chars().count() > 200 {
        return Err(AppError::bad_request("The admin password is too long."));
    }
    let hash = auth::hash_password(&password);
    let token = auth::random_token();
    let token_for_db = token.clone();
    let now = local_now();
    let now_str = format_datetime(now);
    let expires = format_datetime(now + Duration::hours(SESSION_HOURS));
    with_db(&state, move |conn| {
        if db::has_admin_users(conn).unwrap_or(false) {
            return Err(AppError::conflict(
                "Admin login is already set up. Log in with your username and password.",
            ));
        }
        let id = db::create_admin_user(conn, &username, &hash, "super_admin", &now_str)?;
        conn.execute(
            "INSERT INTO sessions(token, admin_user_id, created_at, expires_at) VALUES (?1, ?2, ?3, ?4)",
            params![token_for_db, id, &now_str, &expires],
        )?;
        db::log_action(
            conn,
            &username,
            "setup_admin",
            "auth",
            &username,
            "Created master admin account",
        );
        Ok(())
    })
    .await?;
    let response = Json(json!({
        "ok": true,
        "message": "Master admin account created.",
    }))
    .into_response();
    Ok(attach_cookie(
        response,
        &session_cookie(&token, SESSION_HOURS * 3600),
    ))
}

pub async fn auth_login(
    State(state): State<AppState>,
    Json(input): Json<LoginInput>,
) -> AppResult<Response> {
    let username = input.username.trim().to_string();
    let password = input.password;
    if username.is_empty() || password.is_empty() {
        return Err(AppError::bad_request("Enter your username and password."));
    }
    let token = auth::random_token();
    let token_for_db = token.clone();
    let now = local_now();
    let now_str = format_datetime(now);
    let expires = format_datetime(now + Duration::hours(SESSION_HOURS));
    with_db(&state, move |conn| {
        let admin = db::get_admin_user_by_username(conn, &username)
            .ok()
            .flatten()
            .ok_or_else(|| {
                let _ = db::log_action(conn, &username, "login_failed", "auth", &username, "unknown username");
                AppError::new(StatusCode::UNAUTHORIZED, "Wrong username or password.")
            })?;
        if !auth::verify_password(&password, &admin.password_hash) {
            let _ = db::log_action(conn, &username, "login_failed", "auth", &username, "wrong password");
            return Err(AppError::new(
                StatusCode::UNAUTHORIZED,
                "Wrong username or password.",
            ));
        }
        if !admin.active {
            return Err(AppError::new(
                StatusCode::FORBIDDEN,
                "This account is disabled. Contact the master admin.",
            ));
        }
        conn.execute("DELETE FROM sessions WHERE expires_at <= ?1", params![&now_str])?;
        conn.execute(
            "INSERT INTO sessions(token, admin_user_id, created_at, expires_at) VALUES (?1, ?2, ?3, ?4)",
            params![token_for_db, admin.id, &now_str, &expires],
        )?;
        db::update_admin_user_last_login(conn, admin.id, &now_str)?;
        db::log_action(conn, &username, "login", "auth", &username, "logged in");
        Ok(())
    })
    .await?;
    let response = Json(json!({"ok": true, "message": "Logged in."})).into_response();
    Ok(attach_cookie(
        response,
        &session_cookie(&token, SESSION_HOURS * 3600),
    ))
}

pub async fn auth_logout(State(state): State<AppState>, headers: HeaderMap) -> AppResult<Response> {
    if let Some(token) = cookie_value(&headers, SESSION_COOKIE) {
        with_db(&state, move |conn| {
            conn.execute("DELETE FROM sessions WHERE token = ?1", params![token])?;
            Ok(())
        })
        .await?;
    }
    let response = Json(json!({"ok": true, "message": "Logged out."})).into_response();
    Ok(attach_cookie(response, &session_cookie("", 0)))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangePasswordInput {
    pub current_password: String,
    pub new_password: String,
}

pub async fn auth_change_password(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(input): Json<ChangePasswordInput>,
) -> AppResult<Json<Value>> {
    if input.new_password.chars().count() < 8 {
        return Err(AppError::bad_request(
            "Use a new password with at least 8 characters.",
        ));
    }
    if input.new_password.chars().count() > 200 {
        return Err(AppError::bad_request("The new password is too long."));
    }
    let new_hash = auth::hash_password(&input.new_password);
    let user_id = user.id;
    let username = user.username.clone();
    with_db(&state, move |conn| {
        let admin = db::get_admin_user(conn, user_id)?
            .ok_or_else(|| AppError::not_found("Admin user not found"))?;
        if !auth::verify_password(&input.current_password, &admin.password_hash) {
            return Err(AppError::new(
                StatusCode::UNAUTHORIZED,
                "Wrong current password.",
            ));
        }
        let now = format_datetime(local_now());
        db::update_admin_user_password(conn, user_id, &new_hash, &now)?;
        conn.execute("DELETE FROM sessions WHERE admin_user_id = ?1", params![user_id])?;
        db::log_action(
            conn,
            &username,
            "change_password",
            "auth",
            &username,
            "Changed own password",
        );
        Ok(())
    })
    .await?;
    Ok(Json(json!({
        "ok": true,
        "message": "Password changed. Log in again with the new password.",
    })))
}

// ---------------------------------------------------------------------------
// Admin Users Management
// ---------------------------------------------------------------------------

fn admin_user_row_to_model(row: db::AdminUserRow) -> AdminUser {
    AdminUser {
        id: row.id,
        username: row.username,
        role: row.role,
        active: row.active,
        created_at: row.created_at,
        updated_at: row.updated_at,
        last_login_at: row.last_login_at,
    }
}

pub async fn list_admin_users(State(state): State<AppState>) -> AppResult<Json<Vec<AdminUser>>> {
    let users = with_db(&state, |conn| Ok(db::list_admin_users(conn)?.into_iter().map(admin_user_row_to_model).collect::<Vec<_>>())).await?;
    Ok(Json(users))
}

pub async fn get_admin_user(State(state): State<AppState>, Path(id): Path<i64>) -> AppResult<Json<AdminUser>> {
    let user = with_db(&state, move |conn| Ok(db::get_admin_user(conn, id)?.map(admin_user_row_to_model))).await?
        .ok_or_else(|| AppError::not_found("Admin user not found"))?;
    Ok(Json(user))
}

pub async fn create_admin_user(
    State(state): State<AppState>,
    Json(input): Json<AdminUserInput>,
) -> AppResult<Json<AdminUser>> {
    let clean = input.validated().map_err(AppError::bad_request)?;
    let username = clean.username.clone();
    let role = clean.role.clone();
    let hash = auth::hash_password(&clean.password);
    let now = format_datetime(local_now());
    let id = with_db(&state, move |conn| {
        if db::get_admin_user_by_username(conn, &clean.username)?.is_some() {
            return Err(AppError::conflict("That username is already taken."));
        }
        Ok(db::create_admin_user(conn, &clean.username, &hash, &clean.role, &now)?)
    }).await?;
    let user = with_db(&state, move |conn| Ok(db::get_admin_user(conn, id)?.map(admin_user_row_to_model))).await?
        .ok_or_else(|| AppError::internal("Admin user created but not found", ""))?;
    with_db(&state, move |conn| {
        db::log_action(conn, "admin", "create_admin_user", "admin_user", &id.to_string(), &format!("Created sub-admin {} with permission {}", username, role));
        Ok(())
    }).await?;
    Ok(Json(user))
}

pub async fn update_admin_user(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<AdminUserUpdateInput>,
) -> AppResult<Json<AdminUser>> {
    let username = validate_username(&input.username).map_err(AppError::bad_request)?;
    let role = match input.role.as_str() {
        "read_only" | "write_only" | "read_write" | "super_admin" => input.role.clone(),
        _ => return Err(AppError::bad_request("Permission must be one of: read_only, write_only, read_write.")),
    };
    let now = format_datetime(local_now());
    let username_for_log = username.clone();
    let role_for_update = role.clone();
    let requested_active = input.active;
    with_db(&state, move |conn| {
        let target = db::get_admin_user(conn, id)?
            .ok_or_else(|| AppError::not_found("Admin user not found"))?;
        if target.role == "super_admin" && role_for_update != "super_admin" {
            return Err(AppError::bad_request("The master admin permission cannot be changed."));
        }
        if target.role != "super_admin" && role_for_update == "super_admin" {
            return Err(AppError::bad_request("Only the master admin can have master permission."));
        }
        if let Some(existing) = db::get_admin_user_by_username(conn, &username_for_log)? {
            if existing.id != id {
                return Err(AppError::conflict("That username is already taken."));
            }
        }
        let active = requested_active.unwrap_or(target.active);
        db::update_admin_user(conn, id, &username_for_log, &role_for_update, active, &now)?;
        db::log_action(conn, "admin", "update_admin_user", "admin_user", &id.to_string(), &format!("Updated admin user {}", username_for_log));
        Ok(())
    }).await?;
    let user = with_db(&state, move |conn| Ok(db::get_admin_user(conn, id)?.map(admin_user_row_to_model))).await?
        .ok_or_else(|| AppError::not_found("Admin user not found"))?;
    Ok(Json(user))
}

pub async fn deactivate_admin_user(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    let now = format_datetime(local_now());
    with_db(&state, move |conn| {
        let target = db::get_admin_user(conn, id)?
            .ok_or_else(|| AppError::not_found("Admin user not found"))?;
        if target.role == "super_admin" {
            return Err(AppError::bad_request("The master admin cannot be deactivated."));
        }
        conn.execute(
            "UPDATE admin_users SET active = 0, updated_at = ?1 WHERE id = ?2",
            params![now, id],
        )?;
        conn.execute("DELETE FROM sessions WHERE admin_user_id = ?1", params![id])?;
        db::log_action(conn, "admin", "deactivate_admin_user", "admin_user", &id.to_string(), "Deactivated admin user");
        Ok(())
    }).await?;
    Ok(Json(json!({"ok": true, "message": "Admin user deactivated"})))
}

pub async fn delete_admin_user(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    with_db(&state, move |conn| {
        let target = db::get_admin_user(conn, id)?
            .ok_or_else(|| AppError::not_found("Admin user not found"))?;
        if target.role == "super_admin" {
            return Err(AppError::bad_request("The master admin cannot be deleted."));
        }
        conn.execute("DELETE FROM sessions WHERE admin_user_id = ?1", params![id])?;
        db::delete_admin_user(conn, id)?;
        db::log_action(conn, "admin", "delete_admin_user", "admin_user", &id.to_string(), "Deleted admin user");
        Ok(())
    }).await?;
    Ok(Json(json!({"ok": true, "message": "Admin user deleted"})))
}

pub async fn admin_roles(State(_state): State<AppState>) -> AppResult<Json<Vec<AdminRole>>> {
    Ok(Json(crate::models::admin_roles()))
}

pub async fn change_admin_password(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<AdminPasswordChangeInput>,
) -> AppResult<Json<Value>> {
    if input.new_password.chars().count() < 8 {
        return Err(AppError::bad_request("New password must be at least 8 characters."));
    }
    if input.new_password.chars().count() > 200 {
        return Err(AppError::bad_request("New password is too long."));
    }
    let new_hash = auth::hash_password(&input.new_password);
    let now = format_datetime(local_now());
    with_db(&state, move |conn| {
        let target = db::get_admin_user(conn, id)?
            .ok_or_else(|| AppError::not_found("Admin user not found"))?;
        db::update_admin_user_password(conn, id, &new_hash, &now)?;
        conn.execute("DELETE FROM sessions WHERE admin_user_id = ?1", params![id])?;
        db::log_action(conn, "admin", "change_admin_password", "admin_user", &id.to_string(), &format!("Reset password for {}", target.username));
        Ok(())
    }).await?;
    Ok(Json(json!({
        "ok": true,
        "message": "Password updated.",
    })))
}

// ---------------------------------------------------------------------------
// Backups
// ---------------------------------------------------------------------------

fn backups_payload(state: &AppState) -> AppResult<Value> {
    let db_path = (*state.db_path).clone();
    let files: Vec<Value> = backup::list_backups(&db_path)
        .into_iter()
        .map(|(name, size, modified)| json!({"name": name, "size": size, "modifiedAt": modified}))
        .collect();
    let settings = {
        let conn = db::open(&db_path)?;
        db::load_settings(&conn)
    };
    Ok(json!({
        "enabled": settings.backup_enabled,
        "interval": settings.backup_interval,
        "keep": settings.backup_keep,
        "lastBackupAt": settings.last_backup_at,
        "lastBackupMessage": settings.last_backup_message,
        "files": files,
    }))
}

pub async fn list_backups(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let value = tokio::task::spawn_blocking(move || backups_payload(&state))
        .await
        .map_err(|err| AppError::internal("The backup list stopped unexpectedly.", err))??;
    Ok(Json(value))
}

async fn run_backup(state: &AppState, actor: &str) -> AppResult<String> {
    let db_path = (*state.db_path).clone();
    let path_for_job = db_path.clone();
    let (name, keep) = tokio::task::spawn_blocking(move || {
        let name = backup::create_backup(&path_for_job)
            .map_err(|err| AppError::internal("The backup could not be created.", err))?;
        let conn = db::open(&path_for_job)?;
        let keep = db::load_settings(&conn).backup_keep as usize;
        Ok::<_, AppError>((name, keep))
    })
    .await
    .map_err(|err| AppError::internal("The backup stopped unexpectedly.", err))??;

    let at = format_datetime(local_now());
    let message = format!("Backup {name} saved.");
    let name_for_db = name.clone();
    let message_for_db = message.clone();
    let at_for_db = at.clone();
    let actor_owned = actor.to_string();
    with_db(state, move |conn| {
        db::set_setting(conn, "last_backup_at", &at_for_db)?;
        db::set_setting(conn, "last_backup_message", &message_for_db)?;
        db::log_action(conn, &actor_owned, "backup", "database", &name_for_db, &message_for_db);
        Ok(())
    })
    .await?;
    backup::prune_backups(&db_path, keep);
    Ok(message)
}

pub async fn run_backup_now(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let message = run_backup(&state, "admin").await?;
    let payload = tokio::task::spawn_blocking(move || backups_payload(&state))
        .await
        .map_err(|err| AppError::internal("The backup list stopped unexpectedly.", err))??;
    Ok(Json(json!({"ok": true, "message": message, "backups": payload})))
}

#[derive(Debug, Deserialize)]
pub struct RestoreInput {
    pub name: String,
}

pub async fn restore_backup_now(
    State(state): State<AppState>,
    Json(input): Json<RestoreInput>,
) -> AppResult<Json<Value>> {
    let db_path = (*state.db_path).clone();
    let name = input.name.trim().to_string();
    let name_for_job = name.clone();
    tokio::task::spawn_blocking(move || backup::restore_backup(&db_path, &name_for_job))
        .await
        .map_err(|err| AppError::internal("The restore stopped unexpectedly.", err))?
        .map_err(AppError::bad_request)?;
    with_db(&state, move |conn| {
        db::log_action(conn, "admin", "restore_backup", "database", &name, "database restored from backup");
        Ok(())
    })
    .await?;
    Ok(Json(json!({
        "ok": true,
        "message": "Backup restored. Log in again if the page asks for your password.",
    })))
}

pub async fn download_backup(
    State(state): State<AppState>,
    Path(name): Path<String>,
) -> AppResult<Response> {
    let db_path = (*state.db_path).clone();
    let exists = backup::list_backups(&db_path).into_iter().any(|(n, _, _)| n == name);
    if !exists {
        return Err(AppError::not_found("This backup file does not exist."));
    }
    let path = backup::backups_dir(&db_path).join(&name);
    let bytes = tokio::fs::read(&path)
        .await
        .map_err(|err| AppError::internal("The backup file could not be read.", err))?;
    let response = Response::new(axum::body::Body::from(bytes));
    let mut response = response;
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    if let Ok(disposition) = HeaderValue::from_str(&format!("attachment; filename=\"{name}\"")) {
        response.headers_mut().insert(header::CONTENT_DISPOSITION, disposition);
    }
    Ok(response)
}

fn backup_due(settings: &Settings, now: NaiveDateTime) -> bool {
    if !settings.backup_enabled {
        return false;
    }
    let interval_secs = if settings.backup_interval == "hourly" { 3600 } else { 86_400 };
    match settings
        .last_backup_at
        .as_deref()
        .and_then(parse_local_datetime)
    {
        Some(last) => {
            let elapsed = (now - last).num_seconds();
            (elapsed < 0 && elapsed < -60) || elapsed >= interval_secs
        }
        None => true,
    }
}

/// Background tick. Called every minute to run hourly or daily backups.
pub async fn auto_backup_tick(state: AppState) {
    let due = with_db(&state, |conn| {
        Ok(backup_due(&db::load_settings(conn), local_now()))
    })
    .await
    .unwrap_or(false);
    if !due {
        return;
    }
    match run_backup(&state, "system").await {
        Ok(message) => tracing::info!("Auto backup: {message}"),
        Err(err) => {
            tracing::warn!("Auto backup failed: {}", err.message);
            let message = err.message.clone();
            let at = format_datetime(local_now());
            let _ = with_db(&state, move |conn| {
                db::set_setting(conn, "last_backup_at", &at)?;
                db::set_setting(conn, "last_backup_message", &format!("Backup failed: {message}"))?;
                Ok(())
            })
            .await;
        }
    }
}

// ---------------------------------------------------------------------------
// Audit log
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LogsQuery {
    pub limit: Option<i64>,
    pub offset: Option<i64>,
    pub search: Option<String>,
    pub action: Option<String>,
}

pub async fn list_audit_logs(
    State(state): State<AppState>,
    Query(query): Query<LogsQuery>,
) -> AppResult<Json<Value>> {
    let limit = query.limit.unwrap_or(100).clamp(1, 500);
    let offset = query.offset.unwrap_or(0).max(0);
    let search = query.search.unwrap_or_default().trim().to_lowercase();
    let action = query.action.unwrap_or_default().trim().to_lowercase();
    let payload = with_db(&state, move |conn| {
        let mut stmt = conn.prepare(
            "SELECT id, at, actor, action, entity, entity_id, details
             FROM audit_logs ORDER BY id DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
            ))
        })?;
        let mut all = Vec::new();
        for row in rows {
            let (id, at, actor, action_name, entity, entity_id, details) = row?;
            if !action.is_empty() && action_name.to_lowercase() != action {
                continue;
            }
            if !search.is_empty() {
                let hay = format!("{at} {actor} {action_name} {entity} {entity_id} {details}").to_lowercase();
                if !hay.contains(&search) {
                    continue;
                }
            }
            all.push(json!({
                "id": id,
                "at": at,
                "actor": actor,
                "action": action_name,
                "entity": entity,
                "entityId": entity_id,
                "details": details,
            }));
        }
        let total = all.len() as i64;
        let page: Vec<Value> = all
            .into_iter()
            .skip(offset as usize)
            .take(limit as usize)
            .collect();
        Ok(json!({"logs": page, "total": total, "limit": limit, "offset": offset}))
    })
    .await?;
    Ok(Json(payload))
}

// ---------------------------------------------------------------------------
// Monthly payroll
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PayrollQuery {
    pub month: Option<String>,
    pub pin: Option<String>,
    pub format: Option<String>,
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn parse_month(value: &str) -> AppResult<(NaiveDate, NaiveDate, String)> {
    let today = local_now().date();
    let month = if value.trim().is_empty() {
        format!("{:04}-{:02}", today.year(), today.month())
    } else {
        value.trim().to_string()
    };
    let (year_raw, month_raw) = month
        .split_once('-')
        .ok_or_else(|| AppError::bad_request("Choose a month in the YYYY-MM format."))?;
    let year: i32 = year_raw
        .parse()
        .map_err(|_| AppError::bad_request("Choose a month in the YYYY-MM format."))?;
    let month_num: u32 = month_raw
        .parse()
        .map_err(|_| AppError::bad_request("Choose a month in the YYYY-MM format."))?;
    if !(2000..=2100).contains(&year) || !(1..=12).contains(&month_num) {
        return Err(AppError::bad_request("Choose a month in the YYYY-MM format."));
    }
    let first = NaiveDate::from_ymd_opt(year, month_num, 1)
        .ok_or_else(|| AppError::bad_request("Choose a month in the YYYY-MM format."))?;
    let next = if month_num == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, month_num + 1, 1)
    }
    .unwrap();
    let last = next - Duration::days(1);
    Ok((first, last, format!("{year:04}-{month_num:02}")))
}

async fn payroll_payload(state: &AppState, month_input: &str, pin_filter: &Option<String>) -> AppResult<Value> {
    let month_value = month_input.to_string();
    let pin_value = pin_filter.clone();
    with_db(state, move |conn| {
        let now = local_now();
        let today = now.date();
        let (from, to, month) = parse_month(&month_value)?;
        let settings = db::load_settings(conn);
        let all_employees = load_employees(conn)?;
        let employees: Vec<EmployeeLite> = all_employees
            .into_iter()
            .filter(|e| match &pin_value {
                Some(pin) => &e.pin == pin,
                None => e.active,
            })
            .filter(|e| !e.pin.is_empty())
            .collect();

        let dates = range_dates(from, to);
        let today_str = format_date(today);
        let all_records = compute_day_records(conn, &employees, from, to, now, &settings)?;
        let mut rows: Vec<Value> = Vec::with_capacity(employees.len());
        let mut total_worked = 0i64;
        let mut total_regular = 0i64;
        let mut total_overtime = 0i64;
        let mut total_pay = 0.0f64;

        for emp in &employees {
            let emp_records: Vec<&DayRecord> = all_records
                .iter()
                .filter(|r| r.employee_id == emp.id && r.date <= today_str)
                .collect();

            let mut present_days = 0i64;
            let mut late_days = 0i64;
            let mut absent_days = 0i64;
            let mut worked = 0i64;
            let mut overtime = 0i64;
            for record in emp_records {
                if status_is_attended(&record.status) {
                    present_days += 1;
                }
                if record.status == "absent" {
                    absent_days += 1;
                }
                if record.is_late {
                    late_days += 1;
                }
                worked += record.worked_minutes;
                overtime += record.overtime_minutes;
            }
            let regular = (worked - overtime).max(0);
            let hourly_rate = emp.hourly_rate.unwrap_or(settings.hourly_rate);
            let overtime_rate = emp.overtime_rate.unwrap_or(settings.overtime_rate);
            let regular_pay = round2(regular as f64 / 60.0 * hourly_rate);
            let overtime_pay = round2(overtime as f64 / 60.0 * overtime_rate);
            let total = round2(regular_pay + overtime_pay);
            total_worked += worked;
            total_regular += regular;
            total_overtime += overtime;
            total_pay += total;
            rows.push(json!({
                "employeeId": emp.id,
                "pin": emp.pin,
                "name": emp.name,
                "department": emp.department,
                "ruleType": emp.rule_type,
                "presentDays": present_days,
                "lateDays": late_days,
                "absentDays": absent_days,
                "workedMinutes": worked,
                "regularMinutes": regular,
                "overtimeMinutes": overtime,
                "hourlyRate": round2(hourly_rate),
                "overtimeRate": round2(overtime_rate),
                "regularPay": regular_pay,
                "overtimePay": overtime_pay,
                "totalPay": total,
            }));
        }

        Ok(json!({
            "month": month,
            "from": format_date(from),
            "to": format_date(to),
            "currency": settings.currency,
            "rows": rows,
            "totals": {
                "employees": employees.len(),
                "workedMinutes": total_worked,
                "regularMinutes": total_regular,
                "overtimeMinutes": total_overtime,
                "totalPay": round2(total_pay),
            },
        }))
    })
    .await
}

pub async fn payroll(
    State(state): State<AppState>,
    Query(query): Query<PayrollQuery>,
) -> AppResult<Json<Value>> {
    let month = query.month.unwrap_or_default();
    let pin = query.pin.map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
    Ok(Json(payroll_payload(&state, &month, &pin).await?))
}

// ---------------------------------------------------------------------------
// Exports: CSV, Excel sheet and PDF
// ---------------------------------------------------------------------------

fn hours(minutes: i64) -> String {
    format!("{:.2}", minutes as f64 / 60.0)
}

fn export_response(
    format: &str,
    base_name: &str,
    sheet_name: &str,
    title: &str,
    subtitle: &str,
    headers: Vec<String>,
    rows: Vec<Vec<String>>,
) -> AppResult<Response> {
    let fmt = format.trim().to_lowercase();
    let (bytes, mime, ext): (Vec<u8>, &str, &str) = match fmt.as_str() {
        "csv" => (
            export::csv_bytes(&headers, &rows),
            "text/csv; charset=utf-8",
            "csv",
        ),
        "xlsx" | "excel" | "sheet" => (
            export::xlsx_bytes(sheet_name, &headers, &rows),
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            "xlsx",
        ),
        "pdf" => (
            export::pdf_bytes(title, subtitle, &headers, &rows),
            "application/pdf",
            "pdf",
        ),
        _ => {
            return Err(AppError::bad_request(
                "Choose CSV, Excel sheet (xlsx) or PDF for the export.",
            ))
        }
    };
    let mut response = Response::new(axum::body::Body::from(bytes));
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    if let Ok(disposition) = HeaderValue::from_str(&format!(
        "attachment; filename=\"{}.{}\"",
        base_name, ext
    )) {
        response
            .headers_mut()
            .insert(header::CONTENT_DISPOSITION, disposition);
    }
    Ok(response)
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExportQuery {
    pub format: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub pin: Option<String>,
    pub status: Option<String>,
    pub search: Option<String>,
    pub month: Option<String>,
}

fn text_of(value: &Value, key: &str) -> String {
    match value.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

fn json_rows(list: &[Value], keys: &[&str]) -> Vec<Vec<String>> {
    list.iter()
        .map(|item| keys.iter().map(|k| text_of(item, k)).collect())
        .collect()
}

pub async fn export_attendance(
    State(state): State<AppState>,
    Query(query): Query<ExportQuery>,
) -> AppResult<Response> {
    let format = query.format.unwrap_or_else(|| "csv".to_string());
    let attendance_query = AttendanceQuery {
        from: query.from,
        to: query.to,
        pin: query.pin,
        status: query.status,
        search: query.search,
    };
    let payload = attendance_payload(&state, &attendance_query, 366).await?;
    let records = payload["records"].as_array().cloned().unwrap_or_default();
    let headers = vec![
        "Date", "Employee", "PIN", "Department", "Rule", "Check in", "Check out",
        "Sessions", "Worked hours", "Overtime hours", "Status", "Late", "Early leave",
        "Incomplete", "Punch times",
    ]
    .into_iter()
    .map(String::from)
    .collect::<Vec<_>>();
    let mut rows = Vec::with_capacity(records.len());
    for record in &records {
        let sessions = record["sessions"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|s| {
                        let start = text_of(s, "start");
                        let end = text_of(s, "end");
                        if end.is_empty() {
                            format!("{start} (open)")
                        } else {
                            format!("{start}-{end}")
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" | ")
            })
            .unwrap_or_default();
        let punches = record["punches"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|p| {
                        let time = text_of(p, "time");
                        let source = text_of(p, "source");
                        if source == "manual" { format!("{time} manual") } else { time }
                    })
                    .collect::<Vec<_>>()
                    .join(" | ")
            })
            .unwrap_or_default();
        let worked = record["workedMinutes"].as_i64().unwrap_or(0);
        let overtime = record["overtimeMinutes"].as_i64().unwrap_or(0);
        let status = text_of(record, "status");
        let status_label = match status.as_str() {
            "present" => "Present",
            "late" => "Late",
            "early" => "Early leave",
            "absent" => "Absent",
            "pending" => "Not yet in",
            "incomplete" => "Incomplete",
            "off" => "Rest day",
            other => other,
        };
        rows.push(vec![
            text_of(record, "date"),
            text_of(record, "name"),
            text_of(record, "pin"),
            text_of(record, "department"),
            text_of(record, "ruleType"),
            text_of(record, "checkIn"),
            text_of(record, "checkOut"),
            sessions,
            hours(worked),
            hours(overtime),
            status_label.to_string(),
            if record["isLate"].as_bool().unwrap_or(false) { "Yes" } else { "No" }.to_string(),
            if record["isEarlyLeave"].as_bool().unwrap_or(false) { "Yes" } else { "No" }.to_string(),
            if record["isIncomplete"].as_bool().unwrap_or(false) { "Yes" } else { "No" }.to_string(),
            punches,
        ]);
    }
    let from = text_of(&payload, "from");
    let to = text_of(&payload, "to");
    let subtitle = format!("Period {from} to {to} - {} records", rows.len());
    export_response(
        &format,
        &format!("tempo-attendance_{from}_to_{to}"),
        "Attendance",
        "Tempo Attendance Report",
        &subtitle,
        headers,
        rows,
    )
}

pub async fn export_report(
    State(state): State<AppState>,
    Query(query): Query<ExportQuery>,
) -> AppResult<Response> {
    let format = query.format.unwrap_or_else(|| "csv".to_string());
    let report_query = ReportQuery {
        from: query.from,
        to: query.to,
        pin: query.pin,
    };
    let payload = report_payload(&state, &report_query).await?;
    let list = payload["rows"].as_array().cloned().unwrap_or_default();
    let headers = vec![
        "Employee", "PIN", "Department", "Role", "Present days", "Late days",
        "Early leave days", "Absent days", "Incomplete days", "Scheduled days",
        "Worked hours", "Overtime hours", "Average hours per day", "Attendance rate (%)",
    ]
    .into_iter()
    .map(String::from)
    .collect::<Vec<_>>();
    let mut rows = Vec::with_capacity(list.len());
    for row in &list {
        rows.push(vec![
            text_of(row, "name"),
            text_of(row, "pin"),
            text_of(row, "department"),
            text_of(row, "role"),
            text_of(row, "presentDays"),
            text_of(row, "lateDays"),
            text_of(row, "earlyLeaveDays"),
            text_of(row, "absentDays"),
            text_of(row, "incompleteDays"),
            text_of(row, "scheduledDays"),
            hours(row["workedMinutes"].as_i64().unwrap_or(0)),
            hours(row["overtimeMinutes"].as_i64().unwrap_or(0)),
            hours(row["avgMinutes"].as_i64().unwrap_or(0)),
            format!("{:.1}", row["attendanceRate"].as_f64().unwrap_or(0.0)),
        ]);
    }
    let from = text_of(&payload, "from");
    let to = text_of(&payload, "to");
    let subtitle = format!("Period {from} to {to} - {} employees", rows.len());
    export_response(
        &format,
        &format!("tempo-report_{from}_to_{to}"),
        "Summary",
        "Tempo Attendance Summary",
        &subtitle,
        headers,
        rows,
    )
}

pub async fn export_payroll(
    State(state): State<AppState>,
    Query(query): Query<ExportQuery>,
) -> AppResult<Response> {
    let format = query.format.unwrap_or_else(|| "csv".to_string());
    let month = query.month.unwrap_or_default();
    let pin = query.pin.map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
    let payload = payroll_payload(&state, &month, &pin).await?;
    let list = payload["rows"].as_array().cloned().unwrap_or_default();
    let currency = text_of(&payload, "currency");
    let headers = vec![
        "Employee", "PIN", "Department", "Rule", "Present days", "Late days",
        "Absent days", "Worked hours", "Regular hours", "Overtime hours", "Hourly rate",
        "Overtime rate", "Regular pay", "Overtime pay", "Total pay", "Currency",
    ]
    .into_iter()
    .map(String::from)
    .collect::<Vec<_>>();
    let mut rows = Vec::with_capacity(list.len());
    for row in &list {
        rows.push(vec![
            text_of(row, "name"),
            text_of(row, "pin"),
            text_of(row, "department"),
            text_of(row, "ruleType"),
            text_of(row, "presentDays"),
            text_of(row, "lateDays"),
            text_of(row, "absentDays"),
            hours(row["workedMinutes"].as_i64().unwrap_or(0)),
            hours(row["regularMinutes"].as_i64().unwrap_or(0)),
            hours(row["overtimeMinutes"].as_i64().unwrap_or(0)),
            format!("{:.2}", row["hourlyRate"].as_f64().unwrap_or(0.0)),
            format!("{:.2}", row["overtimeRate"].as_f64().unwrap_or(0.0)),
            format!("{:.2}", row["regularPay"].as_f64().unwrap_or(0.0)),
            format!("{:.2}", row["overtimePay"].as_f64().unwrap_or(0.0)),
            format!("{:.2}", row["totalPay"].as_f64().unwrap_or(0.0)),
            currency.clone(),
        ]);
    }
    let month_label = text_of(&payload, "month");
    let from = text_of(&payload, "from");
    let to = text_of(&payload, "to");
    let subtitle = format!("Month {month_label} ({from} to {to}) - {} employees", rows.len());
    export_response(
        &format,
        &format!("tempo-payroll_{month_label}"),
        "Payroll",
        "Tempo Monthly Payroll",
        &subtitle,
        headers,
        rows,
    )
}

pub async fn api_not_found() -> AppError {
    AppError::not_found("This API route does not exist.")
}

/// True when the web interface is built into this program.
pub fn has_embedded_ui() -> bool {
    embedded_assets::embedded_file("index.html").is_some()
}

fn asset_response(relative: &str, bytes: Vec<u8>) -> Response {
    let mime = mime_guess::from_path(relative).first_or_octet_stream();
    let cache = if relative.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    (
        [
            (header::CONTENT_TYPE, mime.as_ref().to_string()),
            (header::CACHE_CONTROL, cache.to_string()),
        ],
        bytes,
    )
        .into_response()
}

/// Serve the built interface. Files in the static folder win, so a local build
/// can be changed without a new exe. Otherwise the program uses the interface
/// built into it. Unknown page paths get index.html with a 200 status, so
/// refreshing a page such as /attendance works. API routes are handled above.
pub async fn spa_fallback(State(state): State<AppState>, method: Method, uri: Uri) -> Response {
    if method != Method::GET && method != Method::HEAD {
        return (StatusCode::METHOD_NOT_ALLOWED, "Method not allowed").into_response();
    }

    let relative = uri.path().trim_start_matches('/');
    let safe = !relative.is_empty()
        && !relative
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == ".." || part.contains('\\'));

    let is_asset_request = relative
        .rsplit('/')
        .next()
        .map(|name| name.contains('.'))
        .unwrap_or(false);

    // 1. A file in the static folder beside the server.
    if safe {
        let candidate = state.static_dir.join(relative);
        if candidate.is_file() {
            if let Ok(bytes) = tokio::fs::read(&candidate).await {
                return asset_response(relative, bytes);
            }
        }
    }

    // 2. A file built into the program.
    if safe {
        if let Some(bytes) = embedded_assets::embedded_file(relative) {
            return asset_response(relative, bytes.to_vec());
        }
    }

    if is_asset_request {
        return (StatusCode::NOT_FOUND, "File not found").into_response();
    }

    // 3. A page route: return index.html so the client-side router can take over.
    if let Ok(bytes) = tokio::fs::read(state.static_dir.join("index.html")).await {
        return asset_response("index.html", bytes);
    }
    if let Some(bytes) = embedded_assets::embedded_file("index.html") {
        return asset_response("index.html", bytes.to_vec());
    }

    (
        StatusCode::NOT_FOUND,
        "The app interface is not built yet. Run npm run build:web first.",
    )
        .into_response()
}
