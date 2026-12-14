@echo off
chcp 65001 >nul
title Mintaka - modo terminal
cd /d "%~dp0"
call achar_python.bat || exit /b 1
cd /d "%~dp0..\app"
"%PYEXE%" jarvis.py
pause
