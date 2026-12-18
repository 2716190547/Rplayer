@echo off
chcp 65001 >nul
title SPlayer-Tauri 开发预览
echo ======================================================
echo    正在启动 SPlayer-Tauri 界面预览 (Vite + Vue 3)
echo ======================================================
echo.
cd /d "%~dp0"
call pnpm dev
pause
