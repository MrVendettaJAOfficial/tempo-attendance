@echo off
title Tempo Attendance (phone access)
cd /d "%~dp0"
Tempo-Attendance.exe --lan
echo.
echo Tempo stopped.
pause
