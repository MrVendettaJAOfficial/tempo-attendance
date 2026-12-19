use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub serial: String,
    pub firmware: String,
    pub platform: String,
    pub device_name: String,
    pub mac: String,
    pub users: u32,
    pub records: u32,
    pub record_capacity: u32,
    pub user_capacity: u32,
    pub captured_at: String,
}

#[derive(Clone, Debug)]
pub struct DeviceCredentials {
    pub ip: String,
    pub port: u16,
    pub comm_key: u32,
    pub timeout_seconds: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub device_ip: String,
    pub device_port: u16,
    pub comm_key: u32,
    pub timeout_seconds: u64,
    pub auto_sync: bool,
    pub sync_interval_minutes: u32,
    pub workday_start: String,
    pub late_after: String,
    pub workday_end: String,
    pub workdays: Vec<u8>,
    pub required_minutes: i64,
    pub hourly_rate: f64,
    pub overtime_rate: f64,
    pub currency: String,
    pub backup_enabled: bool,
    pub backup_interval: String,
    pub backup_keep: u32,
    pub last_backup_at: Option<String>,
    pub last_backup_message: Option<String>,
    pub last_sync_at: Option<String>,
    pub last_success_at: Option<String>,
    pub last_sync_status: Option<String>,
    pub last_sync_message: Option<String>,
    pub last_attempt_at: Option<String>,
    pub device_info: Option<DeviceInfo>,
}

fn default_true() -> bool {
    true
}

fn default_required_minutes() -> i64 {
    480
}

fn default_currency() -> String {
    "USD".to_string()
}

fn default_backup_interval() -> String {
    "daily".to_string()
}

