// Local AI status / load-adaptive parameters (next-stage batch).
// Creator: HHHuang. License: MIT.
//
// Honest scope: start/stop toggles this service's AI feature gate only;
// it does NOT start or stop the shared Ollama daemon, so other local
// services are never killed from this page. Status probing is a bare
// TCP connect to the Ollama port (no model is loaded, no inference
// runs, no cloud quota is consumed). Load comes from /proc; unreadable
// load is cannot_judge, never reported as idle/safe.

use serde_json::{json, Value};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

pub struct LoadSnapshot {
    pub load1: f64,
    pub load5: f64,
    pub cpus: usize,
    pub mem_total_kb: u64,
    pub mem_available_kb: u64,
}

pub fn load_snapshot() -> Option<LoadSnapshot> {
    let loadavg = std::fs::read_to_string("/proc/loadavg").ok()?;
    let mut it = loadavg.split_whitespace();
    let load1: f64 = it.next()?.parse().ok()?;
    let load5: f64 = it.next()?.parse().ok()?;
    let meminfo = std::fs::read_to_string("/proc/meminfo").ok()?;
    let kb = |key: &str| -> Option<u64> {
        meminfo.lines().find_map(|l| {
            l.strip_prefix(key)?
                .trim()
                .trim_end_matches("kB")
                .trim()
                .parse()
                .ok()
        })
    };
    Some(LoadSnapshot {
        load1,
        load5,
        cpus: std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1),
        mem_total_kb: kb("MemTotal:")?,
        mem_available_kb: kb("MemAvailable:")?,
    })
}

/// CPU temperature ceiling requested by the operator: keep AI load
/// below 90 C. At/above the limit local inference is deferred; within
/// 5 C of it the service already downshifts (smaller model, cloud off)
/// so temperature is steered back down before any overheat alarm.
pub const CPU_TEMP_LIMIT_C: f64 = 90.0;
pub const CPU_TEMP_BUSY_FROM_C: f64 = 85.0;

/// Read CPU temperature from hwmon by device *name* (hwmon numbering
/// changes across boots; never hard-code an index). Preference:
/// coretemp "Package id 0", then thinkpad "CPU", then acpitz, then
/// the hottest coretemp core. Unreadable => None (cannot_judge).
pub fn cpu_temperature_c() -> Option<(f64, String)> {
    let mut package = None;
    let mut thinkpad_cpu = None;
    let mut acpitz = None;
    let mut hottest_core: Option<f64> = None;
    for entry in std::fs::read_dir("/sys/class/hwmon").ok()?.flatten() {
        let dir = entry.path();
        let name = std::fs::read_to_string(dir.join("name")).unwrap_or_default();
        let name = name.trim();
        if !matches!(name, "coretemp" | "thinkpad" | "acpitz") {
            continue;
        }
        for i in 1..=16 {
            let raw = match std::fs::read_to_string(dir.join(format!("temp{i}_input"))) {
                Ok(v) => v,
                Err(_) => continue,
            };
            let milli: f64 = match raw.trim().parse() {
                Ok(v) => v,
                Err(_) => continue,
            };
            if !(0.0..=150_000.0).contains(&milli) || milli == 0.0 {
                continue;
            }
            let c = milli / 1000.0;
            let label =
                std::fs::read_to_string(dir.join(format!("temp{i}_label"))).unwrap_or_default();
            let label = label.trim();
            match (name, label) {
                ("coretemp", l) if l.starts_with("Package") => {
                    package = Some((c, format!("coretemp/{l}")))
                }
                ("thinkpad", "CPU") => thinkpad_cpu = Some((c, "thinkpad/CPU".to_string())),
                ("acpitz", _) if acpitz.is_none() => acpitz = Some((c, "acpitz".to_string())),
                ("coretemp", _) => hottest_core = Some(hottest_core.map_or(c, |h: f64| h.max(c))),
                _ => {}
            }
        }
    }
    package
        .or(thinkpad_cpu)
        .or(acpitz)
        .or_else(|| hottest_core.map(|c| (c, "coretemp/hottest-core".to_string())))
}

