//! Every switch the app offers. Each one maps to documented registry policies, service start
//! types, power settings or Store packages. Things Windows needs to run (Windows Update, BITS,
//! Defender, Firewall, Microsoft Store, WebView2, framework packages, Windows Hello services,
//! Search) are deliberately absent: see `NEVER_TOUCHED`.

use crate::model::*;

const POL_DSH: &str = r"SOFTWARE\Policies\Microsoft\Dsh";
const POL_AI: &str = r"SOFTWARE\Policies\Microsoft\Windows\WindowsAI";
const POL_COPILOT: &str = r"SOFTWARE\Policies\Microsoft\Windows\WindowsCopilot";
const POL_EDGE: &str = r"SOFTWARE\Policies\Microsoft\Edge";
const POL_DO: &str = r"SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization";
const POL_DATA: &str = r"SOFTWARE\Policies\Microsoft\Windows\DataCollection";
const POL_EXPLORER: &str = r"Software\Policies\Microsoft\Windows\Explorer";
const POL_APPPRIVACY: &str = r"SOFTWARE\Policies\Microsoft\Windows\AppPrivacy";
const POL_GAMEDVR: &str = r"SOFTWARE\Policies\Microsoft\Windows\GameDVR";
const CDM: &str = r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager";
const SEARCH: &str = r"Software\Microsoft\Windows\CurrentVersion\Search";
const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const ADVANCED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const VISUALFX: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\VisualEffects";
const POWER_KEY: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Power";
const MEMMAN: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management";
const FILESYSTEM: &str = r"SYSTEM\CurrentControlSet\Control\FileSystem";
const KERNEL: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\kernel";
const SYSPROFILE: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile";
const PRIORITY: &str = r"SYSTEM\CurrentControlSet\Control\PriorityControl";
const SERIALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Serialize";
const GAMEBAR: &str = r"Software\Microsoft\GameBar";
const HVCI: &str = r"SYSTEM\CurrentControlSet\Control\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity";

/// Policy value: off = `v`, on = delete the policy (Windows default).
fn pol(hive: Hive, key: &str, name: &str, v: u32) -> Action {
    Action::Reg { path: RegPath::new(hive, key, name), off: RegValue::Dword(v), on: None }
}

/// Preference value with an explicit Windows default.
fn pref(hive: Hive, key: &str, name: &str, off: u32, on: u32) -> Action {
    Action::Reg { path: RegPath::new(hive, key, name), off: RegValue::Dword(off), on: Some(RegValue::Dword(on)) }
}

fn appx(id: &'static str, name: &'static str, package: &'static str, description: &'static str) -> Tweak {
    Tweak {
        id,
        name,
        category: Category::StoreApps,
        tier: Tier::Safe,
        description,
        effect: Effect::Immediate,
        community: false,
        actions: vec![Action::Appx { package }],
    }
}

