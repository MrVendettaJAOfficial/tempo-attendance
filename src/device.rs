use crate::models::{DeviceCredentials, DeviceInfo};
use chrono::Local;
use std::io::ErrorKind;
use std::time::Duration;
use zkteco::{DeviceSizes, Zk, ZkError};

#[derive(Clone, Debug)]
pub struct DeviceUser {
    pub pin: String,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct DeviceLog {
    pub pin: String,
    pub timestamp: String,
    pub verify_mode: String,
    pub punch_state: i64,
}

#[derive(Clone, Debug)]
pub struct DeviceSnapshot {
    pub info: DeviceInfo,
    pub users: Vec<DeviceUser>,
    pub logs: Vec<DeviceLog>,
}

fn build_client(cfg: &DeviceCredentials, force_udp: bool) -> Zk {
    Zk::builder(cfg.ip.clone())
        .port(cfg.port)
        .timeout(Duration::from_secs(cfg.timeout_seconds))
        .password(cfg.comm_key)
        .omit_ping(true)
        .force_udp(force_udp)
        .build()
}

fn now_string() -> String {
    Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

fn safe_text(result: zkteco::ZkResult<String>) -> String {
    result.unwrap_or_default().trim().to_string()
}

fn collect_info(zk: &mut Zk, sizes: DeviceSizes) -> DeviceInfo {
    DeviceInfo {
        serial: safe_text(zk.get_serialnumber()),
        firmware: safe_text(zk.get_firmware_version()),
        platform: safe_text(zk.get_platform()),
        device_name: safe_text(zk.get_device_name()),
        mac: safe_text(zk.get_mac()),
        users: sizes.users,
        records: sizes.records,
        record_capacity: sizes.rec_cap,
        user_capacity: sizes.users_cap,
        captured_at: now_string(),
    }
}

fn verify_label(code: u8) -> &'static str {
    match code {
        0 => "Password",
        1 => "Fingerprint",
        2 => "Card",
        3 => "Face",
        15 => "Face",
        _ => "Terminal",
    }
}

/// Some older ZKTeco terminals accept UDP only. They may refuse TCP, or
/// silently drop it so the TCP attempt times out. Try UDP for both cases.
fn should_try_udp(err: &ZkError) -> bool {
    matches!(
        err,
        ZkError::Network(io)
            if matches!(
                io.kind(),
                ErrorKind::ConnectionRefused
                    | ErrorKind::ConnectionReset
                    | ErrorKind::ConnectionAborted
                    | ErrorKind::TimedOut
                    | ErrorKind::WouldBlock
                    | ErrorKind::BrokenPipe
                    | ErrorKind::UnexpectedEof
            )
    )
}

fn test_once(cfg: &DeviceCredentials, force_udp: bool) -> Result<DeviceInfo, ZkError> {
    let mut zk = build_client(cfg, force_udp);
    zk.connect()?;
    let result = (|| -> Result<DeviceInfo, ZkError> {
        let sizes = zk.read_sizes()?;
        Ok(collect_info(&mut zk, sizes))
    })();
    if zk.is_connected() {
        let _ = zk.disconnect();
    }
    result
}

fn fetch_once(cfg: &DeviceCredentials, force_udp: bool) -> Result<DeviceSnapshot, ZkError> {
    let mut zk = build_client(cfg, force_udp);
    zk.connect()?;

    let result = (|| -> Result<DeviceSnapshot, ZkError> {
        let sizes = zk.read_sizes()?;
        let info = collect_info(&mut zk, sizes);
        let users = zk.get_users()?;
        let logs = zk.get_attendance()?;

        Ok(DeviceSnapshot {
            info,
            users: users
                .into_iter()
                .map(|u| DeviceUser {
                    pin: u.user_id.trim().to_string(),
                    name: u.name.trim().to_string(),
                })
                .collect(),
            logs: logs
                .into_iter()
                .map(|a| DeviceLog {
                    pin: a.user_id.trim().to_string(),
                    timestamp: a.timestamp.format("%Y-%m-%dT%H:%M:%S").to_string(),
                    verify_mode: verify_label(a.status).to_string(),
                    punch_state: a.punch as i64,
                })
                .collect(),
        })
    })();

    if zk.is_connected() {
        let _ = zk.disconnect();
    }
    result
}

/// Connect, read terminal details and disconnect. Does not change attendance data.
pub fn test_connection(cfg: &DeviceCredentials) -> Result<DeviceInfo, ZkError> {
    match test_once(cfg, false) {
        Ok(info) => Ok(info),
        Err(err) if should_try_udp(&err) => test_once(cfg, true),
        Err(err) => Err(err),
    }
}

/// Read users and attendance logs. TCP is tried first, with a UDP fallback.
pub fn fetch_all(cfg: &DeviceCredentials) -> Result<DeviceSnapshot, ZkError> {
    match fetch_once(cfg, false) {
        Ok(snapshot) => Ok(snapshot),
        Err(err) if should_try_udp(&err) => fetch_once(cfg, true),
        Err(err) => Err(err),
    }
}

/// Turn protocol errors into steps the user can follow.
pub fn describe_error(err: &ZkError) -> String {
    match err {
        ZkError::Unauthenticated => {
            "The terminal rejected the comm key. Check the comm key in Device settings and on the terminal, then try again.".to_string()
        }
        ZkError::Network(io) => match io.kind() {
            ErrorKind::TimedOut | ErrorKind::WouldBlock => {
                "The terminal did not answer in time. Check that it is switched on and connected to the same network as this PC.".to_string()
            }
            ErrorKind::ConnectionRefused => {
                "The terminal refused the connection. Check the IP address and that the port is 4370.".to_string()
            }
            ErrorKind::HostUnreachable | ErrorKind::NetworkUnreachable => {
                "This PC cannot reach the terminal. Check the IP address and that both are on the same network.".to_string()
            }
            ErrorKind::NotFound => {
                "The terminal address was not found. Check the IP address.".to_string()
            }
            _ => format!("Network problem while talking to the terminal: {io}."),
        },
        ZkError::NotConnected => {
            "The connection to the terminal closed before the sync finished. Check the cable or Wi-Fi and try again.".to_string()
        }
        ZkError::NotSupported(feature) => {
            format!("This terminal firmware does not support {feature}. The app needs a standard attendance terminal with network access.")
        }
        ZkError::Response { message, .. } => {
            format!("The terminal refused the request ({message}). Check the comm key and try again.")
        }
        ZkError::Parse(_) => {
            "The terminal sent a reply this app could not read. Check the comm key, or update the terminal firmware.".to_string()
        }
        other => format!("Could not read from the terminal: {other}"),
    }
}
