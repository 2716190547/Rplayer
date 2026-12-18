@echo off
chcp 65001 >nul
title SPlayer-Tauri 桌面端联调启动中...
echo ======================================================
echo    SPlayer-Tauri 桌面客户端开发与调试模式启动
echo ======================================================
cd /d "%~dp0"

echo 正在启动 Tauri 桌面应用...
call npx tauri dev
pause
