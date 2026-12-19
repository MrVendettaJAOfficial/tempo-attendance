use crate::models::{hhmm_to_minutes, Settings, Shift};
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime};
use serde::Serialize;

/// Parsed work schedule. Minutes are counted from midnight.
#[derive(Clone, Debug)]
pub struct Schedule {
    pub late_after_min: i64,
    pub end_min: i64,
    pub required_minutes: i64,
    pub workdays: Vec<u8>,
    pub start: String,
    pub late_after: String,
    pub end: String,
    /// Optional shift override for this employee/day
    pub shift: Option<Shift>,
    pub shift_start_min: Option<i64>,
    pub shift_end_min: Option<i64>,
    pub shift_crosses_midnight: bool,
}

impl Schedule {
    pub fn from_settings(settings: &Settings) -> Self {
        let late_after_min = hhmm_to_minutes(&settings.late_after).unwrap_or(9 * 60 + 15);
        let end_min = hhmm_to_minutes(&settings.workday_end).unwrap_or(18 * 60);
        let start_min = hhmm_to_minutes(&settings.workday_start).unwrap_or(9 * 60);
        let required_minutes = if settings.required_minutes > 0 {
            settings.required_minutes
        } else {
            (end_min - start_min).max(0)
        };
        Self {
            late_after_min,
            end_min,
            required_minutes,
            workdays: settings.workdays.clone(),
            start: settings.workday_start.clone(),
            late_after: settings.late_after.clone(),
            end: settings.workday_end.clone(),
            shift: None,
            shift_start_min: None,
            shift_end_min: None,
            shift_crosses_midnight: false,
        }
    }

    pub fn from_shift(shift: &Shift, workdays: Vec<u8>, required_minutes: i64) -> Self {
        let start_min = hhmm_to_minutes(&shift.start_time).unwrap_or(9 * 60);
        let end_min = hhmm_to_minutes(&shift.end_time).unwrap_or(18 * 60);
        let late_after_min = start_min + 15; // Default late threshold: 15 min after shift start
        let duration = if shift.crosses_midnight {
            (24 * 60 - start_min) + end_min
        } else {
            (end_min - start_min).max(0)
        };
        let req_min = if required_minutes > 0 { required_minutes } else { duration };
        Self {
            late_after_min,
            end_min,
            required_minutes: req_min,
            workdays,
            start: shift.start_time.clone(),
            late_after: format!("{:02}:{:02}", (start_min + 15) / 60, (start_min + 15) % 60),
            end: shift.end_time.clone(),
            shift: Some(shift.clone()),
            shift_start_min: Some(start_min),
            shift_end_min: Some(end_min),
            shift_crosses_midnight: shift.crosses_midnight,
        }
    }

    pub fn is_workday(&self, date: NaiveDate) -> bool {
        self.workdays.contains(&weekday_number(date))
    }

    /// Get the effective shift start time in minutes for a given date
    pub fn shift_start_for_date(&self, date: NaiveDate) -> Option<i64> {
        self.shift_start_min
    }

    /// Get the effective shift end time in minutes for a given date
    /// For overnight shifts, this returns minutes past midnight of the NEXT day
    pub fn shift_end_for_date(&self, date: NaiveDate) -> Option<i64> {
        self.shift_end_min
    }

    /// Check if a punch time (in minutes from midnight) falls within shift hours
    pub fn is_within_shift(&self, punch_minutes: i64, is_next_day: bool) -> bool {
        if let (Some(start), Some(end)) = (self.shift_start_min, self.shift_end_min) {
            if self.shift_crosses_midnight {
                if is_next_day {
                    // On the next day, shift ends at end_min
                    punch_minutes <= end
                } else {
                    // On the start day, shift starts at start_min and goes to midnight
                    punch_minutes >= start
                }
            } else {
                punch_minutes >= start && punch_minutes <= end
            }
        } else {
            true // No shift defined, use global settings
        }
    }
}

/// Sunday = 0, Monday = 1, ... Saturday = 6. Same numbering as JavaScript Date.
pub fn weekday_number(date: NaiveDate) -> u8 {
    date.weekday().num_days_from_sunday() as u8
}

pub fn parse_date(value: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d").ok()
}

pub fn parse_local_datetime(value: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(value.trim(), "%Y-%m-%dT%H:%M:%S").ok()
}

