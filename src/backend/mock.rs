//! In-memory backend for tests and for previewing the UI on non-Windows systems.

use super::{Backend, Result};
use crate::model::{Hive, RegPath, RegValue, start};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct MockBackend {
    pub reg: BTreeMap<(Hive, String, String), RegValue>,
    /// Keys that exist even with no values (for subkey listing).
    pub keys: BTreeSet<(Hive, String)>,
    pub services: BTreeMap<String, u32>,
    pub appx: BTreeSet<String>,
    pub power: BTreeMap<String, (u32, u32)>,
    pub mem_compression: Option<bool>,
    pub bcd: BTreeSet<String>,
    pub standby_task: bool,
    pub defender: Option<Vec<String>>,
    pub boot_ms: Option<u64>,
    pub log: Vec<String>,
    pub data_dir: std::path::PathBuf,
}

fn k(p: &RegPath) -> (Hive, String, String) {
    (p.hive, p.key.to_ascii_lowercase(), p.name.to_ascii_lowercase())
}

impl MockBackend {
    pub fn new(data_dir: std::path::PathBuf) -> Self {
        Self { data_dir, ..Default::default() }
    }

    /// A plausible stock Windows 11 laptop, for UI previews.
    pub fn demo() -> Self {
        let mut m = Self::new(std::env::temp_dir().join("cbk-optimizer-demo"));
        for s in ["SysMain", "DiagTrack", "Spooler", "MapsBroker", "WSAIFabricSvc", "wuauserv", "BITS", "TrustedInstaller", "MpsSvc", "WinDefend", "WSearch", "NgcSvc", "NgcCtnrSvc"] {
            m.services.insert(s.into(), start::AUTO);
        }
        for p in [
            "Microsoft.Copilot", "Microsoft.WindowsStore", "Microsoft.BingNews", "Microsoft.BingWeather", "Microsoft.Getstarted",
            "Microsoft.GetHelp", "Microsoft.MicrosoftSolitaireCollection", "Microsoft.OutlookForWindows",
            "MSTeams", "Microsoft.YourPhone", "Clipchamp.Clipchamp", "Microsoft.Todos",
            "Microsoft.WindowsFeedbackHub", "Microsoft.GamingApp", "Microsoft.XboxGamingOverlay",
        ] {
            m.appx.insert(p.into());
        }
        m.power.insert(crate::model::power::PERF_BOOST_MODE.into(), (2, 2));
        m.power.insert(crate::model::power::PROC_MIN_STATE.into(), (5, 5));
        m.power.insert(crate::model::power::PERF_EPP.into(), (25, 33));
        m.mem_compression = Some(true);
        m.defender = Some(vec![]);
        m.boot_ms = Some(31_000);
        let nics = r"system\currentcontrolset\services\tcpip\parameters\interfaces";
        for g in ["{aaaa-1}", "{bbbb-2}"] {
            m.keys.insert((Hive::Hklm, format!("{nics}\\{g}")));
        }
        for s in ["esif_uf"] {
            m.services.insert(s.into(), start::AUTO);
        }
        let run = r"Software\Microsoft\Windows\CurrentVersion\Run";
        m.reg.insert((Hive::Hkcu, run.to_ascii_lowercase(), "onedrive".into()), RegValue::Sz(r#""C:\Program Files\Microsoft OneDrive\OneDrive.exe" /background"#.into()));
        let hrun = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
        m.reg.insert((Hive::Hklm, hrun.to_ascii_lowercase(), "acer configuration manager".into()), RegValue::Sz(r"C:\Program Files\Acer\Acer Configuration Manager\awc.exe".into()));
        m.reg.insert((Hive::Hklm, hrun.to_ascii_lowercase(), "securityhealth".into()), RegValue::Sz(r"%windir%\system32\SecurityHealthSystray.exe".into()));
        let un = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
        for (id, name) in [("{JS}", "Acer Jumpstart"), ("NortonSecurity", "Norton Security"), ("{AS}", "AcerSense")] {
            let key = format!(r"{un}\{id}");
            m.keys.insert((Hive::Hklm, key.to_ascii_lowercase()));
            m.reg.insert((Hive::Hklm, key.to_ascii_lowercase(), "displayname".into()), RegValue::Sz(name.into()));
            m.reg.insert((Hive::Hklm, key.to_ascii_lowercase(), "uninstallstring".into()), RegValue::Sz(format!("uninstall {name}")));
        }
        m
    }
}

impl Backend for MockBackend {
    fn reg_get(&self, path: &RegPath) -> Option<RegValue> {
        self.reg.get(&k(path)).cloned()
    }
    fn reg_set(&mut self, path: &RegPath, value: &RegValue) -> Result<()> {
        self.log.push(format!("set {} = {:?}", path.display(), value));
        self.reg.insert(k(path), value.clone());
        Ok(())
    }
    fn reg_delete(&mut self, path: &RegPath) -> Result<()> {
        self.log.push(format!("delete {}", path.display()));
        self.reg.remove(&k(path));
        Ok(())
    }
    fn reg_values(&self, hive: Hive, key: &str) -> Vec<(String, RegValue)> {
        let key = key.to_ascii_lowercase();
        self.reg
            .iter()
            .filter(|((h, kk, _), _)| *h == hive && *kk == key)
            .map(|((_, _, n), v)| (n.clone(), v.clone()))
            .collect()
    }
    fn reg_subkeys(&self, hive: Hive, key: &str) -> Vec<String> {
        let prefix = format!("{}\\", key.to_ascii_lowercase());
        let mut out: BTreeSet<String> = BTreeSet::new();
        let all_keys = self.keys.iter().cloned().chain(self.reg.keys().map(|(h, kk, _)| (*h, kk.clone())));
        for (h, kk) in all_keys {
            if h == hive {
                if let Some(rest) = kk.strip_prefix(&prefix) {
                    out.insert(rest.split('\\').next().unwrap_or("").to_string());
                }
            }
        }
        out.into_iter().filter(|s| !s.is_empty()).collect()
    }
    fn service_start(&self, name: &str) -> Option<u32> {
        self.services.get(name).copied()
    }
    fn set_service_start(&mut self, name: &str, start: u32) -> Result<()> {
        match self.services.get_mut(name) {
            Some(s) => {
                *s = start;
                self.log.push(format!("service {name} start={start}"));
                Ok(())
            }
            None => Err(format!("service {name} not found")),
        }
    }
    fn appx_installed(&mut self) -> Vec<String> {
        self.appx.iter().cloned().collect()
    }
    fn appx_remove(&mut self, package: &str) -> Result<()> {
        self.log.push(format!("remove appx {package}"));
        self.appx.remove(package);
        Ok(())
    }
    fn power_get(&self, setting: &str) -> Option<(u32, u32)> {
        self.power.get(setting).copied()
    }
    fn power_set(&mut self, setting: &str, ac: Option<u32>, dc: Option<u32>) -> Result<()> {
        let e = self.power.get_mut(setting).ok_or("power setting not found")?;
        if let Some(a) = ac {
            e.0 = a;
        }
        if let Some(d) = dc {
            e.1 = d;
        }
        self.log.push(format!("power {setting} ac={ac:?} dc={dc:?}"));
        Ok(())
    }
    fn mem_compression_get(&self) -> Option<bool> {
        self.mem_compression
    }
    fn mem_compression_set(&mut self, enabled: bool) -> Result<()> {
        self.log.push(format!("memory compression {enabled}"));
        self.mem_compression = Some(enabled);
        Ok(())
    }
    fn bcd_get(&self, element: &str) -> Option<bool> {
        Some(self.bcd.contains(element))
    }
    fn bcd_set(&mut self, element: &str, on: bool) -> Result<()> {
        self.log.push(format!("bcd {element} {on}"));
        if on {
            self.bcd.insert(element.to_string());
        } else {
            self.bcd.remove(element);
        }
        Ok(())
    }
    fn standby_task_get(&self) -> Option<bool> {
        Some(self.standby_task)
    }
    fn standby_task_set(&mut self, enabled: bool) -> Result<()> {
        self.log.push(format!("standby task {enabled}"));
        self.standby_task = enabled;
        Ok(())
    }
    fn defender_exclusions_get(&self) -> Option<Vec<String>> {
        self.defender.clone()
    }
    fn defender_exclusion_add(&mut self, path: &str) -> Result<()> {
        let list = self.defender.as_mut().ok_or("Defender not available")?;
        if !list.iter().any(|p| p.eq_ignore_ascii_case(path)) {
            list.push(path.to_string());
        }
        Ok(())
    }
    fn defender_exclusion_remove(&mut self, path: &str) -> Result<()> {
        let list = self.defender.as_mut().ok_or("Defender not available")?;
        list.retain(|p| !p.eq_ignore_ascii_case(path));
        Ok(())
    }
    fn last_boot_ms(&self) -> Option<u64> {
        self.boot_ms
    }
    fn run_uninstaller(&mut self, command: &str) -> Result<()> {
        self.log.push(format!("run {command}"));
        Ok(())
    }
    fn create_restore_point(&mut self) -> Result<String> {
        Ok("Restore point created (preview mode).".into())
    }
    fn diagnostics_json(&mut self) -> Result<String> {
        Ok(r#"{"Model":"TravelMate P216-51 (preview)","Build":"26200","Ubr":7000,"DisplayVersion":"25H2","TotalMB":8192,"FreeMB":2900,"Modules":[{"CapacityMB":8192,"Speed":3200,"Type":26,"Locator":"ChannelA-DIMM0"}],"Slots":2,"Gpu":"Intel(R) UHD Graphics"}"#.into())
    }
    fn open_uri(&mut self, uri: &str) -> Result<()> {
        self.log.push(format!("open {uri}"));
        Ok(())
    }
    fn data_dir(&self) -> std::path::PathBuf {
        self.data_dir.clone()
    }
    fn is_admin(&self) -> bool {
        true
    }
}
