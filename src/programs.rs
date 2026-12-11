//! Finds known OEM bloat and antivirus trials among installed desktop programs.
//! These can only be removed with the vendor's own uninstaller, so the app launches it.

use crate::backend::Backend;
use crate::model::{Hive, RegPath, RegValue};

#[derive(Clone, Debug)]
pub struct Program {
    pub name: String,
    pub uninstall: String,
    pub why: &'static str,
}

const UNINSTALL_KEYS: &[(Hive, &str)] = &[
    (Hive::Hklm, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
    (Hive::Hklm, r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"),
    (Hive::Hkcu, r"Software\Microsoft\Windows\CurrentVersion\Uninstall"),
];

/// (name pattern, reason). Matching is case-insensitive on the display name.
const BLOAT: &[(&str, &str)] = &[
    ("jumpstart", "Acer promotional app. Not needed."),
    ("acer configuration manager", "Starts awc.exe at every boot. Not needed."),
    ("acer mcp service", "Undocumented Acer background service. Not needed."),
    ("intelligence space", "Acer AI hub. Not needed."),
    ("ai image generator", "Acer AI extra. Not needed."),
    ("acer registration", "Product registration nag. Not needed."),
    ("acer product registration", "Product registration nag. Not needed."),
    ("acer collection", "Acer app store shortcut. Not needed."),
    ("norton", "Antivirus trial. Running two antiviruses slows everything; Microsoft Defender takes over automatically."),
    ("mcafee", "Antivirus trial. Running two antiviruses slows everything; Microsoft Defender takes over automatically."),
    ("expressvpn", "Preinstalled VPN trial."),
    ("booking.com", "Preinstalled advert."),
    ("wildtangent", "Preinstalled games launcher."),
];

pub fn scan(b: &dyn Backend) -> Vec<Program> {
    let mut out: Vec<Program> = Vec::new();
    for (hive, key) in UNINSTALL_KEYS {
        for sub in b.reg_subkeys(*hive, key) {
            let k = format!(r"{key}\{sub}");
            let get = |n: &str| match b.reg_get(&RegPath::new(*hive, &k, n)) {
                Some(RegValue::Sz(s)) if !s.trim().is_empty() => Some(s),
                _ => None,
            };
            let (Some(name), Some(uninstall)) = (get("DisplayName"), get("UninstallString")) else { continue };
            let lower = name.to_ascii_lowercase();
            if let Some((_, why)) = BLOAT.iter().find(|(p, _)| lower.contains(p)) {
                if !out.iter().any(|p| p.name == name) {
                    out.push(Program { name, uninstall, why });
                }
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::mock::MockBackend;

    #[test]
    fn finds_bloat_but_not_acersense() {
        let m = MockBackend::demo();
        let names: Vec<String> = scan(&m).into_iter().map(|p| p.name).collect();
        assert!(names.contains(&"Acer Jumpstart".to_string()));
        assert!(names.contains(&"Norton Security".to_string()));
        assert!(!names.iter().any(|n| n.contains("AcerSense")));
    }
}
