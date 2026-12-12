# CBK Low End Optimizer

[![Download for Windows 11](https://img.shields.io/badge/Download-cbk--optimizer.exe-2ea44f?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/chrobakcik/cbklowendoptimizer/raw/main/bin/cbk-optimizer.exe)

Windows 11 (64-bit), 4 MB, no install. Right-click the file and choose *Run as administrator*. Windows SmartScreen may warn because the exe isn't code-signed: choose *More info*, then *Run anyway*. Not yet tested on real hardware, so create a restore point first (the app has a button for it).

A small Windows 11 app (Rust + egui, one 4 MB `.exe`, no install) with an on/off switch for each extra Windows 11 runs that a low-end laptop doesn't need. It was built with the Acer TravelMate P2 16 in mind.

**Every switch can be flipped back.** Before the app changes anything, it saves the original value to `C:\ProgramData\CBKOptimizer\backup.json`. Switching a feature back on restores exactly what Windows had. The one exception is removed Store apps, which you get back from the Microsoft Store.

## What's in it

| Page | What it does |
|---|---|
| Health check | Shows the last boot time (Windows' Event ID 100), so you can compare before and after a change. Checks your Windows build. 26H2 (build 26300.9818+) saved about 1.3–1.7 GB of RAM at idle in an 8 GB test. Also detects a **single RAM stick** (half-speed memory) and names the exact module to add. |
| Cool mode | Turbo boost off, separately on battery and when plugged in. This is the biggest heat and fan-noise reduction. |
| AI & web extras | Widgets, Copilot, Recall, AI Fabric service, Edge startup boost, Edge background running, Edge idle-tab sleeping, Edge memory limit, Bing in Start search |
| Ads, tips & tracking | Suggestions and ads, optional diagnostic data, DiagTrack, sharing updates with other PCs (Delivery Optimization) |
| Visual effects | Transparency, animations |
| Gaming extras | Background game recording, Game Mode, timer resolution, HAGS, Nagle, background CPU share, network throttling, foreground priority, CPU minimum state and energy preference when plugged in |
| Background services | SysMain, Print Spooler, offline maps, Store apps running in the background, Intel Dynamic Tuning service |
| Security trade-offs | Memory Integrity (asks for confirmation; not recommended), Defender skipping folders you list on that page (your own game folders only) |
| Startup & boot | Fast Startup, startup-app delay after sign-in, boot animation |
| Memory (RAM) | Memory compression, pagefile, standby-memory clearing (a scheduled task). Evidence says both hurt low-RAM PCs; they are here to test and undo |
| Disk (NTFS) | Last-access time stamps, 8.3 short names, NTFS memory pool |
| Preinstalled apps | One switch per removable Store app. Only apps actually installed are shown. |
| Startup apps | Same switch as Task Manager's Startup tab. Marks what to keep (AcerSense, audio, touchpad). |
| Bloat programs | Finds Acer Jumpstart, Configuration Manager, Norton/McAfee trials and similar, and opens their uninstallers |
| Never touched | Danger zone: the things Windows needs, behind a double confirmation (see below) |

Badges: **SAFE** means no loss of OS function, and these are what *Turn off all safe extras* applies. **TRADE-OFF** means it costs speed, security, battery or convenience. The card says exactly what you give up, and you always choose these yourself. **DANGEROUS** is the danger zone below. **UNVERIFIED** in a description means nothing was measured for that tweak (research, Dec 2026); test it on your PC. **community-tested** means the registry value comes from widely used debloat tools rather than Microsoft documentation.

## The "Never touched" page (danger zone)

Windows Update, BITS, Windows Modules Installer, Firewall, Defender's engine, Windows Search, Windows Hello/PIN services and the Microsoft Store can be switched off from this page, but each one is marked **DANGEROUS**, states what you give up, and asks **twice** (the second screen needs a tick box before the button unlocks). The one-click "Turn off all safe extras" never touches them. Windows may still refuse some of them (Defender and the Firewall are protected), and then you just see an error. A removed Microsoft Store cannot be reinstalled without resetting Windows.

Still locked, with no switch at all, because a confirmation screen can't undo a Windows that won't start: Plug and Play, WMI, Themes and the Start menu services, the framework packages and the Edge WebView2 Runtime.

## Using it

1. Run `cbk-optimizer.exe` and accept the admin prompt. Windows SmartScreen may warn because the exe isn't code-signed: choose *More info → Run anyway*.
2. Click **Create restore point**.
3. Click **Turn off all safe extras**, then choose apps, startup items and Cool mode yourself.
4. Restart the laptop.

## Building

On Windows with Rust installed:

```
cargo build --release
```

The exe ends up in `target\release\cbk-optimizer.exe`. `cargo test` runs the logic tests against an in-memory mock of Windows. On Linux, `cargo run` opens the UI in preview mode with fake data.

Cross-compiling from Linux (needs `mingw-w64` and the `x86_64-pc-windows-gnu` target):

```
cargo build --release --target x86_64-pc-windows-gnu
```

## Code map

- `src/catalog.rs`: every switch, with its exact registry, service, power or package change
- `src/engine.rs`: state detection, backup and exact restore, "apply safe" and "undo everything"
- `src/backend/windows.rs`: the real Windows calls (`winreg`, `powercfg`, PowerShell 5.1); `mock.rs` is the test double
- `src/startup.rs`, `src/programs.rs`, `src/diag.rs`: startup apps, bloat finder, health check
- `src/app.rs`: the UI
