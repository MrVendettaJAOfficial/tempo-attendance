# Tempo Attendance

Local-first attendance tracker for ZKTeco terminals. Run it on one PC; phones on the same Wi-Fi can open it too.

## What it does

- **Employees** — add, edit, deactivate staff (PIN, name, role, department, pay rates)
- **Shifts & roster** — assign shifts per employee, recurring by day or one-off dates
- **Attendance** — view daily check-in/check-out, late/early/incomplete status, manual punches
- **Device sync** — pull users and punches from a ZKTeco terminal over the network
- **Reports & payroll** — monthly attendance summary and worked/overtime pay
- **Leave & holidays** — leave types, requests with approval, holiday calendar
- **Backups** — automatic or manual SQLite backups, restore from any saved file
- **Admin** — password + 2FA login, multiple admin users with roles, audit log

## Tech stack

- **Backend:** Rust + Axum, SQLite (local file), ZKTeco terminal protocol
- **Frontend:** React + Vite, served from the Rust binary (no separate web server)
- **Auth:** PBKDF2 password hashing + TOTP 2FA (authenticator app)

## Run it

### Prebuilt (Windows)

Double-click `release/Tempo-Attendance.exe`.  
Phones on the same Wi-Fi: start with `--lan`:

```
Tempo-Attendance.exe --lan
```

### From source

```bash
# Backend
cargo run --release

# Frontend (dev)
npm run dev:web

# Build everything
npm run build
```

### CLI options

```
--lan             Allow phones on your Wi-Fi (binds 0.0.0.0)
--host <addr>     Address to bind (default 127.0.0.1)
--port <port>     Port to listen on (default 3000)
--data-dir <path> Folder for the local database (default ./data)
--no-open         Don't open the browser at startup
--reset-admin     Remove admin password and 2FA to set up again
```

Data stays on your PC in `data/tempo.db`. Nothing is sent to the cloud.

## First start

1. Open the app — it creates an admin account
2. Set a password and scan the 2FA secret with your authenticator app
3. Add your ZKTeco terminal IP in Device settings
4. Add employees or sync them from the terminal
5. Run a sync to pull punches

## Project layout

```
src/          Rust backend (Axum handlers, DB, auth, device sync, export)
web/          React + Vite frontend
release/      Prebuilt Windows executable
data/         Local SQLite database (created on first run)
```

## License

MIT