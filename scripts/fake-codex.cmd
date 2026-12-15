@echo off
rem Windows launcher for LIMITA_CODEX_CLI in demo mode.
if not "%LIMITA_FAKE_PROVIDERS%"=="1" exit /b 2
if not "%~1"=="app-server" exit /b 2
python -I -B "%~dp0fake-api.py" app-server
