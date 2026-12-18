@echo off
chcp 65001 >nul
title 正在启动 SPlayer-Tauri 桌面应用...
start "" "%~dp0src-tauri\target\release\splayer-tauri.exe"
exit