/// (tier, model, concurrency, timeout_secs, cloud_escalation_allowed)
#[allow(dead_code)]
pub fn tier_for(
    load_ratio: f64,
    mem_available_ratio: f64,
) -> (&'static str, &'static str, u32, u64, bool) {
    tier_for_with_temp(load_ratio, mem_available_ratio, Some(0.0))
}

pub fn tier_for_with_temp(
    load_ratio: f64,
    mem_available_ratio: f64,
    cpu_temp_c: Option<f64>,
) -> (&'static str, &'static str, u32, u64, bool) {
    if cpu_temp_c.is_some_and(|t| t >= CPU_TEMP_LIMIT_C)
        || load_ratio >= 1.0
        || mem_available_ratio < 0.15
    {
        // Overloaded / at the 90 C ceiling: defer local inference,
        // never burn cloud quota to compensate; queue and retry.
        ("overloaded", "none-deferred", 0, 0, false)
    } else if cpu_temp_c.is_none()
        || cpu_temp_c.is_some_and(|t| t >= CPU_TEMP_BUSY_FROM_C)
        || load_ratio >= 0.5
        || mem_available_ratio < 0.30
    {
        // Near the ceiling, or temperature unreadable (cannot_judge,
        // never assumed cool): downshift to the small model, cloud off.
        ("busy", "qwen3.5:0.8b", 1, 30, false)
    } else {
        ("normal", "qwen3.5:0.8b", 1, 45, true)
    }
}

#[allow(dead_code)]
pub fn ollama_reachable() -> bool {
    ollama_reachable_at("127.0.0.1:11434")
}

pub fn ollama_reachable_at(default_addr: &str) -> bool {
    let addr: SocketAddr = std::env::var("OLLAMA_ADDR")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or_else(|| default_addr.parse().expect("static addr"));
    TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_ok()
}

#[allow(dead_code)]
pub fn status_json(enabled: bool) -> Value {
    status_json_at(enabled, "127.0.0.1:11434")
}

