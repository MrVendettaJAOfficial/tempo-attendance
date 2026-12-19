mod attendance;
mod auth;
mod backup;
mod db;
mod device;
mod error;
mod export;
mod handlers;
mod models;

use axum::{
    middleware,
    routing::{delete, get, post, put},
    Router,
};
use handlers::AppState;
use models::ServerAccess;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::time::Duration;
use tokio::signal;

fn local_ip() -> Option<IpAddr> {
    for target in ["8.8.8.8:80", "1.1.1.1:80", "192.168.1.1:80"] {
        if let Ok(socket) = UdpSocket::bind("0.0.0.0:0") {
            if socket.connect(target).is_ok() {
                if let Ok(addr) = socket.local_addr() {
                    let ip = addr.ip();
                    if !ip.is_loopback() && !ip.is_unspecified() {
                        return Some(ip);
                    }
                }
            }
        }
    }
    None
}

fn format_url(host: &str, port: u16) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("http://[{host}]:{port}")
    } else {
        format!("http://{host}:{port}")
    }
}

/// Folder that holds the running program. On Windows the data folder and an
/// optional web folder are found beside the exe, not in the start folder.
#[cfg(windows)]
fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(PathBuf::from))
}

#[cfg(not(windows))]
fn exe_dir() -> Option<PathBuf> {
    None
}

fn print_help() {
    println!(
        "Tempo attendance server\n\n\
         Usage: tempo-server [OPTIONS]\n\n\
         Options:\n\
           --lan              Allow phones and other devices on your Wi-Fi (binds 0.0.0.0)\n\
           --host <address>   Address to bind (default 127.0.0.1, or HOST env)\n\
           --port <port>      Port to listen on (default 3000, or PORT env)\n\
           --data-dir <path>  Folder for the local SQLite database (default ./data, or the data folder beside the exe on Windows)\n\
           --no-open          Do not open the web browser at startup (Windows opens it by default)\n\
           --reset-admin      Remove all admin accounts and sessions so you can set up again\n\
           --help             Show this help\n\n\
         Environment:\n\
           HOST, PORT, TEMPO_DATA_DIR, TEMPO_STATIC_DIR, RUST_LOG"
    );
}

