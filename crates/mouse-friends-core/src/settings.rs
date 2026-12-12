//! Backward-compatible preferences. Unknown keys never reach application logic.
use serde_json::{Map, Value};
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::Path,
    sync::LazyLock,
};

static DEFAULTS: LazyLock<Map<String, Value>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../resources/defaults.json")).unwrap());
static LIMITS: LazyLock<BTreeMap<String, [f64; 2]>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../resources/limits.json")).unwrap());
static COLORS: LazyLock<BTreeMap<String, String>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../resources/colors.json")).unwrap());
pub fn defaults() -> Map<String, Value> {
    DEFAULTS.clone()
}
pub fn color(value: &str) -> Option<String> {
    if let Some(hex) = value.strip_prefix('#') {
        if !hex.is_ascii() || !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let rgb = match hex.len() {
            3 => hex.chars().flat_map(|c| [c, c]).collect(),
            6 => hex.to_owned(),
            8 => hex[2..].to_owned(),
            // QColor accepts 12-bit and 16-bit RGB components.
            9 | 12 => {
                let n = hex.len() / 3;
                let maximum = (1_u32 << (4 * n)) - 1;
                (0..3)
                    .map(|i| {
                        let channel = u32::from_str_radix(&hex[i * n..(i + 1) * n], 16).unwrap();
                        format!("{:02x}", (channel * 255 + maximum / 2) / maximum)
                    })
                    .collect()
            }
            _ => return None,
        };
        return Some(format!("#{}", rgb.to_lowercase()));
    }
    COLORS.get(&value.to_lowercase().replace(' ', "")).cloned()
}

pub fn normalize(values: &Value) -> Map<String, Value> {
    let mut result = defaults();
    for (key, default) in DEFAULTS.iter() {
        let value = &values[key];
        let valid = if default.is_boolean() {
            value.as_bool().map(Value::Bool)
        } else if let Some([low, high]) = LIMITS.get(key) {
            let number = match value {
                Value::String(s) => s.trim().parse::<f64>().ok(),
                Value::Bool(v) => Some(if *v { 1. } else { 0. }),
                _ => value.as_f64(),
            };
            number.filter(|v| v.is_finite()).map(|v| {
                let v = v.clamp(*low, *high);
                if default.is_i64() || default.is_u64() {
                    Value::from(v.round_ties_even() as i64)
                } else {
                    Value::from(v)
                }
            })
        } else if key.ends_with("_color") {
            value.as_str().and_then(color).map(Value::String)
        } else if key == "rest_style" {
            value
                .as_str()
                .filter(|v| ["sofa", "bed", "extended_sofa", "extended_bed"].contains(v))
                .map(|v| Value::from(v))
        } else if key == "home_mode" {
            value
                .as_str()
                .filter(|v| ["mansion", "nostalgia"].contains(v))
                .map(|v| Value::from(v))
        } else if key == "spider_previous_theme" {
            value
                .as_str()
                .map(|v| Value::from(v.chars().take(256).collect::<String>()))
        } else if key == "rest_shortcut" {
            // Portable Qt key spelling is supplied by the shortcut editor.
            // Do not silently replace a user's valid custom key sequence.
            value.as_str().map(Value::from)
        } else {
            None
        };
        if let Some(value) = valid {
            result.insert(key.clone(), value);
        }
    }
    result
}

pub fn load(path: &Path) -> Map<String, Value> {
    let value = fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .unwrap_or(Value::Null);
    normalize(&value)
}

pub fn save(path: &Path, settings: &Map<String, Value>) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("Preferences need a parent directory"))?;
    fs::create_dir_all(parent)?;
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    let write = (|| {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        options.mode(0o600);
        let mut file = options.open(&temporary)?;
        serde_json::to_writer_pretty(&mut file, settings)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        fs::rename(&temporary, path)?;
        #[cfg(unix)]
        std::fs::File::open(parent)?.sync_all()?;
        Ok(())
    })();
    if write.is_err() {
        let _ = fs::remove_file(temporary);
    }
    write
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn strict_booleans_safe_numbers_and_original_defaults() {
        let result = normalize(&json!({"enabled":"false","offset_x":999,"offset_y":-999,
            "scale":"bad","max_size":23.5,"response_ms":null,"spider_joints":8,
            "body_color":"#Fa0","stripe_color":"bad color","rest_color":"red",
            "rest_style":"invalid","home_mode":"mansion","unknown":true}));
        assert_eq!(result["enabled"], true);
        assert_eq!(result["offset_x"], 400);
        assert_eq!(result["offset_y"], -400);
        assert_eq!(result["scale"], 0.64);
        assert_eq!(result["max_size"], 24);
        assert_eq!(result["spider_joints"], 3);
        assert_eq!(result["orbit_count"], 1);
        assert_eq!(result["response_ms"], 95);
        assert_eq!(result["body_color"], "#ffaa00");
        assert_eq!(result["stripe_color"], "#2d230f");
        assert_eq!(result["rest_color"], "#ff0000");
        assert_eq!(result["rest_style"], "sofa");
        assert!(!result.contains_key("unknown"));
        assert_eq!(result.len(), DEFAULTS.len());
    }

    #[test]
    fn orbit_count_is_bounded_and_defaults_for_legacy_preferences() {
        let legacy = normalize(&json!({"orbit_enabled": true}));
        assert_eq!(legacy["orbit_count"], 1);
        assert_eq!(normalize(&json!({"orbit_count": 0}))["orbit_count"], 1);
        assert_eq!(normalize(&json!({"orbit_count": 99}))["orbit_count"], 5);
    }
    #[test]
    fn save_roundtrip_never_changes_an_existing_users_preferences() {
        let directory =
            std::env::temp_dir().join(format!("mouse-friends-settings-{}", std::process::id()));
        let path = directory.join("settings.json");
        let options = normalize(
            &json!({"rest_style":"extended_bed","rest_shortcut":"Ctrl+Alt+Home",
            "orbit_enabled":true,"offset_x":-77,"rest_color":"#e60000","spider_mode":true}),
        );
        save(&path, &options).unwrap();
        assert_eq!(load(&path), options);
        fs::write(&path, b"incomplete{").unwrap();
        assert_eq!(load(&path), defaults());
        fs::remove_dir_all(directory).unwrap();
    }
}
