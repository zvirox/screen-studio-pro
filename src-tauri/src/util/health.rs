use serde_json::{Value, json};
use std::{fs, path::Path, process::Command, time::SystemTime};

fn number(path: &Path) -> Option<u64> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

pub fn sample(destination: &Path) -> Value {
    let stat = fs::read_to_string("/proc/stat").unwrap_or_default();
    let ticks: Vec<u64> = stat
        .lines()
        .next()
        .unwrap_or_default()
        .split_whitespace()
        .skip(1)
        .take(8)
        .filter_map(|v| v.parse().ok())
        .collect();
    let mem = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let kib = |key: &str| -> Option<u64> {
        mem.lines()
            .find_map(|line| line.strip_prefix(key))?
            .split_whitespace()
            .next()?
            .parse()
            .ok()
    };
    let total = kib("MemTotal:");
    let used = total
        .zip(kib("MemAvailable:"))
        .map(|(t, a)| t.saturating_sub(a));
    let disk = Command::new("df")
        .args(["-B1", "--output=used,avail", "--"])
        .arg(destination)
        .env("LC_ALL", "C")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            let s = String::from_utf8(o.stdout).ok()?;
            let mut parts = s.lines().nth(1)?.split_whitespace();
            Some([
                parts.next()?.parse::<u64>().ok()?,
                parts.next()?.parse().ok()?,
            ])
        });
    let mut temperatures = Vec::new();
    for device in fs::read_dir("/sys/class/hwmon")
        .into_iter()
        .flatten()
        .flatten()
    {
        let root = device.path();
        let chip = fs::read_to_string(root.join("name")).unwrap_or_default();
        for file in fs::read_dir(&root).into_iter().flatten().flatten() {
            let name = file.file_name();
            let Some(channel) = name
                .to_str()
                .and_then(|s| s.strip_suffix("_input"))
                .filter(|s| s.starts_with("temp"))
            else {
                continue;
            };
            if let Some(value) = number(&file.path()) {
                let label = fs::read_to_string(root.join(format!("{channel}_label")))
                    .unwrap_or_else(|_| channel.into());
                temperatures.push(json!({"name":format!("{} · {}",chip.trim(), label.trim()),"value":value as f64 / 1000.0}));
            }
        }
    }
    let gpus: Vec<_> = fs::read_dir("/sys/class/drm")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|d| {
            let v = number(&d.path().join("device/gpu_busy_percent"))?;
            let name = d.file_name().to_str()?.to_string();
            name.strip_prefix("card")?.parse::<usize>().ok()?;
            Some(json!({"name":name,"value":v}))
        })
        .collect();
    json!({"at":SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis() as u64,
        "cpu":(ticks.len()>=5).then(|| [ticks.iter().sum::<u64>(),ticks[3]+ticks[4]]),
        "ramUsed":used,"ramTotal":total,"disk":disk,"path":destination,"gpus":gpus,"temperatures":temperatures})
}
