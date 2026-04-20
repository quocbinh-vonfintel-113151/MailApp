---
description: Copy the Claude-sandbox MailApp DB over the real %APPDATA% DB when they've diverged
allowed-tools: Bash
---

## Goal

Recover from the "installed release shows no accounts" symptom caused by Claude's sandbox overlay.

The real DB lives at:
```
C:\Users\<user>\AppData\Roaming\com.mailapp.app\mailapp.db
```

The sandbox overlay lives at:
```
C:\Users\<user>\AppData\Local\Packages\Claude_<id>\LocalCache\Roaming\com.mailapp.app\mailapp.db
```

If the sandbox overlay has more data (larger size, more recent mtime), copy it over the real DB so the installed release build can see it.

## Steps

1. **Kill any running `mailapp.exe`** (so no file lock on the target DB):
   ```
   taskkill //IM mailapp.exe //F
   ```
   Run with `dangerouslyDisableSandbox: true`.

2. **Find the Claude package path.** It's under `%LOCALAPPDATA%\Packages\Claude_*`. List candidates:
   ```
   pwsh -NoProfile -Command "Get-ChildItem '$env:LOCALAPPDATA\Packages' -Directory -Filter 'Claude_*' | Select-Object -ExpandProperty FullName"
   ```

3. **Compare sizes.** Stat both files (sandbox + real) via PowerShell with `dangerouslyDisableSandbox: true` so sizes are read honestly. If the sandbox is empty or smaller than real, abort — the user would lose data. Only proceed when sandbox is strictly larger.

4. **Copy sandbox → real:**
   ```
   pwsh -NoProfile -Command "Copy-Item '<sandbox-path>' '$env:APPDATA\com.mailapp.app\mailapp.db' -Force"
   ```
   Run with `dangerouslyDisableSandbox: true` so the copy writes to the real path (not the sandbox overlay).

5. **Confirm** the real DB's new size matches the sandbox source and report the new `accounts`/`messages` row counts.

## Safety

- Never copy if the sandbox DB is empty or smaller than real — that'd be a data wipe.
- Optionally back up the real DB first to `%APPDATA%\com.mailapp.app\mailapp.db.before-sync-<timestamp>`.
- OAuth tokens in Windows Credential Manager are NOT affected by this and don't need syncing.