pub fn format_date(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

pub fn format_datetime(dt: NaiveDateTime) -> String {
    dt.format("%Y-%m-%dT%H:%M:%S").to_string()
}

pub fn range_dates(from: NaiveDate, to: NaiveDate) -> Vec<NaiveDate> {
    let mut dates = Vec::new();
    let mut cursor = from;
    while cursor <= to {
        dates.push(cursor);
        match cursor.succ_opt() {
            Some(next) => cursor = next,
            None => break,
        }
    }
    dates
}

pub fn week_start_monday(date: NaiveDate) -> NaiveDate {
    date - Duration::days(date.weekday().num_days_from_monday() as i64)
}

#[derive(Clone, Debug)]
pub struct EmployeeLite {
    pub id: i64,
    pub pin: String,
    pub name: String,
    pub department: String,
    pub role: String,
    pub active: bool,
    pub rule_type: String,
    pub required_minutes: Option<i64>,
    pub hourly_rate: Option<f64>,
    pub overtime_rate: Option<f64>,
}

impl EmployeeLite {
    pub fn is_multiple(&self) -> bool {
        self.rule_type == "multiple"
    }

    pub fn required_minutes(&self, schedule: &Schedule) -> i64 {
        self.required_minutes.unwrap_or(schedule.required_minutes).max(0)
    }
}

#[derive(Clone, Debug)]
pub struct PunchLog {
    pub id: i64,
    pub pin: String,
    pub punch_time: String,
    pub source: String,
    pub verify_mode: String,
    pub note: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Punch {
    pub id: i64,
    pub time: String,
    pub date_time: String,
    pub source: String,
    pub verify_mode: String,
    pub note: String,
    pub removable: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub start: String,
    pub end: Option<String>,
    pub minutes: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayRecord {
    pub date: String,
    pub weekday: u8,
    pub is_workday: bool,
    pub employee_id: i64,
    pub pin: String,
    pub name: String,
    pub department: String,
    pub role: String,
    pub rule_type: String,
    pub check_in: Option<String>,
    pub check_out: Option<String>,
    pub sessions: Vec<Session>,
    pub punches: Vec<Punch>,
    pub worked_minutes: i64,
    pub overtime_minutes: i64,
    pub required_minutes: i64,
    pub is_late: bool,
    pub is_early_leave: bool,
    pub is_incomplete: bool,
    pub status: String,
}

fn clock_seconds(punch_time: &str) -> Option<i64> {
    let time = punch_time.get(11..19)?;
    let mut parts = time.split(':');
    let h: i64 = parts.next()?.parse().ok()?;
    let m: i64 = parts.next()?.parse().ok()?;
    let s: i64 = parts.next()?.parse().ok()?;
    Some(h * 3600 + m * 60 + s)
}

fn clock_minutes(punch_time: &str) -> Option<i64> {
    clock_seconds(punch_time).map(|s| s / 60)
}

fn short_time(punch_time: &str) -> String {
    punch_time.get(11..16).unwrap_or("").to_string()
}

/// Turn one employee's punches for one day into a daily attendance record.
pub fn build_day(
    employee: &EmployeeLite,
    logs: &[PunchLog],
    date: NaiveDate,
    now: NaiveDateTime,
    schedule: &Schedule,
) -> DayRecord {
    let workday = schedule.is_workday(date);
    let today = now.date();
    let is_today = date == today;
    let is_future = date > today;
    let now_minutes = now.time().format("%H:%M").to_string();
    let now_minutes = hhmm_to_minutes(&now_minutes).unwrap_or(0);

    let mut sorted: Vec<&PunchLog> = logs.iter().collect();
    sorted.sort_by(|a, b| a.punch_time.cmp(&b.punch_time).then(a.id.cmp(&b.id)));

    let punches: Vec<Punch> = sorted
        .iter()
        .map(|log| Punch {
            id: log.id,
            time: short_time(&log.punch_time),
            date_time: log.punch_time.clone(),
            source: log.source.clone(),
            verify_mode: log.verify_mode.clone(),
            note: log.note.clone(),
            removable: true,
        })
        .collect();

    let mut sessions: Vec<Session> = Vec::new();
    let mut worked_minutes = 0i64;
    let mut overtime_minutes = 0i64;
    let mut is_late = false;
    let mut is_early_leave = false;
    let mut is_incomplete = false;
    let mut check_in: Option<String> = None;
    let mut check_out: Option<String> = None;

    let has_punches = !sorted.is_empty();
    let required = employee.required_minutes(schedule);

    // Determine shift times for late/early calculation
    let (shift_start_min, shift_end_min, shift_crosses_midnight) = if let Some(s) = &schedule.shift {
        (schedule.shift_start_min, schedule.shift_end_min, schedule.shift_crosses_midnight)
    } else {
        // Fall back to global schedule settings
        let start_min = hhmm_to_minutes(&schedule.start).unwrap_or(9 * 60);
        let end_min = hhmm_to_minutes(&schedule.end).unwrap_or(18 * 60);
        (Some(start_min), Some(end_min), false)
    };

    if has_punches {
        check_in = sorted.first().map(|log| short_time(&log.punch_time));

        if employee.is_multiple() {
            // Pair punches as in/out sessions: 1-2, 3-4, 5-6.
            let mut index = 0;
            while index < sorted.len() {
                let start_log = sorted[index];
                let start_time = short_time(&start_log.punch_time);
                if index + 1 < sorted.len() {
                    let end_log = sorted[index + 1];
                    let end_time = short_time(&end_log.punch_time);
                    let minutes = match (clock_seconds(&start_log.punch_time), clock_seconds(&end_log.punch_time)) {
                        (Some(a), Some(b)) => ((b - a) / 60).max(0),
                        _ => 0,
                    };
                    worked_minutes += minutes;
                    sessions.push(Session {
                        start: start_time,
                        end: Some(end_time.clone()),
                        minutes,
                    });
                    check_out = Some(end_time);
                } else {
                    sessions.push(Session {
                        start: start_time,
                        end: None,
                        minutes: 0,
                    });
                    if !is_today {
                        is_incomplete = true;
                    }
                }
                index += 2;
            }
        } else {
            let first = sorted.first();
            if sorted.len() > 1 {
                let last = sorted.last();
                let start_time = first.map(|log| short_time(&log.punch_time)).unwrap_or_default();
                let end_time = last.map(|log| short_time(&log.punch_time)).unwrap_or_default();
                let minutes = match (
                    first.and_then(|log| clock_seconds(&log.punch_time)),
                    last.and_then(|log| clock_seconds(&log.punch_time)),
                ) {
                    (Some(a), Some(b)) => ((b - a) / 60).max(0),
                    _ => 0,
                };
                worked_minutes = minutes;
                sessions.push(Session {
                    start: start_time,
                    end: Some(end_time.clone()),
                    minutes,
                });
                check_out = Some(end_time);
            } else {
                check_out = None;
                if !is_today {
                    is_incomplete = true;
                }
            }
        }

        if workday {
            let first_min = sorted.first().and_then(|log| clock_minutes(&log.punch_time));
            let last_min = sorted.last().and_then(|log| clock_minutes(&log.punch_time));

            // Late calculation: compare first punch to the configured late-after cutoff.
            if let Some(first) = first_min {
                let late_threshold = schedule.late_after_min;
                is_late = first > late_threshold;
            }

            // Early leave calculation: compare last punch to shift end
            let complete = sessions.last().map(|s| s.end.is_some()).unwrap_or(false);
            if complete {
                if let (Some(last), Some(shift_end)) = (last_min, shift_end_min) {
                    if shift_crosses_midnight {
                        // For overnight shifts, check if they left before shift end on the next day
                        // The last punch could be on the next day (after midnight)
                        let last_punch_date = sorted.last().and_then(|log| {
                            log.punch_time.get(0..10).and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
                        });
                        let is_next_day = last_punch_date.map(|d| d > date).unwrap_or(false);
                        if is_next_day {
                            // On next day, early if punch before shift end
                            is_early_leave = last < shift_end;
                        } else {
                            // On start day, early if punch before midnight (shouldn't happen for overnight)
                            is_early_leave = last < 24 * 60;
                        }
                    } else {
                        is_early_leave = last < shift_end;
                    }
                }
            }
            overtime_minutes = (worked_minutes - required).max(0);
        } else {
            overtime_minutes = worked_minutes;
        }
    }

    let status = if !has_punches {
        if !workday || is_future {
            "off"
        } else if is_today && now_minutes <= (shift_start_min.unwrap_or(schedule.late_after_min) + 15) {
            "pending"
        } else {
            "absent"
        }
    } else if is_late {
        "late"
    } else if is_incomplete {
        "incomplete"
    } else if is_early_leave {
        "early"
    } else {
        "present"
    };

    DayRecord {
        date: format_date(date),
        weekday: weekday_number(date),
        is_workday: workday,
        employee_id: employee.id,
        pin: employee.pin.clone(),
        name: employee.name.clone(),
        department: employee.department.clone(),
        role: employee.role.clone(),
        rule_type: employee.rule_type.clone(),
        check_in,
        check_out,
        sessions,
        punches,
        worked_minutes,
        overtime_minutes,
        required_minutes: required,
        is_late,
        is_early_leave,
        is_incomplete,
        status: status.to_string(),
    }
}

pub fn status_is_attended(status: &str) -> bool {
    matches!(status, "present" | "late" | "early" | "incomplete")
}