fn default_backup_keep() -> u32 {
    14
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsUpdate {
    pub device_ip: String,
    pub device_port: u16,
    pub comm_key: u32,
    pub timeout_seconds: u64,
    pub auto_sync: bool,
    pub sync_interval_minutes: u32,
    pub workday_start: String,
    pub late_after: String,
    pub workday_end: String,
    pub workdays: Vec<u8>,
    #[serde(default = "default_required_minutes")]
    pub required_minutes: i64,
    #[serde(default)]
    pub hourly_rate: f64,
    #[serde(default)]
    pub overtime_rate: f64,
    #[serde(default = "default_currency")]
    pub currency: String,
    #[serde(default)]
    pub backup_enabled: bool,
    #[serde(default = "default_backup_interval")]
    pub backup_interval: String,
    #[serde(default = "default_backup_keep")]
    pub backup_keep: u32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerAccess {
    pub lan_enabled: bool,
    pub port: u16,
    pub urls: Vec<String>,
    pub data_dir: String,
}

fn default_rule_type() -> String {
    "single".to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct EmployeePayload {
    pub pin: String,
    pub name: String,
    #[serde(default)]
    pub department: String,
    #[serde(default)]
    pub role: String,
    #[serde(default = "default_true")]
    pub active: bool,
    #[serde(default = "default_rule_type")]
    pub rule_type: String,
    #[serde(default)]
    pub required_minutes: Option<i64>,
    #[serde(default)]
    pub hourly_rate: Option<f64>,
    #[serde(default)]
    pub overtime_rate: Option<f64>,
}

impl EmployeePayload {
    /// Trim and validate user input. Returns a clear message for the interface.
    pub fn clean(self) -> Result<Self, String> {
        let pin = self.pin.trim().to_string();
        let name = self.name.trim().to_string();
        let department = self.department.trim().to_string();
        let role = self.role.trim().to_string();
        let rule_type = if self.rule_type.trim() == "multiple" {
            "multiple".to_string()
        } else {
            "single".to_string()
        };
        let required_minutes = match self.required_minutes {
            Some(value) if value > 0 => {
                if !(30..=1440).contains(&value) {
                    return Err("Duty hours must be between 0.5 and 24 hours.".to_string());
                }
                Some(value)
            }
            _ => None,
        };
        let hourly_rate = match self.hourly_rate {
            Some(value) if value > 0.0 => {
                if !value.is_finite() || value > 1_000_000.0 {
                    return Err("Enter a valid hourly rate.".to_string());
                }
                Some(value)
            }
            _ => None,
        };
        let overtime_rate = match self.overtime_rate {
            Some(value) if value > 0.0 => {
                if !value.is_finite() || value > 1_000_000.0 {
                    return Err("Enter a valid overtime rate.".to_string());
                }
                Some(value)
            }
            _ => None,
        };

        if pin.is_empty() {
            return Err("Enter the employee PIN or user ID.".to_string());
        }
        if pin.len() > 32 {
            return Err("The PIN must be 32 characters or fewer.".to_string());
        }
        if !pin
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        {
            return Err("The PIN can use letters, numbers, dots, dashes and underscores only.".to_string());
        }
        if name.is_empty() {
            return Err("Enter the employee's full name.".to_string());
        }
        if name.chars().count() > 100 {
            return Err("The name must be 100 characters or fewer.".to_string());
        }
        if department.chars().count() > 80 {
            return Err("The department must be 80 characters or fewer.".to_string());
        }
        if role.chars().count() > 80 {
            return Err("The role must be 80 characters or fewer.".to_string());
        }

        Ok(Self {
            pin,
            name,
            department,
            role,
            active: self.active,
            rule_type,
            required_minutes,
            hourly_rate,
            overtime_rate,
        })
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualPunchInput {
    pub pin: String,
    pub punch_time: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PunchEditInput {
    pub punch_time: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginInput {
    pub username: String,
    pub password: String,
}

/// Convert "H:MM" or "HH:MM" to minutes after midnight.
pub fn hhmm_to_minutes(value: &str) -> Option<i64> {
    let (h, m) = value.trim().split_once(':')?;
    if h.is_empty() || m.is_empty() || h.len() > 2 || m.len() != 2 {
        return None;
    }
    let h: i64 = h.parse().ok()?;
    let m: i64 = m.parse().ok()?;
    if !(0..24).contains(&h) || !(0..60).contains(&m) {
        return None;
    }
    Some(h * 60 + m)
}

fn normalize_hhmm(value: &str, label: &str) -> Result<String, String> {
    let clean = value.trim();
    if clean.len() > 5 && !clean.contains(':') {
        return Err(format!("{label} must use the HH:MM format."));
    }
    let minutes = hhmm_to_minutes(clean)
        .ok_or_else(|| format!("{label} must be a valid time in the HH:MM format."))?;
    Ok(format!("{:02}:{:02}", minutes / 60, minutes % 60))
}

impl SettingsUpdate {
    /// Validate and normalize the settings sent by the interface.
    pub fn validated(self) -> Result<Self, String> {
        let ip = self.device_ip.trim().to_string();
        if ip.len() > 255 {
            return Err("The terminal address is too long.".to_string());
        }
        if ip.chars().any(|c| c.is_whitespace() || c == '/' || c == '\\') {
            return Err("Enter the terminal address only, such as an IP address.".to_string());
        }
        if self.device_port == 0 {
            return Err("The port must be between 1 and 65535.".to_string());
        }
        if self.comm_key > 999_999 {
            return Err("The comm key must be between 0 and 999999.".to_string());
        }
        if !(1..=60).contains(&self.timeout_seconds) {
            return Err("The timeout must be between 1 and 60 seconds.".to_string());
        }
        if !(1..=1440).contains(&self.sync_interval_minutes) {
            return Err("The auto sync interval must be between 1 and 1440 minutes.".to_string());
        }

        let workday_start = normalize_hhmm(&self.workday_start, "Work start")?;
        let late_after = normalize_hhmm(&self.late_after, "Late after")?;
        let workday_end = normalize_hhmm(&self.workday_end, "Work end")?;

        let start_min = hhmm_to_minutes(&workday_start).unwrap_or(540);
        let late_min = hhmm_to_minutes(&late_after).unwrap_or(555);
        let end_min = hhmm_to_minutes(&workday_end).unwrap_or(1080);

        if end_min <= start_min {
            return Err("Work end must be later than work start. Overnight shifts are not supported.".to_string());
        }
        if late_min < start_min {
            return Err("The late cutoff cannot be earlier than work start.".to_string());
        }
        if late_min >= end_min {
            return Err("The late cutoff must be earlier than work end.".to_string());
        }

        let mut workdays = self.workdays;
        workdays.sort_unstable();
        workdays.dedup();
        if workdays.is_empty() {
            return Err("Choose at least one working day.".to_string());
        }
        if workdays.iter().any(|d| *d > 6) {
            return Err("Working days must be between Sunday (0) and Saturday (6).".to_string());
        }

        if !(30..=1440).contains(&self.required_minutes) {
            return Err("Duty hours must be between 0.5 and 24 hours.".to_string());
        }
        if !self.hourly_rate.is_finite() || !(0.0..=1_000_000.0).contains(&self.hourly_rate) {
            return Err("Enter a valid hourly rate.".to_string());
        }
        if !self.overtime_rate.is_finite() || !(0.0..=1_000_000.0).contains(&self.overtime_rate) {
            return Err("Enter a valid overtime rate.".to_string());
        }
        let currency = self.currency.trim().to_uppercase();
        if currency.is_empty() || currency.len() > 8 {
            return Err("Enter a short currency code.".to_string());
        }
        let backup_interval = match self.backup_interval.trim().to_lowercase().as_str() {
            "hourly" => "hourly".to_string(),
            _ => "daily".to_string(),
        };
        if !(1..=200).contains(&self.backup_keep) {
            return Err("Keep between 1 and 200 backups.".to_string());
        }

        Ok(Self {
            device_ip: ip,
            device_port: self.device_port,
            comm_key: self.comm_key,
            timeout_seconds: self.timeout_seconds,
            auto_sync: self.auto_sync,
            sync_interval_minutes: self.sync_interval_minutes,
            workday_start,
            late_after,
            workday_end,
            workdays,
            required_minutes: self.required_minutes,
            hourly_rate: (self.hourly_rate * 100.0).round() / 100.0,
            overtime_rate: (self.overtime_rate * 100.0).round() / 100.0,
            currency,
            backup_enabled: self.backup_enabled,
            backup_interval,
            backup_keep: self.backup_keep,
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shift {
    pub id: i64,
    pub name: String,
    pub start_time: String,
    pub end_time: String,
    pub crosses_midnight: bool,
    pub color: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShiftInput {
    pub name: String,
    pub start_time: String,
    pub end_time: String,
    pub crosses_midnight: bool,
    pub color: String,
}

impl ShiftInput {
    pub fn validated(self) -> Result<Self, String> {
        let name = self.name.trim().to_string();
        if name.is_empty() {
            return Err("Enter a shift name.".to_string());
        }
        if name.len() > 50 {
            return Err("Shift name must be 50 characters or fewer.".to_string());
        }
        // Validate time format HH:MM
        for (label, time) in [("Start time", &self.start_time), ("End time", &self.end_time)] {
            if time.trim().len() != 5 || !time.contains(':') {
                return Err(format!("{} must be in HH:MM format.", label));
            }
            let parts: Vec<&str> = time.split(':').collect();
            if parts.len() != 2 {
                return Err(format!("{} must be in HH:MM format.", label));
            }
            let h: i64 = parts[0].parse().map_err(|_| format!("{} hour must be a number.", label))?;
            let m: i64 = parts[1].parse().map_err(|_| format!("{} minute must be a number.", label))?;
            if !(0..24).contains(&h) || !(0..60).contains(&m) {
                return Err(format!("{} must be a valid time (00:00-23:59).", label));
            }
        }
        let color = self.color.trim().to_string();
        if !color.starts_with('#') || color.len() != 7 {
            return Err("Color must be a hex color like #3b82f6.".to_string());
        }
        Ok(Self {
            name,
            start_time: self.start_time.trim().to_string(),
            end_time: self.end_time.trim().to_string(),
            crosses_midnight: self.crosses_midnight,
            color,
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmployeeShift {
    pub id: i64,
    pub employee_id: i64,
    pub shift_id: i64,
    pub day_of_week: Option<i64>,
    pub effective_date: Option<String>,
    pub effective_from: String,
    pub effective_to: Option<String>,
    pub created_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmployeeShiftInput {
    pub employee_id: i64,
    pub shift_id: i64,
    pub day_of_week: Option<i64>,
    pub effective_date: Option<String>,
    pub effective_from: String,
    pub effective_to: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RosterEntry {
    pub employee_shift: EmployeeShift,
    pub shift: Shift,
    pub employee_pin: String,
    pub employee_name: String,
}

// ============================================================
// Leave & Holiday
// ============================================================

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeaveType {
    pub id: i64,
    pub name: String,
    pub color: String,
    pub requires_approval: bool,
    pub paid: bool,
    pub max_days_per_year: Option<i64>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeaveTypeInput {
    pub name: String,
    pub color: String,
    pub requires_approval: bool,
    pub paid: bool,
    pub max_days_per_year: Option<i64>,
}

impl LeaveTypeInput {
    pub fn validated(self) -> Result<Self, String> {
        let name = self.name.trim().to_string();
        if name.is_empty() {
            return Err("Enter a leave type name.".to_string());
        }
        if name.len() > 50 {
            return Err("Leave type name must be 50 characters or fewer.".to_string());
        }
        let color = self.color.trim().to_string();
        if !color.starts_with('#') || color.len() != 7 {
            return Err("Color must be a hex color like #8b5cf6.".to_string());
        }
        let max_days = self.max_days_per_year;
        if let Some(days) = max_days {
            if days < 1 || days > 365 {
                return Err("Max days per year must be between 1 and 365.".to_string());
            }
        }
        Ok(Self {
            name,
            color,
            requires_approval: self.requires_approval,
            paid: self.paid,
            max_days_per_year: max_days,
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeaveRequest {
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
    // Joined fields
    pub employee_name: Option<String>,
    pub employee_pin: Option<String>,
    pub leave_type_name: Option<String>,
    pub leave_type_color: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeaveRequestInput {
    pub employee_id: i64,
    pub leave_type_id: i64,
    pub from_date: String,
    pub to_date: String,
    pub reason: String,
}

impl LeaveRequestInput {
    pub fn validated(self) -> Result<Self, String> {
        if self.from_date.trim().is_empty() || self.to_date.trim().is_empty() {
            return Err("Enter both start and end dates.".to_string());
        }
        if self.from_date > self.to_date {
            return Err("Start date must be before end date.".to_string());
        }
        if self.reason.len() > 500 {
            return Err("Reason must be 500 characters or fewer.".to_string());
        }
        Ok(self)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeaveApprovalInput {
    pub status: String, // "approved" or "rejected"
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Holiday {
    pub id: i64,
    pub name: String,
    pub date: String,
    pub is_recurring: bool,
    pub description: String,
    pub created_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HolidayInput {
    pub name: String,
    pub date: String,
    pub is_recurring: bool,
    pub description: String,
}

impl HolidayInput {
    pub fn validated(self) -> Result<Self, String> {
        let name = self.name.trim().to_string();
        if name.is_empty() {
            return Err("Enter a holiday name.".to_string());
        }
        if name.len() > 100 {
            return Err("Holiday name must be 100 characters or fewer.".to_string());
        }
        if self.date.trim().len() != 10 || !self.date.contains('-') {
            return Err("Date must be in YYYY-MM-DD format.".to_string());
        }
        if self.description.len() > 500 {
            return Err("Description must be 500 characters or fewer.".to_string());
        }
        Ok(Self {
            name,
            date: self.date.trim().to_string(),
            is_recurring: self.is_recurring,
            description: self.description.trim().to_string(),
        })
    }
}

// ============================================================
// Admin Users & Roles
// ============================================================

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminUser {
    pub id: i64,
    pub username: String,
    pub role: String,
    pub active: bool,
    pub created_at: String,
    pub updated_at: String,
    pub last_login_at: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminUserInput {
    pub username: String,
    pub password: String,
    pub role: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminUserUpdateInput {
    pub username: String,
    pub role: String,
    #[serde(default)]
    pub active: Option<bool>,
}

pub fn validate_username(value: &str) -> Result<String, String> {
    let username = value.trim().to_string();
    if username.is_empty() {
        return Err("Enter a username.".to_string());
    }
    if username.chars().count() > 50 {
        return Err("Username must be 50 characters or fewer.".to_string());
    }
    if !username.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')) {
        return Err("Username can only contain letters, numbers, dots, dashes, and underscores.".to_string());
    }
    Ok(username)
}

impl AdminUserInput {
    pub fn validated(self) -> Result<Self, String> {
        let username = validate_username(&self.username)?;
        if self.password.chars().count() < 8 {
            return Err("Password must be at least 8 characters.".to_string());
        }
        if self.password.chars().count() > 200 {
            return Err("Password is too long.".to_string());
        }
        let role = match self.role.as_str() {
            "read_only" | "write_only" | "read_write" => self.role.clone(),
            _ => return Err("Permission must be one of: read_only, write_only, read_write.".to_string()),
        };
        Ok(Self {
            username,
            password: self.password,
            role,
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminPasswordChangeInput {
    pub new_password: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminRole {
    pub value: String,
    pub label: String,
    pub description: String,
}

pub fn admin_roles() -> Vec<AdminRole> {
    vec![
        AdminRole { value: "super_admin".to_string(), label: "Master Admin".to_string(), description: "Full access and can manage sub-admins".to_string() },
        AdminRole { value: "read_write".to_string(), label: "Read & write".to_string(), description: "Can view and change all data".to_string() },
        AdminRole { value: "read_only".to_string(), label: "Read only".to_string(), description: "Can view data but cannot make changes".to_string() },
        AdminRole { value: "write_only".to_string(), label: "Write only".to_string(), description: "Can make changes but cannot view pages".to_string() },
    ]
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncResult {
    pub ok: bool,
    pub message: String,
    pub users_found: usize,
    pub users_added: usize,
    pub logs_found: usize,
    pub logs_added: usize,
    pub synced_at: String,
    pub info: DeviceInfo,
}
