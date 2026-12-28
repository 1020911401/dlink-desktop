@echo off
chcp 65001 >nul
rem 双击：把车机安装包推到已插在电脑上的手机（手机需开 USB 调试并点「允许」）
"C:\Program Files\Git\bin\bash.exe" -lc "cd /c/Users/z/projects/dlink-desktop && bash scripts/push_to_phone.sh %*"
echo.
pause
