//! The real Windows backend: registry through `winreg`, everything else through the
//! built-in `powercfg`, `sc` and Windows PowerShell 5.1 (always present on Windows 11).

use super::{Backend, Result, parse_powercfg};
use crate::model::{Hive, RegPath, RegValue, start};
use std::os::windows::process::CommandExt;
use std::process::Command;
use winreg::RegKey;
use winreg::enums::*;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const STANDBY_TASK: &str = "CBKClearStandby";

/// Empties the standby list (what the Sysinternals RAMMap "Empty Standby List" command does).
const STANDBY_SCRIPT: &str = r#"Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class CbkMem {
    [DllImport("ntdll.dll")] public static extern int NtSetSystemInformation(int infoClass, IntPtr info, int length);
    [DllImport("ntdll.dll")] public static extern int RtlAdjustPrivilege(int privilege, bool enable, bool currentThread, out bool wasEnabled);
}
"@
$was = $false
[void][CbkMem]::RtlAdjustPrivilege(13, $true, $false, [ref]$was)
$p = [Runtime.InteropServices.Marshal]::AllocHGlobal(4)
[Runtime.InteropServices.Marshal]::WriteInt32($p, 4)
[void][CbkMem]::NtSetSystemInformation(80, $p, 4)
[Runtime.InteropServices.Marshal]::FreeHGlobal($p)
"#;

pub struct WindowsBackend;

impl WindowsBackend {
    pub fn new() -> Self {
        WindowsBackend
    }
}

fn root(h: Hive) -> RegKey {
    match h {
        Hive::Hklm => RegKey::predef(HKEY_LOCAL_MACHINE),
        Hive::Hkcu => RegKey::predef(HKEY_CURRENT_USER),
    }
}

fn convert(v: &winreg::RegValue) -> Option<RegValue> {
    let b: Vec<u8> = v.bytes.to_vec();
    match v.vtype {
        REG_DWORD if b.len() >= 4 => Some(RegValue::Dword(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))),
        REG_SZ | REG_EXPAND_SZ => {
            let wide: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            let s = String::from_utf16_lossy(&wide);
            Some(RegValue::Sz(s.trim_end_matches('\0').to_string()))
        }
        REG_MULTI_SZ => {
            let wide: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            let items = String::from_utf16_lossy(&wide)
                .split('\0')
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .collect();
            Some(RegValue::MultiSz(items))
        }
        REG_BINARY => Some(RegValue::Binary(b)),
        _ => None,
    }
}

/// Run a program hidden and return stdout. Fails on non-zero exit.
fn run(program: &str, args: &[&str]) -> Result<String> {
    let out = Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("could not run {program}: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    if out.status.success() {
        Ok(stdout)
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr);
        Err(format!("{program} failed: {}{}", stdout.trim(), stderr.trim()))
    }
}

