//! Hardware and Windows checks. Research on low-end laptops found that the biggest wins are
//! not tweaks: a current Windows build (26H2 cut idle RAM by ~1.3-1.7 GB on an 8 GB laptop)
//! and a second RAM stick when the laptop runs in single-channel mode.

use serde::Deserialize;

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "PascalCase")]
pub struct Module {
    #[serde(rename = "CapacityMB")]
    pub capacity_mb: u64,
    pub speed: u32,
    #[serde(rename = "Type")]
    pub kind: u32,
    #[serde(default)]
    #[allow(dead_code)]
    pub locator: String,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "PascalCase")]
pub struct Diag {
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub build: String,
    #[serde(default)]
    pub ubr: u32,
    #[serde(default)]
    pub display_version: String,
    #[serde(rename = "TotalMB", default)]
    pub total_mb: u64,
    #[serde(rename = "FreeMB", default)]
    pub free_mb: u64,
    #[serde(default, deserialize_with = "one_or_many")]
    pub modules: Vec<Module>,
    #[serde(default)]
    pub slots: u32,
    #[serde(default)]
    pub gpu: String,
}

/// PowerShell 5.1 may write a one-element array as a plain object.
fn one_or_many<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Module>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        Many(Vec<Module>),
        One(Module),
        Null,
    }
    Ok(match OneOrMany::deserialize(d)? {
        OneOrMany::Many(v) => v,
        OneOrMany::One(m) => vec![m],
        OneOrMany::Null => vec![],
    })
}

pub fn parse(json: &str) -> Result<Diag, String> {
    serde_json::from_str(json.trim()).map_err(|e| format!("couldn't read hardware info: {e}"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Good,
    Tip,
    Warn,
}

#[derive(Clone, Debug)]
pub struct Finding {
    pub level: Level,
    pub title: String,
    pub detail: String,
    /// Optional (button label, URI) to act on it.
    pub action: Option<(&'static str, &'static str)>,
}

fn ram_type(t: u32) -> &'static str {
    match t {
        26 => "DDR4",
        34 => "DDR5",
        24 => "DDR3",
        _ => "",
    }
}

/// Microsoft's 8 GB memory improvements need build 26300.9818 or later.
const MIN_BUILD: (u32, u32) = (26300, 9818);

pub fn findings(d: &Diag) -> Vec<Finding> {
    let mut f = Vec::new();

    // Windows build
    let build: u32 = d.build.parse().unwrap_or(0);
    let ver = format!("Windows 11 {} (build {}.{})", d.display_version, d.build, d.ubr);
    if (build, d.ubr) >= MIN_BUILD {
        f.push(Finding { level: Level::Good, title: format!("{ver} is up to date"), detail: "This build includes Microsoft's memory savings for 8 GB PCs. Keep 'Get the latest updates as soon as they're available' turned on in Windows Update.".into(), action: None });
    } else if build > 0 {
        f.push(Finding {
            level: Level::Warn,
            title: format!("Update Windows: you're on {ver}"),
            detail: "Version 26H2 (build 26300.9818 or later) used about 1.3-1.7 GB less RAM at idle in an 8 GB laptop test, more than all the switches in this app combined. In Windows Update, turn on 'Get the latest updates as soon as they're available' and install everything.".into(),
            action: Some(("Open Windows Update", "ms-settings:windowsupdate")),
        });
    }

    // RAM amount
    if d.total_mb > 0 {
        let gb = (d.total_mb as f64 / 1024.0).round();
        let used = 100.0 - (d.free_mb as f64 / d.total_mb as f64 * 100.0);
        let level = if d.total_mb <= 8 * 1024 + 512 { Level::Tip } else { Level::Good };
        f.push(Finding {
            level,
            title: format!("{gb:.0} GB RAM, {used:.0}% in use right now"),
            detail: if level == Level::Tip {
                "8 GB is tight for Windows 11 plus a browser. The switches under 'AI & web extras' and removing the Copilot app free the most memory.".into()
            } else {
                "Enough memory for normal use.".into()
            },
            action: None,
        });
    }

    // Single-channel memory
    let n = d.modules.len();
    if n == 1 && d.slots >= 2 {
        let m = &d.modules[0];
        let kind = ram_type(m.kind);
        let gpu_note = if d.gpu.to_ascii_lowercase().contains("uhd") && d.gpu.to_ascii_lowercase().contains("intel") {
            " It is also why your graphics show as 'Intel UHD' instead of Iris Xe."
        } else {
            ""
        };
        f.push(Finding {
            level: Level::Warn,
            title: "One RAM stick: memory runs at half speed (single-channel)".into(),
            detail: format!(
                "You have one {} MB {kind} stick at {} MT/s and a free slot. Adding a matching second stick ({} MB {kind}-{} SO-DIMM) doubles memory bandwidth, which no software setting can do.{gpu_note}",
                m.capacity_mb, m.speed, m.capacity_mb, m.speed
            ),
            action: None,
        });
    } else if n >= 2 {
        f.push(Finding { level: Level::Good, title: format!("{n} RAM sticks: dual-channel"), detail: "Memory runs at full speed.".into(), action: None });
    }

    if d.model.to_ascii_lowercase().contains("travelmate") {
        f.push(Finding {
            level: Level::Tip,
            title: format!("Acer {}", d.model.trim_start_matches("Acer").trim()),
            detail: "Keep AcerSense / TravelMate Sense (or Quick Access) installed: it switches Acer's performance and fan modes. 'Quiet' or 'Normal' mode is only about 5% slower than 'Performance' and much cooler.".into(),
            action: None,
        });
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_stick_travelmate() {
        let d = parse(r#"{"Model":"Acer TravelMate P216-51","Build":"26200","Ubr":"7000","DisplayVersion":"25H2","TotalMB":8192,"FreeMB":2900,"Modules":{"CapacityMB":8192,"Speed":3200,"Type":26,"Locator":"A"},"Slots":2,"Gpu":"Intel(R) UHD Graphics"}"#.replace("\"Ubr\":\"7000\"", "\"Ubr\":7000").as_str()).unwrap();
        let f = findings(&d);
        assert!(f.iter().any(|x| x.title.starts_with("Update Windows")));
        assert!(f.iter().any(|x| x.title.contains("single-channel") && x.detail.contains("DDR4-3200")));
        assert!(f.iter().any(|x| x.detail.contains("AcerSense")));
    }

    #[test]
    fn current_build_dual_channel() {
        let d = parse(r#"{"Model":"X","Build":"26300","Ubr":9900,"DisplayVersion":"26H2","TotalMB":16000,"FreeMB":9000,"Modules":[{"CapacityMB":8192,"Speed":5200,"Type":34},{"CapacityMB":8192,"Speed":5200,"Type":34}],"Slots":2,"Gpu":"Intel Graphics"}"#).unwrap();
        let f = findings(&d);
        assert!(f.iter().all(|x| x.level != Level::Warn));
    }
}