pub fn all() -> Vec<Tweak> {
    use Category::*;
    use Hive::*;
    let mut v = vec![
        // ---------------------------------------------------------------- Cool mode
        Tweak {
            id: "turbo_dc",
            name: "Turbo boost on battery",
            category: CoolMode,
            tier: Tier::TradeOff,
            description: "Off: the CPU stays at its base speed on battery. Much cooler and longer battery life; heavy tasks take longer. Usually the single biggest heat reduction.",
            effect: Effect::Immediate,
            community: false,
            actions: vec![Action::Power { setting: power::PERF_BOOST_MODE, ac: None, dc: Some(0), on_ac: 2, on_dc: 2 }],
        },
        Tweak {
            id: "turbo_ac",
            name: "Turbo boost when plugged in",
            category: CoolMode,
            tier: Tier::TradeOff,
            description: "Off: the CPU stays at its base speed when charging too. The laptop runs much cooler and quieter; big apps open and export more slowly.",
            effect: Effect::Immediate,
            community: false,
            actions: vec![Action::Power { setting: power::PERF_BOOST_MODE, ac: Some(0), dc: None, on_ac: 2, on_dc: 2 }],
        },
        // ---------------------------------------------------------------- AI & web
        Tweak {
            id: "widgets",
            name: "Widgets (news & weather board)",
            category: AiAndWeb,
            tier: Tier::Safe,
            description: "Off: removes the Widgets board and its MSN feed (about 200 MB of RAM when loaded). Policy: Dsh\\AllowNewsAndInterests = 0.",
            effect: Effect::SignOut,
            community: false,
            actions: vec![pol(Hklm, POL_DSH, "AllowNewsAndInterests", 0)],
        },
        Tweak {
            id: "copilot_policy",
            name: "Copilot (old built-in button)",
            category: AiAndWeb,
            tier: Tier::Safe,
            description: "Off: the legacy 'Turn off Windows Copilot' policy. It does not cover the new Copilot app; remove that under Preinstalled apps.",
            effect: Effect::SignOut,
            community: false,
            actions: vec![pol(Hkcu, POL_COPILOT, "TurnOffWindowsCopilot", 1), pol(Hklm, POL_COPILOT, "TurnOffWindowsCopilot", 1)],
        },
        Tweak {
            id: "recall",
            name: "Recall & AI data analysis",
            category: AiAndWeb,
            tier: Tier::Safe,
            description: "Off: blocks Recall snapshots. Only does anything on Copilot+ PCs with an NPU; harmless elsewhere.",
            effect: Effect::Restart,
            community: false,
            actions: vec![pol(Hklm, POL_AI, "AllowRecallEnablement", 0), pol(Hklm, POL_AI, "DisableAIDataAnalysis", 1)],
        },
        Tweak {
            id: "ai_fabric",
            name: "AI Fabric service",
            category: AiAndWeb,
            tier: Tier::Safe,
            description: "Off: stops the WSAIFabricSvc background service from starting automatically (set to Manual). Windows AI features can still start it when needed.",
            effect: Effect::Restart,
            community: true,
            actions: vec![Action::Service { name: "WSAIFabricSvc", off: start::MANUAL, on: start::AUTO }],
        },
        Tweak {
            id: "edge_startup_boost",
            name: "Edge startup boost",
            category: AiAndWeb,
            tier: Tier::Safe,
            description: "Off: Edge no longer keeps processes running from sign-in so it can open faster. Edge still works; its first launch is a little slower.",
            effect: Effect::Immediate,
            community: false,
            actions: vec![pol(Hklm, POL_EDGE, "StartupBoostEnabled", 0)],
        },
        Tweak {
            id: "edge_background",
            name: "Edge running after it's closed",
            category: AiAndWeb,
            tier: Tier::Safe,
            description: "Off: Edge and its extensions stop running in the background after you close the last window.",
            effect: Effect::Immediate,
            community: false,
            actions: vec![pol(Hklm, POL_EDGE, "BackgroundModeEnabled", 0)],
        },
        Tweak {
            id: "bing_start",
            name: "Bing web results in Start search",
            category: AiAndWeb,
            tier: Tier::Safe,
            description: "Off: searching in Start only looks on your PC, not the web. Faster and nothing is sent to Bing.",
            effect: Effect::SignOut,
            community: true,
            actions: vec![
                pref(Hkcu, SEARCH, "BingSearchEnabled", 0, 1),
                pol(Hkcu, POL_EXPLORER, "DisableSearchBoxSuggestions", 1),
            ],
        },
        // ---------------------------------------------------------------- Ads & tracking
        Tweak {
            id: "suggestions",
            name: "Tips, suggestions & ads",
            category: AdsAndTracking,
            tier: Tier::Safe,
            description: "Off: no suggested apps silently installed, no Start/Settings/lock screen promotions, no 'tips' pop-ups.",
            effect: Effect::SignOut,
            community: true,
            actions: vec![
                pref(Hkcu, CDM, "SilentInstalledAppsEnabled", 0, 1),
                pref(Hkcu, CDM, "SystemPaneSuggestionsEnabled", 0, 1),
                pref(Hkcu, CDM, "SoftLandingEnabled", 0, 1),
                pref(Hkcu, CDM, "SubscribedContent-310093Enabled", 0, 1),
                pref(Hkcu, CDM, "SubscribedContent-338388Enabled", 0, 1),
                pref(Hkcu, CDM, "SubscribedContent-338389Enabled", 0, 1),
                pref(Hkcu, CDM, "SubscribedContent-353694Enabled", 0, 1),
                pref(Hkcu, CDM, "SubscribedContent-353696Enabled", 0, 1),
            ],
        },
        Tweak {
            id: "telemetry",
            name: "Optional diagnostic data",
            category: AdsAndTracking,
            tier: Tier::Safe,
            description: "Off: limits diagnostic data to 'Required', the lowest level Windows Home and Pro allow. Updates keep working.",
            effect: Effect::Restart,
            community: false,
            actions: vec![pol(Hklm, POL_DATA, "AllowTelemetry", 1)],
        },
        Tweak {
            id: "diagtrack",
            name: "Telemetry service (DiagTrack)",
            category: AdsAndTracking,
            tier: Tier::Safe,
            description: "Off: the Connected User Experiences and Telemetry service no longer starts. Windows Update and the Store keep working.",
            effect: Effect::Restart,
            community: true,
            actions: vec![Action::Service { name: "DiagTrack", off: start::DISABLED, on: start::AUTO }],
        },
        Tweak {
            id: "delivery_opt",
            name: "Sharing updates with other PCs",
            category: AdsAndTracking,
            tier: Tier::Safe,
            description: "Off: updates download only from Microsoft, not from or to other PCs, which saves upload bandwidth and disk activity. (Uses mode 0, never mode 100, which breaks downloads.)",
            effect: Effect::Immediate,
            community: false,
            actions: vec![pol(Hklm, POL_DO, "DODownloadMode", 0)],
        },
        // ---------------------------------------------------------------- Looks
        Tweak {
            id: "transparency",
            name: "Transparency effects",
            category: Looks,
            tier: Tier::Safe,
            description: "Off: solid taskbar, Start and window backgrounds instead of see-through blur.",
            effect: Effect::Immediate,
            community: true,
            actions: vec![pref(Hkcu, PERSONALIZE, "EnableTransparency", 0, 1)],
        },
        Tweak {
            id: "animations",
            name: "Animations & visual effects",
            category: Looks,
            tier: Tier::Safe,
            description: "Off: 'Adjust for best performance': no window minimize/maximize or taskbar animations, no list shadows. Windows looks a bit plainer and feels snappier.",
            effect: Effect::SignOut,
            community: true,
            actions: vec![
                pref(Hkcu, VISUALFX, "VisualFXSetting", 2, 0),
                Action::Reg {
                    path: RegPath::new(Hkcu, r"Control Panel\Desktop\WindowMetrics", "MinAnimate"),
                    off: RegValue::Sz("0".into()),
                    on: Some(RegValue::Sz("1".into())),
                },
                pref(Hkcu, ADVANCED, "TaskbarAnimations", 0, 1),
                pref(Hkcu, ADVANCED, "ListviewShadow", 0, 1),
                pref(Hkcu, ADVANCED, "ListviewAlphaSelect", 0, 1),
            ],
        },
        // ---------------------------------------------------------------- Gaming
        Tweak {
            id: "game_dvr",
            name: "Background game recording",
            category: Gaming,
            tier: Tier::Safe,
            description: "Off: Game Bar no longer records gameplay in the background. Screenshots with Win+Shift+S still work.",
            effect: Effect::Immediate,
            community: true,
            actions: vec![
                pref(Hkcu, r"System\GameConfigStore", "GameDVR_Enabled", 0, 1),
                pol(Hklm, POL_GAMEDVR, "AllowGameDVR", 0),
            ],
        },
        // ---------------------------------------------------------------- Services (trade-offs)
        Tweak {
            id: "sysmain",
            name: "SysMain (app preloading)",
            category: Services,
            tier: Tier::TradeOff,
            description: "Off (set to Manual): restarts got about 18% faster in tests, but apps opened up to 2.7x slower. Try it, and switch back if apps feel slower.",
            effect: Effect::Restart,
            community: false,
            actions: vec![Action::Service { name: "SysMain", off: start::MANUAL, on: start::AUTO }],
        },
        Tweak {
            id: "spooler",
            name: "Print Spooler",
            category: Services,
            tier: Tier::TradeOff,
            description: "Off: only if you never print or use 'Print to PDF'. Printing stops working until you switch it back on.",
            effect: Effect::Immediate,
            community: false,
            actions: vec![Action::Service { name: "Spooler", off: start::DISABLED, on: start::AUTO }],
        },
        Tweak {
            id: "mapsbroker",
            name: "Offline maps manager",
            category: Services,
            tier: Tier::Safe,
            description: "Off: stops the Downloaded Maps Manager (MapsBroker). Only the Maps app's offline maps use it.",
            effect: Effect::Restart,
            community: false,
            actions: vec![Action::Service { name: "MapsBroker", off: start::DISABLED, on: start::AUTO }],
        },
        Tweak {
            id: "background_apps",
            name: "Store apps running in the background",
            category: Services,
            tier: Tier::TradeOff,
            description: "Off: no Store app may run in the background. Saves RAM and CPU, but Store apps (Phone Link, Mail, Teams) won't notify or sync until opened.",
            effect: Effect::SignOut,
            community: false,
            actions: vec![pol(Hklm, POL_APPPRIVACY, "LetAppsRunInBackground", 2)],
        },
        // ---------------------------------------------------------------- Security trade-offs
        Tweak {
            id: "memory_integrity",
            name: "Memory Integrity (Core isolation)",
            category: Security,
            tier: Tier::TradeOff,
            description: "Off: gives back roughly 5% CPU performance (measured on fast PCs; not measured on budget laptops), but removes protection against malicious drivers. Not recommended for most people.",
            effect: Effect::Restart,
            community: false,
            actions: vec![Action::Reg {
                path: RegPath::new(Hklm, HVCI, "Enabled"),
                off: RegValue::Dword(0),
                on: Some(RegValue::Dword(1)),
            }],
        },

        // ---------------------------------------------------------------- Research additions (Dec 2026)
        // Edge
        Tweak {
            id: "edge_sleeping_tabs",
            name: "Edge keeping idle tabs awake",
            category: AiAndWeb,
            tier: Tier::Safe,
            description: "Off: Edge puts tabs you have not used for 5 minutes to sleep and frees their memory. Tabs reload when you click them. Microsoft-documented policy; the memory saved was not measured.",
            effect: Effect::Immediate,
            community: false,
            actions: vec![pol(Hklm, POL_EDGE, "SleepingTabsEnabled", 1), pol(Hklm, POL_EDGE, "SleepingTabsTimeout", 300)],
        },
        Tweak {
            id: "edge_memory_limit",
            name: "Edge using as much memory as it wants",
            category: AiAndWeb,
            tier: Tier::TradeOff,
            description: "Off: Edge discards background tabs once it passes about 1.5 GB (policy TotalMemoryLimitMb). Keeps Edge from filling an 8 GB laptop; discarded tabs reload when opened.",
            effect: Effect::Immediate,
            community: false,
            actions: vec![pol(Hklm, POL_EDGE, "TotalMemoryLimitMb", 1536)],
        },
        // Startup & boot
        Tweak {
            id: "fast_startup",
            name: "Fast Startup (hybrid shutdown)",
            category: Boot,
            tier: Tier::TradeOff,
            description: "Off: Shut down fully each time. On an SSD, boot is only seconds slower (4 s vs 9-10 s in one NVMe test) and updates and drivers apply properly. Leave it on for a hard disk.",
            effect: Effect::Restart,
            community: false,
            actions: vec![pref(Hklm, POWER_KEY, "HiberbootEnabled", 0, 1)],
        },
        Tweak {
            id: "startup_delay",
            name: "Startup-app delay after sign-in",
            category: Boot,
            tier: Tier::TradeOff,
            description: "Off: startup apps start right away instead of after a delay. One high-end PC cut the wait from 2m30s to about 30 s. It does not speed up boot itself. Trim Startup apps first.",
            effect: Effect::SignOut,
            community: true,
            actions: vec![pol(Hkcu, SERIALIZE, "StartupDelayInMSec", 0), pol(Hkcu, SERIALIZE, "WaitForIdleState", 0)],
        },
        // Memory
        Tweak {
            id: "memory_compression",
            name: "Memory compression",
            category: Memory,
            tier: Tier::TradeOff,
            description: "Off: stops Windows compressing idle memory. In a 16 GB test this made disk paging about 35x heavier. No 8 GB test exists, but the mechanism points the wrong way for low-RAM PCs.",
            effect: Effect::Restart,
            community: true,
            actions: vec![Action::MemCompression],
        },
        Tweak {
            id: "pagefile",
            name: "Pagefile (virtual memory)",
            category: Memory,
            tier: Tier::TradeOff,
            description: "Off: removes the pagefile. Microsoft advises against this even with 32 GB. Programs, and Windows, can crash when RAM runs out. Not measured to help on any PC.",
            effect: Effect::Restart,
            community: false,
            actions: vec![Action::Reg {
                path: RegPath::new(Hklm, MEMMAN, "PagingFiles"),
                off: RegValue::MultiSz(vec![]),
                on: Some(RegValue::MultiSz(vec![r"?:\pagefile.sys".into()])),
            }],
        },
        // Disk
        Tweak {
            id: "ntfs_last_access",
            name: "NTFS last-access time stamps",
            category: Storage,
            tier: Tier::TradeOff,
            description: "Off: Windows stops writing a time stamp each time a file is read. Gain is near zero on an ordinary PC.",
            effect: Effect::Restart,
            community: false,
            actions: vec![pref(Hklm, FILESYSTEM, "NtfsDisableLastAccessUpdate", 0x8000_0001, 0x8000_0002)],
        },
        Tweak {
            id: "ntfs_8dot3",
            name: "NTFS short (8.3) file names",
            category: Storage,
            tier: Tier::TradeOff,
            description: "Off: stops creating old DOS-style short names for new files. Small gain. Existing short names are never stripped, because that can break programs.",
            effect: Effect::Restart,
            community: false,
            actions: vec![pref(Hklm, FILESYSTEM, "NtfsDisable8dot3NameCreation", 1, 2)],
        },
        Tweak {
            id: "ntfs_memory",
            name: "NTFS default memory pool size",
            category: Storage,
            tier: Tier::TradeOff,
            description: "Off: raises the NTFS memory pool (memoryusage 2). No measured gain, and Microsoft warns it can hurt when memory is tight, which describes this laptop.",
            effect: Effect::Restart,
            community: false,
            actions: vec![pref(Hklm, FILESYSTEM, "NtfsMemoryUsage", 2, 1)],
        },
        // Gaming
        Tweak {
            id: "game_mode",
            name: "Game Mode",
            category: Gaming,
            tier: Tier::TradeOff,
            description: "Off: Windows stops favoring the game in the foreground. Tests show averages move under 2%; 1% lows went from +9% to -5% depending on the game. Only turn off if a game stutters.",
            effect: Effect::Immediate,
            community: true,
            actions: vec![pref(Hkcu, GAMEBAR, "AutoGameModeEnabled", 0, 1), pref(Hkcu, GAMEBAR, "AllowAutoGameMode", 0, 1)],
        },
        Tweak {
            id: "timer_resolution",
            name: "Timer resolution limit for background apps",
            category: Gaming,
            tier: Tier::TradeOff,
            description: "Off: lets every app keep the fastest system timer. UNVERIFIED: nothing measured. Microsoft says high resolution can hurt performance and block CPU power saving.",
            effect: Effect::Restart,
            community: true,
            actions: vec![pol(Hklm, KERNEL, "GlobalTimerResolutionRequests", 1)],
        },
        Tweak {
            id: "mmcss_reserve",
            name: "CPU share reserved for background tasks",
            category: Gaming,
            tier: Tier::TradeOff,
            description: "Off: sets SystemResponsiveness to 0 (Windows default is 20). UNVERIFIED: no source measured a gain.",
            effect: Effect::Restart,
            community: true,
            actions: vec![pref(Hklm, SYSPROFILE, "SystemResponsiveness", 0, 20)],
        },
        Tweak {
            id: "network_throttling",
            name: "Network throttling while media plays",
            category: Gaming,
            tier: Tier::TradeOff,
            description: "Off: sets NetworkThrottlingIndex to unlimited (Windows default is 10). UNVERIFIED: a tuning guide calls it inconsistent and sometimes harmful.",
            effect: Effect::Restart,
            community: true,
            actions: vec![pref(Hklm, SYSPROFILE, "NetworkThrottlingIndex", 0xFFFF_FFFF, 10)],
        },
        Tweak {
            id: "priority_separation",
            name: "Balanced foreground / background CPU split",
            category: Gaming,
            tier: Tier::TradeOff,
            description: "Off: sets Win32PrioritySeparation to 0x26 so the foreground app gets longer CPU time slices. UNVERIFIED: no source measured a gain.",
            effect: Effect::Restart,
            community: true,
            actions: vec![pref(Hklm, PRIORITY, "Win32PrioritySeparation", 0x26, 2)],
        },
        Tweak {
            id: "cpu_min_state",
            name: "CPU slowing down when idle (plugged in)",
            category: Gaming,
            tier: Tier::TradeOff,
            description: "Off: sets the minimum processor state to 100% when plugged in. One forum report found no effect. Costs heat and noise.",
            effect: Effect::Immediate,
            community: true,
            actions: vec![Action::Power { setting: power::PROC_MIN_STATE, ac: Some(100), dc: None, on_ac: 5, on_dc: 5 }],
        },
        Tweak {
            id: "cpu_epp",
            name: "CPU favoring power saving over speed (plugged in)",
            category: Gaming,
            tier: Tier::TradeOff,
            description: "Off: sets the energy preference to favor speed when plugged in. About 5-6% more sustained clock on one i5-1334U laptop; cooling and power limits matter more. Does not touch battery.",
            effect: Effect::Immediate,
            community: false,
            actions: vec![Action::Power { setting: power::PERF_EPP, ac: Some(0), dc: None, on_ac: 25, on_dc: 33 }],
        },
        // Services
        Tweak {
            id: "intel_dtt",
            name: "Intel Dynamic Tuning service",
            category: Services,
            tier: Tier::TradeOff,
            description: "Off: stops Intel's power and heat manager (service esif_uf). Only shown if the service exists. UNVERIFIED: the only report is one video on a discrete Intel Arc laptop. It enforces your laptop maker's power limits.",
            effect: Effect::Restart,
            community: true,
            actions: vec![Action::Service { name: "esif_uf", off: start::DISABLED, on: start::AUTO }],
        },
        // HAGS, Nagle
        Tweak {
            id: "hags",
            name: "Hardware GPU scheduling (HAGS)",
            category: Gaming,
            tier: Tier::TradeOff,
            description: "Off: Windows schedules GPU work in software. Independent tests found no significant gain from HAGS, and Intel lists only Arc B-Series as supported. UNVERIFIED on integrated graphics. Turn off if a game stutters.",
            effect: Effect::Restart,
            community: true,
            actions: vec![pref(Hklm, r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers", "HwSchMode", 1, 2)],
        },
        Tweak {
            id: "nagle",
            name: "Network packet batching (Nagle)",
            category: Gaming,
            tier: Tier::TradeOff,
            description: "Off: sends small packets at once on every network card (TcpAckFrequency and TCPNoDelay). The evidence covers request-and-reply apps, not games. UNVERIFIED for gaming.",
            effect: Effect::Restart,
            community: true,
            actions: vec![
                Action::RegEach { hive: Hklm, parent: r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces", name: "TcpAckFrequency", off: RegValue::Dword(1), on: None },
                Action::RegEach { hive: Hklm, parent: r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces", name: "TCPNoDelay", off: RegValue::Dword(1), on: None },
            ],
        },
        Tweak {
            id: "quiet_boot",
            name: "Windows boot animation",
            category: Boot,
            tier: Tier::TradeOff,
            description: "Off: sets the quietboot flag so Windows skips the boot logo and spinner. UNVERIFIED: no gain was measured. Needs administrator rights.",
            effect: Effect::Restart,
            community: true,
            actions: vec![Action::Bcd { element: "quietboot" }],
        },
        Tweak {
            id: "standby_clear",
            name: "Windows keeping standby memory as cache",
            category: Memory,
            tier: Tier::TradeOff,
            description: "Off: a scheduled task empties Windows' standby memory every 5 minutes. Standby memory is cache that Windows reuses, so clearing it mostly forces files to be read from disk again. Helps only in rare game-stutter cases. UNVERIFIED: the clearing script is untested.",
            effect: Effect::Immediate,
            community: true,
            actions: vec![Action::StandbyTask],
        },
        Tweak {
            id: "defender_exclusions",
            name: "Defender scanning my game folders",
            category: Security,
            tier: Tier::TradeOff,
            description: "Off: Defender skips the folders you list below, so games load and update with less scanning. Nothing was measured. Only folders you pick are touched, and exclusions that were already there are left alone.",
            effect: Effect::Immediate,
            community: true,
            actions: vec![Action::DefenderExclusions],
        },
    ];

    // ---------------------------------------------------------------- Store apps
    v.extend([
        appx("app_copilot", "Copilot app", "Microsoft.Copilot", "The new Copilot app bundles its own Edge and uses about 0.5-1 GB of RAM. Removing it is the biggest single RAM saving."),
        appx("app_news", "News", "Microsoft.BingNews", "MSN News app."),
        appx("app_weather", "Weather", "Microsoft.BingWeather", "MSN Weather app."),
        appx("app_bingsearch", "Bing Search", "Microsoft.BingSearch", "Bing search app."),
        appx("app_tips", "Tips", "Microsoft.Getstarted", "The Tips / Get Started app."),
        appx("app_gethelp", "Get Help", "Microsoft.GetHelp", "Microsoft's support chat app."),
        appx("app_solitaire", "Solitaire Collection", "Microsoft.MicrosoftSolitaireCollection", "Solitaire with ads."),
        appx("app_officehub", "Microsoft 365 (Office) hub", "Microsoft.MicrosoftOfficeHub", "Launcher that advertises Microsoft 365. Installed Office apps keep working."),
        appx("app_outlook", "Outlook (new)", "Microsoft.OutlookForWindows", "Only remove it if you don't read email in it. A web-based app that is heavy on RAM."),
        appx("app_teams", "Microsoft Teams (personal)", "MSTeams", "Only remove it if you don't use Teams. Starts at sign-in and runs a web engine."),
        appx("app_teams_old", "Chat (old Teams)", "MicrosoftTeams", "The old Teams Chat app."),
        appx("app_phonelink", "Phone Link", "Microsoft.YourPhone", "Connects an Android phone or iPhone. Remove it if you don't use it; it runs in the background."),
        appx("app_clipchamp", "Clipchamp", "Clipchamp.Clipchamp", "Video editor."),
        appx("app_todo", "Microsoft To Do", "Microsoft.Todos", "Task list app."),
        appx("app_feedback", "Feedback Hub", "Microsoft.WindowsFeedbackHub", "Sends feedback to Microsoft."),
        appx("app_maps", "Maps", "Microsoft.WindowsMaps", "Maps app."),
        appx("app_powerautomate", "Power Automate", "Microsoft.PowerAutomateDesktop", "Desktop automation tool."),
        appx("app_cortana", "Cortana", "Microsoft.549981C3F5F10", "The retired Cortana app."),
        appx("app_devhome", "Dev Home", "Microsoft.Windows.DevHome", "Developer dashboard (retired)."),
        appx("app_family", "Microsoft Family", "MicrosoftCorporationII.MicrosoftFamily", "Family Safety app."),
        appx("app_movies", "Movies & TV", "Microsoft.ZuneVideo", "Old video store app. Media Player is kept."),
        appx("app_xbox", "Xbox app", "Microsoft.GamingApp", "Xbox app and Game Pass. Keep it if you play PC Game Pass games."),
        appx("app_gamebar", "Xbox Game Bar", "Microsoft.XboxGamingOverlay", "The Win+G overlay. Keep it if you record games."),
    ]);

    // ---------------------------------------------------------------- Danger zone
    let danger_svc = |id: &'static str, name: &'static str, service: &'static str, on: u32, description: &'static str| Tweak {
        id,
        name,
        category: Danger,
        tier: Tier::Danger,
        description,
        effect: Effect::Restart,
        community: false,
        actions: vec![Action::Service { name: service, off: start::DISABLED, on }],
    };
    v.extend([
        danger_svc("x_wuauserv", "Windows Update", "wuauserv", start::MANUAL, "Stops the Windows Update service. Windows cannot download or install updates, including security fixes, until you turn it back on."),
        danger_svc("x_bits", "Background Intelligent Transfer (BITS)", "BITS", start::MANUAL, "Stops the service Windows Update and the Microsoft Store use to download files."),
        danger_svc("x_trustedinstaller", "Windows Modules Installer", "TrustedInstaller", start::MANUAL, "Stops the service that installs updates and Windows features."),
        danger_svc("x_firewall", "Windows Firewall", "MpsSvc", start::AUTO, "Stops the Windows Firewall. Windows may refuse to change this service; if so, you will see an error and nothing changes."),
        danger_svc("x_defender", "Microsoft Defender antivirus engine", "WinDefend", start::AUTO, "Stops the built-in antivirus. Tamper Protection will almost certainly block this; turn Tamper Protection off in Windows Security first."),
        danger_svc("x_search", "Windows Search", "WSearch", start::AUTO, "Stops the indexing service behind Start and File Explorer search."),
        danger_svc("x_hello_ngc", "Windows Hello PIN (NgcSvc)", "NgcSvc", start::MANUAL, "Stops the service behind PIN, fingerprint and face sign-in."),
        danger_svc("x_hello_ctn", "Windows Hello container (NgcCtnrSvc)", "NgcCtnrSvc", start::MANUAL, "Stops the Windows Hello key container service."),
        Tweak {
            id: "x_store",
            name: "Microsoft Store (remove)",
            category: Danger,
            tier: Tier::Danger,
            description: "Removes the Microsoft Store for all users. Microsoft says it cannot be reinstalled except by resetting or reinstalling Windows.",
            effect: Effect::Immediate,
            community: false,
            actions: vec![Action::Appx { package: "Microsoft.WindowsStore" }],
        },
    ]);
    v
}

/// Folders Defender exclusions may never cover.
pub fn exclusion_path_allowed(path: &str) -> bool {
    let p = path.trim().trim_end_matches('\\').to_ascii_lowercase().replace('/', "\\");
    if p.len() < 4 || !p.contains('\\') {
        return false; // empty, a bare drive like d:, or no folder at all
    }
    let blocked_whole = ["c:\\windows", "c:\\users", "c:\\program files", "c:\\program files (x86)", "c:\\programdata"];
    if blocked_whole.contains(&p.as_str()) || p.starts_with("c:\\windows\\") {
        return false;
    }
    let parts: Vec<&str> = p.split('\\').collect();
    if parts.len() == 3 && parts[1] == "users" {
        return false; // the user profile root
    }
    let blocked_tails = ["\\downloads", "\\temp", "\\tmp", "\\desktop", "\\documents", "\\appdata", "\\local", "\\roaming"];
    !blocked_tails.iter().any(|t| p.ends_with(t))
}

/// What you give up by turning a TRADE-OFF or DANGEROUS switch off. Empty for safe ones.
pub fn cost_for(id: &str) -> &'static str {
    match id {
        "edge_memory_limit" => "Background tabs are discarded and reload when you open them.",
        "fast_startup" => "Boot is a few seconds slower on an SSD, much slower on a hard disk.",
        "startup_delay" => "On 8 GB, all startup apps start at once, so the first minute after sign-in can feel slower.",
        "memory_compression" => "More disk paging and slowdowns when RAM is nearly full.",
        "pagefile" => "Programs and Windows can crash when RAM runs out.",
        "ntfs_last_access" => "Programs that read last-access times (some backup tools) lose that data.",
        "ntfs_8dot3" => "A few very old installers may fail.",
        "ntfs_memory" => "Can slow the PC down when memory is tight.",
        "game_mode" => "Games may lose a little smoothness in 1% lows.",
        "timer_resolution" => "More battery drain and heat; blocks CPU power saving.",
        "mmcss_reserve" => "Background audio or downloads may stutter while you play.",
        "network_throttling" => "May raise CPU use during media playback.",
        "priority_separation" => "Background tasks get less CPU time.",
        "cpu_min_state" => "The CPU never slows down when idle: more heat, fan noise and power use.",
        "cpu_epp" => "More heat and fan noise when plugged in.",
        "intel_dtt" => "The laptop may run hotter or louder, because your maker's power limits are no longer enforced.",
        "hags" => "Some games and frame-generation features on supported GPUs need it on.",
        "nagle" => "Slightly more network packets; a little more CPU use while online.",
        "quiet_boot" => "A stuck boot looks like a black screen instead of a spinner.",
        "standby_clear" => "Programs re-read files from disk right after each clear, so apps can feel slower.",
        "defender_exclusions" => "Malware inside an excluded folder is not scanned.",
        "turbo_dc" => "Big apps open and exports run slower on battery.",
        "turbo_ac" => "Big apps open and exports run slower, even when plugged in.",
        "sysmain" => "Apps may open up to 2.7x slower after a restart.",
        "spooler" => "Printing and Print to PDF stop working.",
        "background_apps" => "Store apps stop notifying and syncing until you open them.",
        "memory_integrity" => "Weaker protection against malicious drivers and kernel attacks.",
        "x_wuauserv" => "No security updates until you turn it back on.",
        "x_bits" => "Updates and Store downloads can fail.",
        "x_trustedinstaller" => "Updates and optional features fail to install.",
        "x_firewall" => "Nothing blocks incoming network connections.",
        "x_defender" => "No antivirus protection.",
        "x_search" => "Search in Start and File Explorer stops working.",
        "x_hello_ngc" | "x_hello_ctn" => "PIN, fingerprint and face sign-in stop working. Make sure you know your password first.",
        "x_store" => "Cannot be reinstalled without resetting Windows. Apps from the Store can no longer be installed or updated.",
        _ => "",
    }
}

/// What stays locked: switching these off can stop Windows from starting, and a confirmation
/// screen cannot fix that. Shown under the danger zone.
pub const NEVER_TOUCHED: &[(&str, &str)] = &[
    ("Plug and Play, WMI, Themes, Start menu services", "Windows becomes unstable, or Start stops working. There is no switch for these."),
    ("App Installer, VCLibs, UI.Xaml, .NET & App Runtime packages", "Other apps depend on them, so there is no switch."),
    ("Edge WebView2 Runtime", "Widgets, Teams, Outlook and many other apps need it to run. There is no switch."),
    ("Windows Update and Defender 'off' registry hacks, DISM /ResetBase, `fsutil 8dot3name strip`", "They cannot be undone cleanly and can break updates or programs, so there is no switch."),
    ("msconfig 'Number of processors'", "Windows already uses every core. Setting a lower number can only cut performance, so there is no switch."),
    ("Stripped Windows builds (Tiny11 etc.)", "Not a setting. Updates commonly fail with error 0x800f081f."),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn ids_unique_and_nonempty() {
        let all = all();
        let mut seen = HashSet::new();
        for t in &all {
            assert!(seen.insert(t.id), "duplicate id {}", t.id);
            assert!(!t.actions.is_empty(), "{} has no actions", t.id);
        }
    }

    #[test]
    fn never_touches_protected_things() {
        let banned_services = ["wuauserv", "BITS", "TrustedInstaller", "WinDefend", "MpsSvc", "WSearch", "NgcSvc", "NgcCtnrSvc", "PlugPlay", "Winmgmt", "wscsvc"];
        let banned_pkgs = ["Microsoft.WindowsStore", "Microsoft.DesktopAppInstaller", "Microsoft.VCLibs", "Microsoft.UI.Xaml", "Microsoft.WindowsAppRuntime", "Microsoft.NET", "Microsoft.SecHealthUI", "WebView2", "MicrosoftWindows.Client.WebExperience"];
        for t in all() {
            if t.tier == Tier::Danger {
                continue; // the danger zone is allowed, behind a double confirmation
            }
            for a in &t.actions {
                match a {
                    Action::Service { name, .. } => assert!(!banned_services.iter().any(|b| b.eq_ignore_ascii_case(name)), "{name}"),
                    Action::Appx { package } => assert!(!banned_pkgs.iter().any(|b| package.starts_with(b)), "{package}"),
                    Action::Reg { path, off, .. } => {
                        // Delivery Optimization mode 100 breaks downloads.
                        if path.name == "DODownloadMode" {
                            assert_ne!(*off, RegValue::Dword(100));
                        }
                    }
                    Action::Power { .. } | Action::MemCompression | Action::Bcd { .. } | Action::StandbyTask | Action::DefenderExclusions | Action::RegEach { .. } => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod danger_tests {
    use super::*;

    #[test]
    fn every_risky_switch_states_its_cost() {
        for t in all() {
            if t.tier != Tier::Safe {
                assert!(!cost_for(t.id).is_empty(), "{} needs a cost line", t.id);
            }
        }
    }

    #[test]
    fn boot_critical_services_have_no_switch() {
        for t in all() {
            for a in &t.actions {
                if let Action::Service { name, .. } = a {
                    assert!(!["PlugPlay", "Winmgmt", "ProfSvc", "tiledatamodelsvc", "Themes", "LSM"].iter().any(|b| b.eq_ignore_ascii_case(name)), "{name}");
                }
            }
        }
    }
}

#[cfg(test)]
mod exclusion_tests {
    use super::exclusion_path_allowed as ok;

    #[test]
    fn defender_exclusion_guard() {
        assert!(ok(r"D:\Games\MyGame"));
        assert!(ok(r"C:\Games"));
        for bad in [r"C:\Users\me\Downloads", r"C:\Users\me", r"C:\Windows", r"C:\Windows\System32", r"C:\Users\me\AppData\Local\Temp", r"C:\", "", "D:", r"C:\Program Files"] {
            assert!(!ok(bad), "should refuse {bad}");
        }
    }
}