fn powershell(script: &str) -> Result<String> {
    let full = format!(
        "$ProgressPreference='SilentlyContinue'; [Console]::OutputEncoding=[Text.Encoding]::UTF8; {script}"
    );
    run("powershell.exe", &["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &full])
}

fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

impl Backend for WindowsBackend {
    fn reg_get(&self, path: &RegPath) -> Option<RegValue> {
        let key = root(path.hive).open_subkey_with_flags(&path.key, KEY_READ).ok()?;
        let raw = key.get_raw_value(&path.name).ok()?;
        convert(&raw)
    }

    fn reg_set(&mut self, path: &RegPath, value: &RegValue) -> Result<()> {
        let (key, _) = root(path.hive)
            .create_subkey(&path.key)
            .map_err(|e| format!("can't open {}: {e}", path.display()))?;
        let r = match value {
            RegValue::Dword(d) => key.set_value(&path.name, d),
            RegValue::Sz(s) => key.set_value(&path.name, s),
            RegValue::MultiSz(items) => {
                // Each string ends in a null, and the list ends in an extra null.
                let mut wide: Vec<u16> = Vec::new();
                for i in items {
                    wide.extend(i.encode_utf16());
                    wide.push(0);
                }
                wide.push(0);
                if items.is_empty() {
                    wide.push(0);
                }
                let bytes: Vec<u8> = wide.iter().flat_map(|w| w.to_le_bytes()).collect();
                key.set_raw_value(&path.name, &winreg::RegValue { bytes: bytes.into(), vtype: REG_MULTI_SZ })
            }
            RegValue::Binary(b) => key.set_raw_value(
                &path.name,
                &winreg::RegValue { bytes: b.clone().into(), vtype: REG_BINARY },
            ),
        };
        r.map_err(|e| format!("can't write {}: {e}", path.display()))
    }

    fn reg_delete(&mut self, path: &RegPath) -> Result<()> {
        match root(path.hive).open_subkey_with_flags(&path.key, KEY_ALL_ACCESS) {
            Ok(key) => match key.delete_value(&path.name) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(format!("can't delete {}: {e}", path.display())),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("can't open {}: {e}", path.display())),
        }
    }

    fn reg_values(&self, hive: Hive, key: &str) -> Vec<(String, RegValue)> {
        let Ok(k) = root(hive).open_subkey_with_flags(key, KEY_READ) else { return vec![] };
        k.enum_values()
            .filter_map(|r| r.ok())
            .filter_map(|(n, v)| convert(&v).map(|c| (n, c)))
            .collect()
    }

    fn reg_subkeys(&self, hive: Hive, key: &str) -> Vec<String> {
        let Ok(k) = root(hive).open_subkey_with_flags(key, KEY_READ) else { return vec![] };
        k.enum_keys().filter_map(|r| r.ok()).collect()
    }

    fn service_start(&self, name: &str) -> Option<u32> {
        let key = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags(format!(r"SYSTEM\CurrentControlSet\Services\{name}"), KEY_READ)
            .ok()?;
        key.get_value::<u32, _>("Start").ok()
    }

    fn set_service_start(&mut self, name: &str, start_type: u32) -> Result<()> {
        // Writing the Start value directly keeps "Automatic (Delayed Start)" intact on restore,
        // which `sc config start= auto` would reset.
        let key = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags(format!(r"SYSTEM\CurrentControlSet\Services\{name}"), KEY_SET_VALUE)
            .map_err(|e| format!("can't open service {name}: {e}"))?;
        key.set_value("Start", &start_type).map_err(|e| format!("can't change service {name}: {e}"))?;
        // Stop it now if it was disabled, start it again if it was restored to automatic.
        if start_type == start::DISABLED {
            let _ = run("sc.exe", &["stop", name]);
        } else if start_type == start::AUTO {
            let _ = run("sc.exe", &["start", name]);
        }
        Ok(())
    }

    fn appx_installed(&mut self) -> Vec<String> {
        // Packages installed for any user, plus provisioned ones (installed for new users),
        // excluding anything Windows marks NonRemovable.
        let script = "$a = @(Get-AppxPackage -AllUsers | Where-Object { -not $_.NonRemovable } | ForEach-Object Name); \
                      $p = @(Get-AppxProvisionedPackage -Online | ForEach-Object DisplayName); \
                      ($a + $p) | Sort-Object -Unique";
        powershell(script)
            .map(|s| s.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect())
            .unwrap_or_default()
    }

    fn appx_remove(&mut self, package: &str) -> Result<()> {
        let n = ps_quote(package);
        let script = format!(
            "$n = {n}; \
             Get-AppxPackage -AllUsers -Name $n | Where-Object {{ -not $_.NonRemovable }} | Remove-AppxPackage -AllUsers -ErrorAction SilentlyContinue; \
             Get-AppxPackage -Name $n | Remove-AppxPackage -ErrorAction SilentlyContinue; \
             Get-AppxProvisionedPackage -Online | Where-Object DisplayName -eq $n | Remove-AppxProvisionedPackage -Online -ErrorAction SilentlyContinue | Out-Null; \
             if (Get-AppxPackage -Name $n) {{ 'STILL_INSTALLED' }}"
        );
        let out = powershell(&script)?;
        if out.contains("STILL_INSTALLED") {
            Err(format!("Windows would not remove {package}"))
        } else {
            Ok(())
        }
    }

    fn power_get(&self, setting: &str) -> Option<(u32, u32)> {
        let out = run("powercfg.exe", &["/qh", "SCHEME_CURRENT", crate::model::power::SUB_PROCESSOR, setting]).ok()?;
        parse_powercfg(&out)
    }

    fn power_set(&mut self, setting: &str, ac: Option<u32>, dc: Option<u32>) -> Result<()> {
        let sub = crate::model::power::SUB_PROCESSOR;
        if let Some(v) = ac {
            run("powercfg.exe", &["/setacvalueindex", "SCHEME_CURRENT", sub, setting, &v.to_string()])?;
        }
        if let Some(v) = dc {
            run("powercfg.exe", &["/setdcvalueindex", "SCHEME_CURRENT", sub, setting, &v.to_string()])?;
        }
        run("powercfg.exe", &["/setactive", "SCHEME_CURRENT"])?;
        Ok(())
    }

    fn mem_compression_get(&self) -> Option<bool> {
        let out = powershell("(Get-MMAgent).MemoryCompression").ok()?;
        match out.trim().to_ascii_lowercase().as_str() {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        }
    }

    fn mem_compression_set(&mut self, enabled: bool) -> Result<()> {
        let cmd = if enabled { "Enable-MMAgent -MemoryCompression" } else { "Disable-MMAgent -MemoryCompression" };
        powershell(cmd).map(|_| ())
    }

    fn bcd_get(&self, element: &str) -> Option<bool> {
        let out = run("bcdedit.exe", &["/enum", "{current}"]).ok()?;
        Some(out.lines().any(|l| l.split_whitespace().next().is_some_and(|w| w.eq_ignore_ascii_case(element))))
    }

    fn bcd_set(&mut self, element: &str, on: bool) -> Result<()> {
        if on {
            run("bcdedit.exe", &["/set", "{current}", element, "yes"]).map(|_| ())
        } else if self.bcd_get(element) == Some(false) {
            Ok(()) // already absent
        } else {
            run("bcdedit.exe", &["/deletevalue", "{current}", element]).map(|_| ())
        }
    }

    fn standby_task_get(&self) -> Option<bool> {
        Some(run("schtasks.exe", &["/Query", "/TN", STANDBY_TASK]).is_ok())
    }

    fn standby_task_set(&mut self, enabled: bool) -> Result<()> {
        let dir = self.data_dir();
        let script = dir.join("clear-standby.ps1");
        if enabled {
            std::fs::create_dir_all(&dir).map_err(|e| format!("can't create {}: {e}", dir.display()))?;
            std::fs::write(&script, STANDBY_SCRIPT).map_err(|e| format!("can't write {}: {e}", script.display()))?;
            let file = script.display().to_string();
            let file_arg = if file.contains(' ') { format!("\"{file}\"") } else { file };
            let tr = format!("powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File {file_arg}");
            run(
                "schtasks.exe",
                &["/Create", "/F", "/TN", STANDBY_TASK, "/SC", "MINUTE", "/MO", "5", "/RU", "SYSTEM", "/RL", "HIGHEST", "/TR", &tr],
            )
            .map(|_| ())
        } else {
            let r = run("schtasks.exe", &["/Delete", "/F", "/TN", STANDBY_TASK]).map(|_| ());
            let _ = std::fs::remove_file(&script);
            r
        }
    }

    fn defender_exclusions_get(&self) -> Option<Vec<String>> {
        let out = powershell("$p = Get-MpPreference -ErrorAction Stop; @($p.ExclusionPath) | ForEach-Object { $_ }").ok()?;
        Some(
            out.lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty() && !l.starts_with("N/A"))
                .collect(),
        )
    }

    fn defender_exclusion_add(&mut self, path: &str) -> Result<()> {
        powershell(&format!("Add-MpPreference -ExclusionPath {} -ErrorAction Stop", ps_quote(path)))
            .map(|_| ())
            .map_err(|e| format!("{e} (Tamper Protection or another antivirus can block this)"))
    }

    fn defender_exclusion_remove(&mut self, path: &str) -> Result<()> {
        powershell(&format!("Remove-MpPreference -ExclusionPath {} -ErrorAction Stop", ps_quote(path))).map(|_| ())
    }

    fn last_boot_ms(&self) -> Option<u64> {
        let out = powershell(
            "$e = Get-WinEvent -FilterHashtable @{LogName='Microsoft-Windows-Diagnostics-Performance/Operational'; Id=100} -MaxEvents 1 -ErrorAction Stop; \
             $x = [xml]$e.ToXml(); ($x.Event.EventData.Data | Where-Object Name -eq 'BootTime').'#text'",
        )
        .ok()?;
        out.trim().parse::<u64>().ok()
    }

    fn run_uninstaller(&mut self, command: &str) -> Result<()> {
        Command::new("cmd.exe")
            .raw_arg(format!("/C \"{command}\""))
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("could not start the uninstaller: {e}"))
    }

    fn create_restore_point(&mut self) -> Result<String> {
        let out = powershell(
            "try { Enable-ComputerRestore -Drive \"$env:SystemDrive\\\" -ErrorAction Stop; \
                   Checkpoint-Computer -Description 'CBK Low End Optimizer' -RestorePointType MODIFY_SETTINGS -WarningVariable w -ErrorAction Stop; \
                   if ($w) { 'WARN ' + $w } else { 'OK' } } catch { 'ERR ' + $_.Exception.Message }",
        )?;
        let out = out.trim();
        if out == "OK" {
            Ok("Restore point created.".into())
        } else if let Some(w) = out.strip_prefix("WARN ") {
            Ok(format!("Windows skipped the restore point: {w} (Windows allows one every 24 hours.)"))
        } else {
            Err(out.trim_start_matches("ERR ").to_string())
        }
    }

    fn diagnostics_json(&mut self) -> Result<String> {
        powershell(
            "$cs = Get-CimInstance Win32_ComputerSystem; $os = Get-CimInstance Win32_OperatingSystem; \
             $cv = Get-ItemProperty 'HKLM:\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion'; \
             $mods = @(Get-CimInstance Win32_PhysicalMemory | ForEach-Object { [pscustomobject]@{ CapacityMB = [int64]($_.Capacity / 1MB); Speed = [int]$_.Speed; Type = [int]$_.SMBIOSMemoryType; Locator = [string]$_.DeviceLocator } }); \
             $slots = (Get-CimInstance Win32_PhysicalMemoryArray | Measure-Object -Property MemoryDevices -Sum).Sum; \
             $gpu = (Get-CimInstance Win32_VideoController | Select-Object -First 1).Name; \
             [pscustomobject]@{ Model = (\"$($cs.Manufacturer) $($cs.Model)\").Trim(); Build = [string]$cv.CurrentBuild; Ubr = [int]$cv.UBR; DisplayVersion = [string]$cv.DisplayVersion; \
               TotalMB = [int64]($os.TotalVisibleMemorySize / 1KB); FreeMB = [int64]($os.FreePhysicalMemory / 1KB); Modules = $mods; Slots = [int]$slots; Gpu = [string]$gpu } | ConvertTo-Json -Depth 4 -Compress",
        )
    }

    fn open_uri(&mut self, uri: &str) -> Result<()> {
        Command::new("explorer.exe").arg(uri).spawn().map(|_| ()).map_err(|e| e.to_string())
    }

    fn data_dir(&self) -> std::path::PathBuf {
        let base = std::env::var_os("ProgramData").map(std::path::PathBuf::from).unwrap_or_else(|| r"C:\ProgramData".into());
        base.join("CBKOptimizer")
    }

    fn is_admin(&self) -> bool {
        // Only administrators can open the services key for writing.
        RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags(r"SYSTEM\CurrentControlSet\Services", KEY_SET_VALUE)
            .is_ok()
    }
}
