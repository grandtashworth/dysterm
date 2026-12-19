//! The machine's report on itself, along the foot of the console. The readings
//! are real; only the maintenance record is a matter of opinion.

use std::fs;
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plant {
    power: Option<String>,
    core: Option<i64>,
    load: Option<String>,
}

impl Plant {
    pub fn read() -> Self {
        Self {
            power: power(Path::new("/sys/class/power_supply")),
            core: core(Path::new("/sys/class/thermal")),
            load: fs::read_to_string("/proc/loadavg")
                .ok()
                .and_then(|s| s.split_whitespace().next().map(str::to_string)),
        }
    }

    pub fn line(&self) -> String {
        let mut parts = Vec::new();
        parts.extend(self.power.as_ref().map(|p| format!("POWER: {p}")));
        parts.extend(self.core.map(|c| format!("CORE: {c}C")));
        parts.extend(self.load.as_ref().map(|l| format!("LOAD: {l}")));
        parts.push("LAST MAINTENANCE: UNKNOWN".into());
        parts.join(" · ")
    }
}

fn read(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

fn power(dir: &Path) -> Option<String> {
    let mut mains = false;
    let mut battery = None;
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let at = entry.path();
        // A wireless mouse has a battery too, but it does not run the machine.
        if read(&at.join("scope")).as_deref() == Some("Device") {
            continue;
        }
        match read(&at.join("type")).as_deref() {
            Some("Mains" | "USB") => mains |= read(&at.join("online")).as_deref() == Some("1"),
            Some("Battery") => battery = battery.or_else(|| read(&at.join("capacity"))),
            _ => {}
        }
    }
    Some(match (mains, battery) {
        (false, Some(charge)) => format!("BATTERY {charge}%"),
        _ => "MAINS".into(),
    })
}

/// Hottest sensor, in degrees.
fn core(dir: &Path) -> Option<i64> {
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("thermal_zone"))
        .filter_map(|e| read(&e.path().join("temp"))?.parse::<i64>().ok())
        .map(|milli| milli / 1000)
        .filter(|c| (1..150).contains(c))
        .max()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn always_has_something_to_say() {
        assert_eq!(Plant::default().line(), "LAST MAINTENANCE: UNKNOWN");
        let p = Plant { power: Some("MAINS".into()), core: Some(54), load: Some("0.42".into()) };
        assert_eq!(p.line(), "POWER: MAINS · CORE: 54C · LOAD: 0.42 · LAST MAINTENANCE: UNKNOWN");
    }

    #[test]
    fn reads_sensors() {
        let dir = std::env::temp_dir().join(format!("dysterm-plant-{}", std::process::id()));
        let put = |path: &str, text: &str| {
            let p = dir.join(path);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        };
        put("power/AC/type", "Mains\n");
        put("power/AC/online", "0\n");
        put("power/BAT0/type", "Battery\n");
        put("power/BAT0/capacity", "63\n");
        put("power/mouse/type", "Battery\n");
        put("power/mouse/scope", "Device\n");
        put("power/mouse/capacity", "5\n");
        put("thermal/thermal_zone0/temp", "41000\n");
        put("thermal/thermal_zone1/temp", "54500\n");
        put("thermal/cooling_device0/temp", "99000\n");
        assert_eq!(power(&dir.join("power")).unwrap(), "BATTERY 63%");
        put("power/AC/online", "1\n");
        assert_eq!(power(&dir.join("power")).unwrap(), "MAINS");
        assert_eq!(core(&dir.join("thermal")), Some(54));
        assert_eq!(core(&dir.join("nowhere")), None);
        fs::remove_dir_all(&dir).unwrap();
    }
}
