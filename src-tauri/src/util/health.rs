use serde_json::{Value, json};
use std::{fs, path::Path, time::SystemTime};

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
    // Audit B9: statvfs instead of shelling out to `df` (faster, no PATH
    // or locale dependence). Used = (blocks - available) * block size,
    // matching df's accounting closely enough for a health readout.
    let disk = std::ffi::CString::new(destination.as_os_str().as_encoded_bytes())
        .ok()
        .and_then(|cpath| {
            let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
            if unsafe { libc::statvfs(cpath.as_ptr(), &mut stat) } != 0 {
                return None;
            }
            let bsize = stat.f_bsize as u64;
            let avail = stat.f_bavail as u64 * bsize;
            let used = (stat.f_blocks as u64)
                .saturating_mul(bsize)
                .saturating_sub(avail);
            Some([used, avail])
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
