//! Reads the state of each switch and turns features off/on, keeping a backup of every
//! original value so "on" restores exactly what Windows had before.

use crate::backend::{Backend, Result};
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The original value of one thing the app changed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Original {
    /// `None` = the value did not exist.
    Reg(Option<RegValue>),
    Service(u32),
    /// (AC, DC)
    Power(u32, u32),
    /// Whether memory compression was enabled.
    Flag(bool),
}

#[derive(Default, Serialize, Deserialize)]
pub struct Backup {
    /// Key: see `backup_key`.
    pub entries: BTreeMap<String, Original>,
}

fn backup_key(a: &Action) -> Option<String> {
    match a {
        Action::Reg { path, .. } => Some(format!("reg:{}", path.display().to_ascii_lowercase())),
        Action::Service { name, .. } => Some(format!("svc:{}", name.to_ascii_lowercase())),
        Action::Power { setting, .. } => Some(format!("pwr:{setting}")),
        Action::MemCompression => Some("mem:compression".to_string()),
        Action::Appx { .. } => None,
    }
}

pub struct Engine {
    pub backend: Box<dyn Backend>,
    pub tweaks: Vec<Tweak>,
    backup: Backup,
    installed_appx: BTreeSet<String>,
}

impl Engine {
    pub fn new(backend: Box<dyn Backend>, tweaks: Vec<Tweak>) -> Self {
        let mut e = Engine { backend, tweaks, backup: Backup::default(), installed_appx: BTreeSet::new() };
        e.load_backup();
        e
    }

    fn backup_path(&self) -> std::path::PathBuf {
        self.backend.data_dir().join("backup.json")
    }

    fn load_backup(&mut self) {
        if let Ok(s) = std::fs::read_to_string(self.backup_path()) {
            if let Ok(b) = serde_json::from_str(&s) {
                self.backup = b;
            }
        }
    }

    fn save_backup(&self) -> Result<()> {
        let dir = self.backend.data_dir();
        std::fs::create_dir_all(&dir).map_err(|e| format!("can't create {}: {e}", dir.display()))?;
        let json = serde_json::to_string_pretty(&self.backup).map_err(|e| e.to_string())?;
        // Write then rename so a crash never leaves a half-written backup.
        let tmp = dir.join("backup.json.tmp");
        std::fs::write(&tmp, json).map_err(|e| format!("can't write backup: {e}"))?;
        std::fs::rename(&tmp, self.backup_path()).map_err(|e| format!("can't save backup: {e}"))
    }

    pub fn has_backup(&self) -> bool {
        !self.backup.entries.is_empty()
    }

    /// Refresh the list of installed Store apps (slow on Windows: a few seconds).
    pub fn refresh_appx(&mut self) {
        self.installed_appx = self.backend.appx_installed().into_iter().map(|s| s.to_ascii_lowercase()).collect();
    }

    /// `Some(true)` = this action's part of the feature is off, `None` = not present on this PC.
    fn action_off(&self, a: &Action) -> Option<bool> {
        match a {
            Action::Reg { path, off, .. } => Some(self.backend.reg_get(path).as_ref() == Some(off)),
            Action::Service { name, off, .. } => {
                let cur = self.backend.service_start(name)?;
                // "Off" means at least as restricted as the target (Disabled counts as off for a Manual target).
                Some(cur >= *off)
            }
            Action::MemCompression => self.backend.mem_compression_get().map(|on| !on),
            Action::Appx { package } => {
                if self.installed_appx.contains(&package.to_ascii_lowercase()) { Some(false) } else { None }
            }
            Action::Power { setting, ac, dc, .. } => {
                let (cur_ac, cur_dc) = self.backend.power_get(setting)?;
                Some(ac.is_none_or(|v| v == cur_ac) && dc.is_none_or(|v| v == cur_dc))
            }
        }
    }

    pub fn state(&self, t: &Tweak) -> FeatureState {
        let parts: Vec<bool> = t.actions.iter().filter_map(|a| self.action_off(a)).collect();
        if parts.is_empty() {
            FeatureState::NotPresent
        } else if parts.iter().all(|&o| o) {
            FeatureState::Off
        } else if parts.iter().all(|&o| !o) {
            FeatureState::On
        } else {
            FeatureState::Mixed
        }
    }

    pub fn tweak(&self, id: &str) -> Option<&Tweak> {
        self.tweaks.iter().find(|t| t.id == id)
    }

