@echo off
cd /d "%~dp0..\dados"
if not exist orion.pid (
    echo O Mintaka nao esta aberto.
    timeout /t 3 >nul
    exit /b
)
set /p PID=<orion.pid
taskkill /PID %PID% /F >nul 2>&1
del orion.pid >nul 2>&1
echo Mintaka encerrado.
timeout /t 2 >nul