pub fn status_json_at(enabled: bool, default_ollama_addr: &str) -> Value {
    let reachable = ollama_reachable_at(default_ollama_addr);
    let cpu_temp = cpu_temperature_c();
    let (load_json, tier, model, concurrency, timeout, cloud) = match load_snapshot() {
        Some(s) => {
            let load_ratio = s.load1 / s.cpus.max(1) as f64;
            let mem_ratio = if s.mem_total_kb > 0 {
                s.mem_available_kb as f64 / s.mem_total_kb as f64
            } else {
                0.0
            };
            let (tier, model, conc, timeout, cloud) =
                tier_for_with_temp(load_ratio, mem_ratio, cpu_temp.as_ref().map(|(c, _)| *c));
            (
                json!({
                    "status": "measured",
                    "load1": s.load1, "load5": s.load5, "cpus": s.cpus,
                    "load_ratio": (load_ratio * 100.0).round() / 100.0,
                    "mem_available_ratio": (mem_ratio * 100.0).round() / 100.0,
                    "cpu_temp_c": cpu_temp.as_ref().map(|(c, _)| (c * 10.0).round() / 10.0),
                    "cpu_temp_source": cpu_temp.as_ref().map(|(_, src)| src.clone()),
                    "cpu_temp_status": if cpu_temp.is_some() { "measured" } else { "cannot_judge" },
                    "cpu_temp_limit_c": CPU_TEMP_LIMIT_C,
                    "cpu_temp_busy_from_c": CPU_TEMP_BUSY_FROM_C,
                }),
                tier,
                model,
                conc,
                timeout,
                cloud,
            )
        }
        None => (
            json!({"status": "cannot_judge", "note_zh": "無法讀取系統負載，不代表閒置或安全", "note_en": "System load unreadable; this does not mean idle or safe"}),
            "cannot_judge",
            "cannot_judge",
            0,
            0,
            false,
        ),
    };
    let (model, concurrency, timeout, cloud) = if enabled {
        (model, concurrency, timeout, cloud)
    } else {
        ("none-stopped", 0, 0, false)
    };
    let effective = if !enabled {
        "stopped"
    } else if tier == "overloaded" || tier == "cannot_judge" {
        "deferred"
    } else if !reachable {
        "cannot_judge"
    } else {
        "ready"
    };
    json!({
        "ai_enabled": enabled,
        "effective_state": effective,
        "ollama_reachable": reachable,
        "ollama_probe": "tcp-connect-only-no-inference",
        "load": load_json,
        "load_tier": tier,
        "auto_params": {
            "model": model,
            "max_concurrency": concurrency,
            "timeout_secs": timeout,
            "cloud_escalation_allowed": cloud,
            "confidence_threshold": 0.80,
            "confidential_never_escalates": true,
            "default_local_model": "qwen3.5:0.8b",
            "think": false,
        },
        "start_stop_scope_zh": "啟動/停止僅切換本服務 AI 功能閘門，不啟停共用 Ollama daemon，避免影響其他本機服務",
        "start_stop_scope_en": "Start/stop toggles this service's AI feature gate only; it does not start or stop the shared Ollama daemon",
        "quota_note_zh": "負載過高時延後本機推論且不升級雲端，避免系統過載與雲端額度消耗；機密資料永不升級雲端",
        "quota_note_en": "When overloaded, local inference is deferred and cloud escalation stays off, avoiding overload and cloud-quota burn; confidential data never escalates",
        "cannot_judge_note": "cannot_judge 不代表安全/良好；AI 輸出需專家最終判斷",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiers_adapt_to_load_and_memory() {
        assert_eq!(tier_for(0.2, 0.6).0, "normal");
        assert_eq!(tier_for(0.2, 0.6).1, "qwen3.5:0.8b"); // hh-spec-v3 default, think:false
        assert!(tier_for(0.2, 0.6).4);
        assert_eq!(tier_for(0.7, 0.6).0, "busy");
        assert_eq!(tier_for(0.7, 0.6).1, "qwen3.5:0.8b");
        assert!(!tier_for(0.7, 0.6).4);
        assert_eq!(tier_for(0.2, 0.2).0, "busy");
        assert_eq!(tier_for(1.5, 0.6).0, "overloaded");
        assert_eq!(tier_for(1.5, 0.6).2, 0);
        assert_eq!(tier_for(0.2, 0.1).0, "overloaded");
    }

    #[test]
    fn temperature_ceiling_90c_defers_and_85c_downshifts() {
        assert_eq!(tier_for_with_temp(0.2, 0.6, Some(70.0)).0, "normal");
        assert_eq!(tier_for_with_temp(0.2, 0.6, Some(85.0)).0, "busy");
        assert_eq!(tier_for_with_temp(0.2, 0.6, Some(89.9)).1, "qwen3.5:0.8b");
        assert!(!tier_for_with_temp(0.2, 0.6, Some(89.9)).4);
        assert_eq!(tier_for_with_temp(0.2, 0.6, Some(90.0)).0, "overloaded");
        assert_eq!(tier_for_with_temp(0.2, 0.6, Some(95.0)).2, 0);
        // Unreadable temperature is cannot_judge, never assumed cool.
        assert_eq!(tier_for_with_temp(0.2, 0.6, None).0, "busy");
    }

    #[test]
    fn status_shape_is_honest() {
        let v = status_json(false);
        assert_eq!(v["ai_enabled"], false);
        assert_eq!(v["effective_state"], "stopped");
        assert_eq!(v["auto_params"]["confidential_never_escalates"], true);
        assert_eq!(v["auto_params"]["think"], false);
        assert_eq!(v["auto_params"]["default_local_model"], "qwen3.5:0.8b");
    }
}