    /// Record the current value before the first change. Later changes keep the first original.
    fn snapshot(&mut self, a: &Action) {
        let Some(key) = backup_key(a) else { return };
        if self.backup.entries.contains_key(&key) {
            return;
        }
        let orig = match a {
            Action::Reg { path, .. } => Some(Original::Reg(self.backend.reg_get(path))),
            Action::Service { name, .. } => self.backend.service_start(name).map(Original::Service),
            Action::Power { setting, .. } => self.backend.power_get(setting).map(|(a, d)| Original::Power(a, d)),
            Action::MemCompression => self.backend.mem_compression_get().map(Original::Flag),
            Action::Appx { .. } => None,
        };
        if let Some(o) = orig {
            self.backup.entries.insert(key, o);
        }
    }

    /// Turn a Windows feature off (`enable = false`) or back on (`enable = true`).
    /// Returns a message for the status bar.
    pub fn set_feature(&mut self, id: &str, enable: bool) -> Result<String> {
        let t = self.tweak(id).ok_or_else(|| format!("unknown switch {id}"))?.clone();
        let mut errors = Vec::new();
        let mut notes = Vec::new();
        for a in &t.actions {
            if self.action_off(a).is_none() {
                continue; // not on this PC
            }
            let r = if enable { self.turn_on(a, &mut notes) } else { self.turn_off(a) };
            if let Err(e) = r {
                errors.push(e);
            }
        }
        // Save even after partial failures so whatever was changed can be undone.
        self.save_backup()?;
        if !errors.is_empty() {
            return Err(format!("{}: {}", t.name, errors.join("; ")));
        }
        let mut msg = format!("{} turned {}", t.name, if enable { "on" } else { "off" });
        if t.effect != Effect::Immediate {
            msg.push_str(&format!(" ({})", t.effect.label()));
        }
        for n in notes {
            msg.push_str(". ");
            msg.push_str(&n);
        }
        Ok(msg)
    }

    fn turn_off(&mut self, a: &Action) -> Result<()> {
        self.snapshot(a);
        // Persist the snapshot before touching Windows, so an interrupted change can be undone.
        self.save_backup()?;
        match a {
            Action::Reg { path, off, .. } => self.backend.reg_set(path, off),
            Action::Service { name, off, .. } => self.backend.set_service_start(name, *off),
            Action::Power { setting, ac, dc, .. } => self.backend.power_set(setting, *ac, *dc),
            Action::MemCompression => self.backend.mem_compression_set(false),
            Action::Appx { package } => {
                self.backend.appx_remove(package)?;
                self.installed_appx.remove(&package.to_ascii_lowercase());
                Ok(())
            }
        }
    }

    fn turn_on(&mut self, a: &Action, notes: &mut Vec<String>) -> Result<()> {
        let saved = backup_key(a).and_then(|k| self.backup.entries.remove(&k));
        match a {
            Action::Reg { path, on, .. } => {
                let target = match saved {
                    Some(Original::Reg(v)) => v,
                    _ => on.clone(),
                };
                match target {
                    Some(v) => self.backend.reg_set(path, &v),
                    None => self.backend.reg_delete(path),
                }
            }
            Action::Service { name, on, .. } => {
                let target = match saved {
                    Some(Original::Service(s)) => s,
                    _ => *on,
                };
                self.backend.set_service_start(name, target)
            }
            Action::Power { setting, ac, dc, on_ac, on_dc } => {
                let (orig_ac, orig_dc) = match saved {
                    Some(Original::Power(a, d)) => (a, d),
                    _ => (*on_ac, *on_dc),
                };
                // Only restore the half (AC/DC) this switch controls.
                self.backend.power_set(setting, ac.map(|_| orig_ac), dc.map(|_| orig_dc))
            }
            Action::MemCompression => {
                // Windows default is on, so that is the fallback when there is no backup.
                let target = match saved {
                    Some(Original::Flag(f)) => f,
                    _ => true,
                };
                self.backend.mem_compression_set(target)
            }
            Action::Appx { package } => {
                let _ = self.backend.open_uri(&format!("ms-windows-store://search/?query={package}"));
                notes.push("Removed apps come back from the Microsoft Store; the Store search has been opened".into());
                Ok(())
            }
        }
    }

