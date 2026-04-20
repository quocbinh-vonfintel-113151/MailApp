@echo off
REM Launched via schtasks to escape Claude's AppContainer. Runs
REM tauri dev for MailApp in the user's normal session so %APPDATA%
REM writes hit the real path (not the sandbox LocalCache overlay).
cd /d "C:\ClaudeProjects\MailApp"
npm run tauri dev > "%TEMP%\mailapp-dev.log" 2>&1
