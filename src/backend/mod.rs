//! The operating-system boundary. Everything that reads or changes Windows goes through
//! [`Backend`], so the engine logic can be tested on any OS with [`mock::MockBackend`].

use crate::model::{Hive, RegPath, RegValue};

#[cfg_attr(windows, allow(dead_code))]
pub mod mock;
#[cfg(windows)]
pub mod windows;

pub type Result<T> = std::result::Result<T, String>;

pub trait Backend: Send {
    // Registry
    fn reg_get(&self, path: &RegPath) -> Option<RegValue>;
    fn reg_set(&mut self, path: &RegPath, value: &RegValue) -> Result<()>;
    fn reg_delete(&mut self, path: &RegPath) -> Result<()>;
    /// All values directly under a key: (name, value).
    fn reg_values(&self, hive: Hive, key: &str) -> Vec<(String, RegValue)>;
    /// Names of the direct subkeys of a key.
    fn reg_subkeys(&self, hive: Hive, key: &str) -> Vec<String>;

    // Services: `None` = the service doesn't exist.
    fn service_start(&self, name: &str) -> Option<u32>;
    fn set_service_start(&mut self, name: &str, start: u32) -> Result<()>;

    // Store packages
    /// Names of installed, removable Store packages. Slow on Windows; call once per scan.
    fn appx_installed(&mut self) -> Vec<String>;
    fn appx_remove(&mut self, package: &str) -> Result<()>;

    // Processor power settings on the active plan: (AC, DC). `None` = not available.
    fn power_get(&self, setting: &str) -> Option<(u32, u32)>;
    fn power_set(&mut self, setting: &str, ac: Option<u32>, dc: Option<u32>) -> Result<()>;

    // Memory compression: `None` = not available on this PC.
    fn mem_compression_get(&self) -> Option<bool>;
    fn mem_compression_set(&mut self, enabled: bool) -> Result<()>;

    // Boot-menu flags: `Some(true)` = the element is set. `None` = not readable.
    fn bcd_get(&self, element: &str) -> Option<bool>;
    fn bcd_set(&mut self, element: &str, on: bool) -> Result<()>;

    // The scheduled task that clears standby memory: `Some(true)` = installed.
    fn standby_task_get(&self) -> Option<bool>;
    fn standby_task_set(&mut self, enabled: bool) -> Result<()>;

    // Defender folder exclusions. `None` = Defender settings are not available.
    fn defender_exclusions_get(&self) -> Option<Vec<String>>;
    fn defender_exclusion_add(&mut self, path: &str) -> Result<()>;
    fn defender_exclusion_remove(&mut self, path: &str) -> Result<()>;

    /// Duration of the last boot in milliseconds, from Windows' boot log (Event ID 100).
    fn last_boot_ms(&self) -> Option<u64>;

    // Misc
    /// Run a program's uninstaller command line (shows the vendor's own uninstaller).
    fn run_uninstaller(&mut self, command: &str) -> Result<()>;
    /// Create a System Restore point.
    fn create_restore_point(&mut self) -> Result<String>;
    /// Hardware & Windows facts as JSON, see `diag.rs`.
    fn diagnostics_json(&mut self) -> Result<String>;
    /// Open a URI such as `ms-settings:windowsupdate` or a Store link.
    fn open_uri(&mut self, uri: &str) -> Result<()>;
    /// Folder for the backup file.
    fn data_dir(&self) -> std::path::PathBuf;
    /// Whether the app runs with administrator rights.
    fn is_admin(&self) -> bool;
}

/// The backend for the current OS.
pub fn platform() -> Box<dyn Backend> {
    #[cfg(windows)]
    {
        Box::new(windows::WindowsBackend::new())
    }
    #[cfg(not(windows))]
    {
        Box::new(mock::MockBackend::demo())
    }
}

/// Pull the "Current AC/DC Power Setting Index: 0x..." values out of `powercfg /qh`.
/// Parsing only the hex numbers keeps this working on every Windows display language:
/// the two current-value lines are always the last two `0x` numbers.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn parse_powercfg(output: &str) -> Option<(u32, u32)> {
    let hex: Vec<u32> = output
        .split_whitespace()
        .filter_map(|t| t.strip_prefix("0x"))
        .filter_map(|h| u32::from_str_radix(h, 16).ok())
        .collect();
    if hex.len() >= 2 { Some((hex[hex.len() - 2], hex[hex.len() - 1])) } else { None }
}


#[cfg(test)]
mod tests {
    #[test]
    fn parses_powercfg_in_any_language() {
        let en = "Power Setting GUID: be337238-0d82-4146-a960-4f3749d470c7  (Processor performance boost mode)\n  Possible Setting Index: 000\n  Possible Setting Friendly Name: Disabled\nCurrent AC Power Setting Index: 0x00000002\nCurrent DC Power Setting Index: 0x00000000\n";
        assert_eq!(super::parse_powercfg(en), Some((2, 0)));
        let cz = "Aktuální index nastavení napájení ze sítě: 0x00000003\nAktuální index nastavení napájení z baterie: 0x00000001\n";
        assert_eq!(super::parse_powercfg(cz), Some((3, 1)));
        assert_eq!(super::parse_powercfg("Invalid parameters"), None);
    }
}
