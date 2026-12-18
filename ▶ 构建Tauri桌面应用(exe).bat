@echo off
chcp 65001 >nul
title 正在构建 SPlayer-Tauri 桌面安装包 (.exe)...
echo ======================================================
echo    正在构建 SPlayer-Tauri 桌面应用 (Tauri 2 + UNM)
echo ======================================================
cd /d "%~dp0"

echo [1/2] 正在编译前端资源...
call npm run build
if %errorlevel% neq 0 (
    echo [错误] 前端构建失败，请检查报错。
    pause
    exit /b %errorlevel%
)

echo [2/2] 正在构建 Tauri Rust 桌面可执行文件...
call npx tauri build --no-bundle
if %errorlevel% neq 0 (
    echo [错误] Tauri 构建失败。
    pause
    exit /b %errorlevel%
)

echo.
echo ======================================================
echo  🎉 构建成功！可执行文件已生成在：
echo  src-tauri\target\release\splayer-tauri.exe
echo ======================================================
pause
