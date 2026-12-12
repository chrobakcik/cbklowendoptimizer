//! Core data types shared by the catalog, the engine and the backends.

use serde::{Deserialize, Serialize};

/// Registry root keys the app touches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Hive {
    /// HKEY_LOCAL_MACHINE: machine-wide (needs admin).
    Hklm,
    /// HKEY_CURRENT_USER: the signed-in user.
    Hkcu,
}

impl Hive {
    pub fn label(self) -> &'static str {
        match self {
            Hive::Hklm => "HKLM",
            Hive::Hkcu => "HKCU",
        }
    }
}

/// A registry value. Only the types the app needs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RegValue {
    Dword(u32),
    Sz(String),
    Binary(Vec<u8>),
    /// REG_MULTI_SZ (a list of strings), e.g. the pagefile list.
    MultiSz(Vec<String>),
}

/// Where a registry value lives.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RegPath {
    pub hive: Hive,
    pub key: String,
    pub name: String,
}

impl RegPath {
    pub fn new(hive: Hive, key: &str, name: &str) -> Self {
        Self { hive, key: key.to_string(), name: name.to_string() }
    }
    pub fn display(&self) -> String {
        format!("{}\\{}\\{}", self.hive.label(), self.key, self.name)
    }
}

/// Windows service start types (the `Start` value under the service key).
pub mod start {
    pub const AUTO: u32 = 2;
    pub const MANUAL: u32 = 3;
    pub const DISABLED: u32 = 4;
}

/// GUIDs for processor power settings (subgroup SUB_PROCESSOR).
pub mod power {
    #[allow(dead_code)] // used by the Windows backend
    pub const SUB_PROCESSOR: &str = "54533251-82be-4824-96c1-47b60b740d00";
    /// Processor performance boost mode (Turbo Boost / Precision Boost). 0 = disabled.
    pub const PERF_BOOST_MODE: &str = "be337238-0d82-4146-a960-4f3749d470c7";
    /// Minimum processor state, in percent.
    pub const PROC_MIN_STATE: &str = "893dee8e-2bef-41e0-89c6-b55d0929964c";
    /// Energy performance preference (0 = favor speed, 100 = favor saving power).
    pub const PERF_EPP: &str = "36687f9e-e3a5-4dbf-b1dc-15eb381c6863";
}

