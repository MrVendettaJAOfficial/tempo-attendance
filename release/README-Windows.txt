Tempo Attendance - Windows (64-bit)
===================================

Files
-----
Tempo-Attendance.exe        The app. The web interface is built into this file.
Start Tempo for phone.bat   Starts the app so phones on the same Wi-Fi can use it.
README-Windows.txt          This file.

Start on this PC
----------------
1. Put this folder on a disk you can write to, for example C:\Tempo.
2. Double-click Tempo-Attendance.exe.
3. A console window opens. Your browser opens http://127.0.0.1:3000.
4. Keep the console window open while you use Tempo.
   Press Ctrl+C or close the window to stop Tempo.

Your data
---------
All data is saved in one local file: data\tempo.db, inside the data folder
next to the exe. Nothing is sent to a cloud service.

To back up: stop Tempo, copy the data folder to a safe place, then start Tempo again.

Use on a phone (same Wi-Fi)
---------------------------
1. Double-click "Start Tempo for phone.bat".
   If Windows asks about the firewall, allow access on private networks.
2. The console window shows "Open on phone: http://<address>:3000".
3. Open that address in the phone browser.

To use the phone mode from a command line: Tempo-Attendance.exe --lan

Options
-------
Tempo-Attendance.exe --lan                 Allow phones on the same Wi-Fi.
Tempo-Attendance.exe --no-open             Do not open the browser at startup.
Tempo-Attendance.exe --port 4000           Use another port.
Tempo-Attendance.exe --data-dir D:\TempoData   Keep the database in another folder.
Tempo-Attendance.exe --help                List all options.

Notes
-----
- Needs 64-bit Windows 10 or 11.
- The exe is not code-signed. If Windows SmartScreen shows a warning, choose
  "More info", then "Run anyway".
- The exe does not need Node.js, Rust, or the dist folder.