fn build_router(state: AppState) -> Router {
    let public = Router::new()
        .route("/health", get(handlers::health))
        .route("/auth/status", get(handlers::auth_status))
        .route("/auth/setup", post(handlers::auth_setup))
        .route("/auth/login", post(handlers::auth_login))
        .route("/auth/logout", post(handlers::auth_logout));

    let protected = Router::new()
        .route("/settings", get(handlers::get_settings).put(handlers::update_settings))
        .route("/auth/change-password", post(handlers::auth_change_password))
        .route(
            "/employees",
            get(handlers::list_employees).post(handlers::create_employee),
        )
        .route(
            "/employees/{id}",
            put(handlers::update_employee).delete(handlers::delete_employee),
        )
        .route("/attendance", get(handlers::list_attendance))
        .route("/attendance/manual", post(handlers::add_manual_punch))
        .route(
            "/attendance/{id}",
            put(handlers::update_attendance).delete(handlers::delete_attendance),
        )
        .route("/reports/summary", get(handlers::report_summary))
        .route("/payroll", get(handlers::payroll))
        .route("/logs", get(handlers::list_audit_logs))
        .route("/backups", get(handlers::list_backups))
        .route("/backups/run", post(handlers::run_backup_now))
        .route("/backups/restore", post(handlers::restore_backup_now))
        .route("/backups/download/{name}", get(handlers::download_backup))
        .route("/export/attendance", get(handlers::export_attendance))
        .route("/export/report", get(handlers::export_report))
        .route("/export/payroll", get(handlers::export_payroll))
        .route("/device/test", post(handlers::test_device))
        .route("/device/sync", post(handlers::sync_device))
        .route("/dashboard", get(handlers::dashboard))
        // Shifts & Roster
        .route("/shifts", get(handlers::list_shifts).post(handlers::create_shift))
        .route("/shifts/{id}", get(handlers::get_shift).put(handlers::update_shift).delete(handlers::delete_shift))
        .route("/employees/{id}/shifts", get(handlers::list_employee_shifts).post(handlers::create_employee_shift))
        .route("/employees/{id}/shifts/{shift_id}", delete(handlers::delete_employee_shift))
        .route("/roster", get(handlers::get_roster))
        .route("/roster/bulk", post(handlers::bulk_assign_shifts))
        // Leave & Holiday
        .route("/leave-types", get(handlers::list_leave_types).post(handlers::create_leave_type))
        .route("/leave-types/{id}", get(handlers::get_leave_type).put(handlers::update_leave_type).delete(handlers::delete_leave_type))
        .route("/leave-requests", get(handlers::list_leave_requests).post(handlers::create_leave_request))
        .route("/leave-requests/{id}/approve", post(handlers::approve_leave_request))
        .route("/leave-requests/{id}", delete(handlers::delete_leave_request))
        .route("/holidays", get(handlers::list_holidays).post(handlers::create_holiday))
        .route("/holidays/{id}", get(handlers::get_holiday).put(handlers::update_holiday).delete(handlers::delete_holiday))
        .route("/holidays/range", get(handlers::get_holidays_for_range))
        // Admin Users
        .route("/admin-users", get(handlers::list_admin_users).post(handlers::create_admin_user))
        .route("/admin-users/roles", get(handlers::admin_roles))
        .route("/admin-users/{id}", get(handlers::get_admin_user).put(handlers::update_admin_user).delete(handlers::delete_admin_user))
        .route("/admin-users/{id}/deactivate", post(handlers::deactivate_admin_user))
        .route("/admin-users/{id}/password", post(handlers::change_admin_password))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            handlers::require_auth,
        ));

    let api = public.merge(protected).fallback(handlers::api_not_found);

    Router::new()
        .nest("/api", api)
        .fallback(handlers::spa_fallback)
        .with_state(state)
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        match signal::unix::signal(signal::unix::SignalKind::terminate()) {
            Ok(mut sig) => {
                sig.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }

    tracing::info!("Stopping Tempo server");
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_target(false)
        .compact()
        .init();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut host = std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
    let mut port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(3000);
    let mut data_dir_arg: Option<String> = None;
    let mut reset_admin = false;
    let mut open_browser = cfg!(windows);

    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--lan" => host = "0.0.0.0".to_string(),
            "--no-open" => open_browser = false,
            "--reset-admin" => reset_admin = true,
            "--help" | "-h" => {
                print_help();
                return;
            }
            "--host" => {
                index += 1;
                match args.get(index) {
                    Some(value) => host = value.clone(),
                    None => {
                        eprintln!("Missing value after --host");
                        std::process::exit(2);
                    }
                }
            }
            "--port" => {
                index += 1;
                match args.get(index).and_then(|value| value.parse::<u16>().ok()) {
                    Some(value) => port = value,
                    None => {
                        eprintln!("Missing or invalid value after --port");
                        std::process::exit(2);
                    }
                }
            }
            "--data-dir" => {
                index += 1;
                match args.get(index) {
                    Some(value) => data_dir_arg = Some(value.clone()),
                    None => {
                        eprintln!("Missing value after --data-dir");
                        std::process::exit(2);
                    }
                }
            }
            other => {
                eprintln!("Unknown option: {other}\nRun with --help to see the options.");
                std::process::exit(2);
            }
        }
        index += 1;
    }

    let data_dir_raw = data_dir_arg
        .or_else(|| std::env::var("TEMPO_DATA_DIR").ok())
        .or_else(|| std::env::var("DATA_DIR").ok())
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| match exe_dir() {
            Some(dir) => dir.join("data").display().to_string(),
            None => "data".to_string(),
        });
    let data_dir = PathBuf::from(data_dir_raw);
    if let Err(err) = std::fs::create_dir_all(&data_dir) {
        eprintln!(
            "Could not create the local data folder {}: {err}",
            data_dir.display()
        );
        std::process::exit(1);
    }
    let data_dir = std::fs::canonicalize(&data_dir).unwrap_or(data_dir);
    let db_path = data_dir.join("tempo.db");
    if let Err(err) = db::init(&db_path) {
        eprintln!("Could not open the local database {}: {err}", db_path.display());
        std::process::exit(1);
    }
    if reset_admin {
        match db::open(&db_path) {
            Ok(conn) => {
                let _ = conn.execute(
                    "DELETE FROM settings WHERE key IN ('admin_password_hash', 'admin_totp_secret', 'admin_created_at')",
                    [],
                );
                let _ = conn.execute("DELETE FROM admin_users", []);
                let _ = conn.execute("DELETE FROM sessions", []);
                println!("Admin login was reset. Start Tempo again to create a new master admin account.");
            }
            Err(err) => eprintln!("Could not open the local database {}: {err}", db_path.display()),
        }
        return;
    }

    let static_dir_raw = std::env::var("TEMPO_STATIC_DIR")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| match exe_dir() {
            Some(dir) => dir.join("dist").display().to_string(),
            None => "dist".to_string(),
        });
    let static_dir = PathBuf::from(&static_dir_raw);
    if !static_dir.join("index.html").exists() && !handlers::has_embedded_ui() {
        eprintln!(
            "[tempo] Warning: {} does not contain index.html. Run `npm run build:web` first.",
            static_dir.display()
        );
    }

    let lan_enabled = host == "0.0.0.0" || host == "::" || host.starts_with("192.168.")
        || host.starts_with("10.") || host.starts_with("172.");
    let mut urls = Vec::new();
    if lan_enabled {
        if let Some(ip) = local_ip() {
            urls.push(format_url(&ip.to_string(), port));
        }
        if host == "0.0.0.0" || host == "::" {
            urls.push(format_url("127.0.0.1", port));
        } else {
            urls.push(format_url(&host, port));
        }
    } else {
        urls.push(format_url(&host, port));
    }

    let access = ServerAccess {
        lan_enabled,
        port,
        urls: urls.clone(),
        data_dir: data_dir.display().to_string(),
    };
    let state = AppState::new(db_path.clone(), static_dir.clone(), access);
    let app = build_router(state.clone());

    // Background auto sync. It checks the setting on every tick.
    let background_state = state.clone();
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(15));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            handlers::auto_sync_tick(background_state.clone()).await;
        }
    });

    // Background backup. It checks hourly or daily on every tick.
    let backup_state = state.clone();
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(60));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        ticker.tick().await;
        loop {
            ticker.tick().await;
            handlers::auto_backup_tick(backup_state.clone()).await;
        }
    });

    let bind_addr: SocketAddr = match format!("{host}:{port}").parse() {
        Ok(addr) => addr,
        Err(_) => {
            eprintln!("Invalid host or port: {host}:{port}");
            std::process::exit(2);
        }
    };
    let listener = match tokio::net::TcpListener::bind(bind_addr).await {
        Ok(listener) => listener,
        Err(err) => {
            eprintln!("Could not listen on {bind_addr}: {err}");
            std::process::exit(1);
        }
    };

    println!();
    println!("  Tempo attendance server v{}", env!("CARGO_PKG_VERSION"));
    println!("  ------------------------------------------");
    if lan_enabled {
        if let Some(url) = urls.first() {
            println!("  Open on this PC:   http://127.0.0.1:{port}");
            println!("  Open on phone:     {url}   (same Wi-Fi)");
        }
    } else {
        println!("  Open on this PC:   http://127.0.0.1:{port}");
        println!("  Phone access:      off. Start with --lan to allow phones on the same Wi-Fi.");
    }
    println!("  Local database:    {}", db_path.display());
    println!("  ------------------------------------------");
    println!("  Press Ctrl+C to stop. Data stays on this PC.");
    println!();

    // Open the app in the default browser on Windows, so a double-click on the
    // exe is enough. Pass --no-open to turn this off.
    #[cfg(windows)]
    if open_browser {
        let target = urls
            .iter()
            .find(|url| url.contains("127.0.0.1"))
            .cloned()
            .unwrap_or_else(|| urls[0].clone());
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(350));
            let _ = std::process::Command::new("cmd")
                .args(["/C", "start", "", &target])
                .status();
        });
    }
    #[cfg(not(windows))]
    let _ = open_browser;

    let server = axum::serve(listener, app).with_graceful_shutdown(shutdown_signal());
    if let Err(err) = server.await {
        eprintln!("Server stopped with an error: {err}");
        std::process::exit(1);
    }
}