/// One low-level change that makes up a tweak.
#[derive(Clone, Debug)]
pub enum Action {
    /// Write `off` to a registry value to turn the feature off.
    /// To turn it back on, the original value is restored from the backup; with no backup,
    /// `on` is written, or the value is deleted when `on` is `None` (right for policy values).
    Reg { path: RegPath, off: RegValue, on: Option<RegValue> },
    /// Set a service's start type to `off`. `on` is the fallback when there is no backup.
    Service { name: &'static str, off: u32, on: u32 },
    /// Remove a Store (Appx) package for all users. Cannot be undone automatically.
    Appx { package: &'static str },
    /// Set a processor power setting on the active power plan, for plugged in (AC)
    /// and/or battery (DC). `on_*` are the fallbacks when there is no backup.
    Power {
        setting: &'static str,
        ac: Option<u32>,
        dc: Option<u32>,
        on_ac: u32,
        on_dc: u32,
    },
    /// Windows memory compression. Off = disabled. Restored from the backup.
    MemCompression,
    /// Like `Reg`, but for every subkey of `parent` (for example every network card).
    RegEach { hive: Hive, parent: &'static str, name: &'static str, off: RegValue, on: Option<RegValue> },
    /// A boot-menu (BCD) flag. Off = the flag is set to "yes"; on = the flag is removed.
    Bcd { element: &'static str },
    /// A scheduled task that empties Windows' standby memory every 5 minutes. Off = task installed.
    StandbyTask,
    /// Folders the user picked are skipped by Defender scanning. Off = the folders are excluded.
    /// The folder list lives in the backup file and is edited on the Security page.
    DefenderExclusions,
}

/// How safe a switch is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    /// No loss of core OS function. Included in "Turn off all safe extras".
    Safe,
    /// Saves resources but costs security, battery or convenience. Never applied in bulk.
    TradeOff,
    /// Windows needs this to stay secure or updatable. Always needs a double confirmation.
    Danger,
}

/// What it takes for a change to take effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Immediate,
    SignOut,
    Restart,
}

impl Effect {
    pub fn label(self) -> &'static str {
        match self {
            Effect::Immediate => "",
            Effect::SignOut => "sign out to apply",
            Effect::Restart => "restart to apply",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    CoolMode,
    AiAndWeb,
    AdsAndTracking,
    Looks,
    Gaming,
    Services,
    Security,
    Boot,
    Memory,
    Storage,
    StoreApps,
    Danger,
}

impl Category {
    pub const ALL: [Category; 12] = [
        Category::CoolMode,
        Category::AiAndWeb,
        Category::AdsAndTracking,
        Category::Looks,
        Category::Gaming,
        Category::Services,
        Category::Security,
        Category::Boot,
        Category::Memory,
        Category::Storage,
        Category::StoreApps,
        Category::Danger,
    ];
    pub fn title(self) -> &'static str {
        match self {
            Category::CoolMode => "Cool mode (heat)",
            Category::AiAndWeb => "AI & web extras",
            Category::AdsAndTracking => "Ads, tips & tracking",
            Category::Looks => "Visual effects",
            Category::Gaming => "Gaming extras",
            Category::Services => "Background services",
            Category::Security => "Security trade-offs",
            Category::Boot => "Startup & boot",
            Category::Memory => "Memory (RAM)",
            Category::Storage => "Disk (NTFS)",
            Category::StoreApps => "Preinstalled apps",
            Category::Danger => "Never touched",
        }
    }
    pub fn blurb(self) -> &'static str {
        match self {
            Category::CoolMode => "Turbo boost makes short bursts of speed but most of the heat and fan noise. Turning it off keeps the laptop much cooler and quieter, at the cost of slower peaks (opening big apps, exporting).",
            Category::AiAndWeb => "These features each run a hidden copy of the Edge browser engine. On an 8 GB laptop they are the biggest memory users you can safely remove.",
            Category::AdsAndTracking => "Promotions, suggestions and extra diagnostics. Turning them off changes nothing you need.",
            Category::Looks => "Cosmetic effects that keep the integrated graphics busy.",
            Category::Gaming => "Background game recording and Xbox overlays.",
            Category::Services => "Background services that are useful to some people. Read each one before turning it off.",
            Category::Boot => "Small, measured changes to how long sign-in takes. Trim your Startup apps first: that is the best-evidenced way to speed up boot.",
            Category::Memory => "Windows already manages memory well, and the evidence says these switches make low-RAM PCs slower, not faster. They are here so you can test them and undo them; leave them alone unless you have a reason.",
            Category::Storage => "NTFS file system settings. On an SSD the gain is near zero; they are here for people who want them.",
            Category::Security => "These give a little speed back but weaken protection. Leave them on unless you know you need the speed.",
            Category::StoreApps => "Preinstalled Microsoft Store apps. Removing one is safe, but to get it back you reinstall it from the Microsoft Store.",
            Category::Danger => "Windows needs these to stay secure, updatable and usable, so they are off-limits to the one-click buttons. You can still change them here, but every switch asks you twice, and most can leave your PC unprotected or broken. Leave them alone unless you know exactly why.",
        }
    }
}

/// A user-facing switch.
#[derive(Clone, Debug)]
pub struct Tweak {
    pub id: &'static str,
    pub name: &'static str,
    pub category: Category,
    pub tier: Tier,
    /// What turning it off does, and what you lose.
    pub description: &'static str,
    pub effect: Effect,
    /// True when the exact values come from community tools rather than Microsoft documentation.
    pub community: bool,
    pub actions: Vec<Action>,
}

/// Whether a Windows feature is currently running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeatureState {
    /// Windows default: the feature is running.
    On,
    /// Turned off by this app (or already off).
    Off,
    /// Some parts off, some on.
    Mixed,
    /// Not present on this PC (app not installed, service missing...).
    NotPresent,
}
