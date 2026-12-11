//! Startup apps, switched on/off exactly the way Task Manager's Startup tab does it
//! (StartupApproved values for classic apps, the State value for Store app startup tasks).
//! Nothing is deleted, so every switch is fully reversible.

use crate::backend::{Backend, Result};
use crate::model::{Hive, RegPath, RegValue};

const HKCU_RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const HKLM_RUN: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
const HKLM_RUN32: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";
const TASKS: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData";

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// Classic Run-key entry; the switch lives in this StartupApproved value.
    Run { approved: RegPath },
    /// Store app startup task; the switch is the `State` value.
    Task { state: RegPath },
}

#[derive(Clone, Debug)]
pub struct StartupEntry {
    pub name: String,
    pub command: String,
    pub enabled: bool,
    pub source: Source,
    pub hint: Option<&'static str>,
    pub keep: bool,
}

/// Entries that must never be switched off from here.
fn is_protected(name: &str, command: &str) -> bool {
    let s = format!("{name} {command}").to_ascii_lowercase();
    s.contains("securityhealth") || s.contains("windowsdefender") || s.contains("msmpeng")
}

/// (pattern, keep?, hint)
const HINTS: &[(&str, bool, &str)] = &[
    ("onedrive", false, "Safe to turn off. Your files sync when you open OneDrive yourself."),
    ("teams", false, "Safe to turn off. Teams starts when you open it."),
    ("msedge", false, "Safe to turn off. Edge opens normally when you click it."),
    ("awc.exe", false, "Acer Configuration Manager: not needed, safe to turn off."),
    ("configuration manager", false, "Acer Configuration Manager: not needed, safe to turn off."),
    ("jumpstart", false, "Acer promotional app: safe to turn off."),
    ("norton", false, "Antivirus trial. Better to uninstall it (Bloat programs); Defender takes over."),
    ("mcafee", false, "Antivirus trial. Better to uninstall it (Bloat programs); Defender takes over."),
    ("spotify", false, "Safe to turn off."),
    ("discord", false, "Safe to turn off."),
    ("steam", false, "Safe to turn off."),
    ("epicgames", false, "Safe to turn off."),
    ("yourphone", false, "Phone Link: safe to turn off if you don't use it."),
    ("phoneexperiencehost", false, "Phone Link: safe to turn off if you don't use it."),
    ("acersense", true, "Keep: controls Acer's performance/fan modes."),
    ("travelmatesense", true, "Keep: controls Acer's performance/fan modes."),
    ("quickaccess", true, "Keep: Acer Quick Access controls performance and keyboard settings."),
    ("quick access", true, "Keep: Acer Quick Access controls performance and keyboard settings."),
    ("rtkaud", true, "Keep: Realtek audio."),
    ("realtek", true, "Keep: Realtek audio."),
    ("synaptics", true, "Keep: touchpad driver."),
    ("etdctrl", true, "Keep: touchpad driver."),
    ("elan", true, "Keep: touchpad driver."),
    ("igfx", true, "Keep: Intel graphics."),
    ("intel", true, "Intel driver helper: keep unless you know what it does."),
    ("amd", true, "AMD driver helper: keep unless you know what it does."),
];

fn hint_for(name: &str, command: &str) -> (Option<&'static str>, bool) {
    let s = format!("{name} {command}").to_ascii_lowercase();
    HINTS.iter().find(|(p, _, _)| s.contains(p)).map(|(_, keep, h)| (Some(*h), *keep)).unwrap_or((None, false))
}

fn run_enabled(v: Option<RegValue>) -> bool {
    match v {
        Some(RegValue::Binary(b)) if !b.is_empty() => b[0] & 1 == 0,
        _ => true, // no StartupApproved value = enabled
    }
}

fn filetime_now() -> [u8; 8] {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    ((secs + 11_644_473_600) * 10_000_000).to_le_bytes()
}

pub fn scan(b: &dyn Backend) -> Vec<StartupEntry> {
    let mut out = Vec::new();
    for (hive, run, approved) in [
        (Hive::Hkcu, HKCU_RUN, format!(r"{APPROVED}\Run")),
        (Hive::Hklm, HKLM_RUN, format!(r"{APPROVED}\Run")),
        (Hive::Hklm, HKLM_RUN32, format!(r"{APPROVED}\Run32")),
    ] {
        for (name, value) in b.reg_values(hive, run) {
            let command = match value {
                RegValue::Sz(s) => s,
                _ => continue,
            };
            if is_protected(&name, &command) {
                continue;
            }
            let approved = RegPath::new(hive, &approved, &name);
            let enabled = run_enabled(b.reg_get(&approved));
            let (hint, keep) = hint_for(&name, &command);
            out.push(StartupEntry { name, command, enabled, source: Source::Run { approved }, hint, keep });
        }
    }
    for pkg in b.reg_subkeys(Hive::Hkcu, TASKS) {
        let pkg_key = format!(r"{TASKS}\{pkg}");
        for task in b.reg_subkeys(Hive::Hkcu, &pkg_key) {
            let state = RegPath::new(Hive::Hkcu, &format!(r"{pkg_key}\{task}"), "State");
            if let Some(RegValue::Dword(v)) = b.reg_get(&state) {
                let name = pkg.split('_').next().unwrap_or(&pkg).to_string();
                let (hint, keep) = hint_for(&name, &task);
                out.push(StartupEntry {
                    name,
                    command: format!("Store app startup task: {task}"),
                    enabled: v == 2 || v == 4,
                    source: Source::Task { state },
                    hint,
                    keep,
                });
            }
        }
    }
    out.sort_by_key(|e| e.name.to_ascii_lowercase());
    out
}

pub fn set_enabled(b: &mut dyn Backend, e: &StartupEntry, enabled: bool) -> Result<()> {
    match &e.source {
        Source::Run { approved } => {
            let mut bytes = vec![if enabled { 2 } else { 3 }, 0, 0, 0];
            bytes.extend_from_slice(&if enabled { [0; 8] } else { filetime_now() });
            b.reg_set(approved, &RegValue::Binary(bytes))
        }
        // 2 = enabled, 1 = disabled by the user (same as Settings > Apps > Startup).
        Source::Task { state } => b.reg_set(state, &RegValue::Dword(if enabled { 2 } else { 1 })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::mock::MockBackend;

    #[test]
    fn toggles_run_entries_and_hides_security() {
        let mut m = MockBackend::demo();
        let list = scan(&m);
        assert!(list.iter().all(|e| !e.name.to_ascii_lowercase().contains("securityhealth")));
        let od = list.iter().find(|e| e.name == "onedrive").unwrap().clone();
        assert!(od.enabled);
        set_enabled(&mut m, &od, false).unwrap();
        assert!(!scan(&m).iter().find(|e| e.name == "onedrive").unwrap().enabled);
        set_enabled(&mut m, &od, true).unwrap();
        assert!(scan(&m).iter().find(|e| e.name == "onedrive").unwrap().enabled);
    }

    #[test]
    fn store_startup_tasks() {
        let mut m = MockBackend::demo();
        let p = RegPath::new(Hive::Hkcu, &format!(r"{TASKS}\MSTeams_8wekyb3d8bbwe\TeamsTfwStartupTask"), "State");
        m.reg_set(&p, &RegValue::Dword(2)).unwrap();
        let e = scan(&m).into_iter().find(|e| e.name.eq_ignore_ascii_case("MSTeams")).unwrap();
        assert!(e.enabled);
        set_enabled(&mut m, &e, false).unwrap();
        assert_eq!(m.reg_get(&p), Some(RegValue::Dword(1)));
    }
}