    /// Turn off every Safe-tier feature that is currently on.
    pub fn apply_safe(&mut self) -> (usize, Vec<String>) {
        let ids: Vec<&'static str> = self
            .tweaks
            .iter()
            .filter(|t| t.tier == Tier::Safe && t.category != Category::StoreApps)
            .filter(|t| matches!(self.state(t), FeatureState::On | FeatureState::Mixed))
            .map(|t| t.id)
            .collect();
        let mut done = 0;
        let mut errors = Vec::new();
        for id in ids {
            match self.set_feature(id, false) {
                Ok(_) => done += 1,
                Err(e) => errors.push(e),
            }
        }
        (done, errors)
    }

    /// Put back everything this app changed (except removed Store apps).
    pub fn restore_all(&mut self) -> (usize, Vec<String>) {
        let ids: Vec<&'static str> = self
            .tweaks
            .iter()
            .filter(|t| t.actions.iter().any(|a| backup_key(a).is_some_and(|k| self.backup.entries.contains_key(&k))))
            .map(|t| t.id)
            .collect();
        let mut done = 0;
        let mut errors = Vec::new();
        for id in ids {
            match self.set_feature(id, true) {
                Ok(_) => done += 1,
                Err(e) => errors.push(e),
            }
        }
        (done, errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::mock::MockBackend;

    fn engine() -> (Engine, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("cbk-test-{}-{}", std::process::id(), rand_suffix()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut m = MockBackend::demo();
        m.data_dir = dir.clone();
        let mut e = Engine::new(Box::new(m), crate::catalog::all());
        e.refresh_appx();
        (e, dir)
    }

    fn rand_suffix() -> u128 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
    }

    #[test]
    fn policy_off_then_on_deletes_value() {
        let (mut e, _) = engine();
        let t = e.tweak("widgets").unwrap().clone();
        assert_eq!(e.state(&t), FeatureState::On);
        e.set_feature("widgets", false).unwrap();
        assert_eq!(e.state(&t), FeatureState::Off);
        e.set_feature("widgets", true).unwrap();
        assert_eq!(e.state(&t), FeatureState::On);
        let p = RegPath::new(Hive::Hklm, r"SOFTWARE\Policies\Microsoft\Dsh", "AllowNewsAndInterests");
        assert_eq!(e.backend.reg_get(&p), None, "policy must be removed, not set to 1");
    }

    #[test]
    fn restores_exact_original_value() {
        let (mut e, _) = engine();
        let p = RegPath::new(Hive::Hkcu, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "EnableTransparency");
        e.backend.reg_set(&p, &RegValue::Dword(7)).unwrap();
        e.set_feature("transparency", false).unwrap();
        assert_eq!(e.backend.reg_get(&p), Some(RegValue::Dword(0)));
        e.set_feature("transparency", true).unwrap();
        assert_eq!(e.backend.reg_get(&p), Some(RegValue::Dword(7)));
    }

    #[test]
    fn service_restores_original_start_type() {
        let (mut e, _) = engine();
        e.backend.set_service_start("SysMain", start::AUTO).unwrap();
        e.set_feature("sysmain", false).unwrap();
        assert_eq!(e.backend.service_start("SysMain"), Some(start::MANUAL));
        e.set_feature("sysmain", true).unwrap();
        assert_eq!(e.backend.service_start("SysMain"), Some(start::AUTO));
    }

    #[test]
    fn turbo_switches_are_independent() {
        let (mut e, _) = engine();
        let s = power::PERF_BOOST_MODE;
        e.set_feature("turbo_dc", false).unwrap();
        assert_eq!(e.backend.power_get(s), Some((2, 0)));
        e.set_feature("turbo_ac", false).unwrap();
        assert_eq!(e.backend.power_get(s), Some((0, 0)));
        e.set_feature("turbo_dc", true).unwrap();
        assert_eq!(e.backend.power_get(s), Some((0, 2)), "restoring battery must not touch plugged-in");
        e.set_feature("turbo_ac", true).unwrap();
        assert_eq!(e.backend.power_get(s), Some((2, 2)));
    }

    #[test]
    fn backup_survives_restart_of_app() {
        let (mut e, dir) = engine();
        e.set_feature("transparency", false).unwrap();
        // New engine over the same (mutated) state and the same backup file.
        let Engine { backend, .. } = e;
        let mut e2 = Engine::new(backend, crate::catalog::all());
        assert!(e2.has_backup());
        e2.set_feature("transparency", true).unwrap();
        let p = RegPath::new(Hive::Hkcu, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "EnableTransparency");
        assert_eq!(e2.backend.reg_get(&p), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn danger_switch_restores_original_start_type() {
        let (mut e, _) = engine();
        e.backend.set_service_start("SysMain", start::AUTO).unwrap();
        // Pretend Windows Update exists with delayed-auto-like value 2.
        let mut m = crate::backend::mock::MockBackend::demo();
        m.services.insert("wuauserv".into(), 2);
        m.data_dir = e.backend.data_dir();
        let mut e = Engine::new(Box::new(m), crate::catalog::all());
        e.set_feature("x_wuauserv", false).unwrap();
        assert_eq!(e.backend.service_start("wuauserv"), Some(start::DISABLED));
        e.set_feature("x_wuauserv", true).unwrap();
        assert_eq!(e.backend.service_start("wuauserv"), Some(2));
    }

    #[test]
    fn missing_things_are_not_present() {
        let (mut e, _) = engine();
        let t = e.tweak("app_maps").unwrap().clone(); // not installed in the demo
        assert_eq!(e.state(&t), FeatureState::NotPresent);
        let t = e.tweak("app_copilot").unwrap().clone();
        assert_eq!(e.state(&t), FeatureState::On);
        e.set_feature("app_copilot", false).unwrap();
        assert_eq!(e.state(&t), FeatureState::NotPresent);
    }

    #[test]
    fn apply_safe_skips_tradeoffs_and_restore_all_undoes() {
        let (mut e, _) = engine();
        let (n, errs) = e.apply_safe();
        assert!(errs.is_empty(), "{errs:?}");
        assert!(n > 5);
        for t in e.tweaks.clone() {
            let st = e.state(&t);
            if t.tier != Tier::Safe || t.category == Category::StoreApps {
                assert_ne!(st, FeatureState::Off, "{} should be untouched", t.id);
            } else if st != FeatureState::NotPresent {
                assert_eq!(st, FeatureState::Off, "{}", t.id);
            }
        }
        let (_, errs) = e.restore_all();
        assert!(errs.is_empty(), "{errs:?}");
        assert!(!e.has_backup());
        for t in e.tweaks.clone() {
            if t.category != Category::StoreApps {
                assert_ne!(e.state(&t), FeatureState::Off, "{} not restored", t.id);
            }
        }
    }

    #[test]
    fn pagefile_off_restores_original_list() {
        let (mut e, _) = engine();
        let p = RegPath::new(Hive::Hklm, r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management", "PagingFiles");
        let orig = RegValue::MultiSz(vec![r"C:\pagefile.sys 2048 4096".into()]);
        e.backend.reg_set(&p, &orig).unwrap();
        e.set_feature("pagefile", false).unwrap();
        assert_eq!(e.backend.reg_get(&p), Some(RegValue::MultiSz(vec![])));
        e.set_feature("pagefile", true).unwrap();
        assert_eq!(e.backend.reg_get(&p), Some(orig), "custom pagefile size must come back exactly");
    }

    #[test]
    fn memory_compression_off_then_on() {
        let (mut e, _) = engine();
        let t = e.tweak("memory_compression").unwrap().clone();
        assert_eq!(e.state(&t), FeatureState::On);
        e.set_feature("memory_compression", false).unwrap();
        assert_eq!(e.backend.mem_compression_get(), Some(false));
        assert_eq!(e.state(&t), FeatureState::Off);
        e.set_feature("memory_compression", true).unwrap();
        assert_eq!(e.backend.mem_compression_get(), Some(true));
    }

    #[test]
    fn plugged_in_cpu_switches_leave_battery_alone() {
        let (mut e, _) = engine();
        let min = power::PROC_MIN_STATE;
        e.set_feature("cpu_min_state", false).unwrap();
        assert_eq!(e.backend.power_get(min), Some((100, 5)));
        e.set_feature("cpu_min_state", true).unwrap();
        assert_eq!(e.backend.power_get(min), Some((5, 5)));
    }

    #[test]
    fn new_tradeoffs_are_never_applied_in_bulk() {
        let (mut e, _) = engine();
        e.apply_safe();
        for id in ["pagefile", "memory_compression", "fast_startup", "game_mode", "intel_dtt", "edge_memory_limit", "ntfs_8dot3"] {
            let t = e.tweak(id).unwrap().clone();
            assert_ne!(e.state(&t), FeatureState::Off, "{id} must stay untouched");
        }
        let t = e.tweak("edge_sleeping_tabs").unwrap().clone();
        assert_eq!(e.state(&t), FeatureState::Off, "the one safe addition is applied");
    }
}
