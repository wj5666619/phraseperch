use crate::models::Settings;
use std::fs;
use std::path::Path;

pub fn load(data_dir: &Path) -> Settings {
    let p = data_dir.join("settings.json");
    let mut settings = match fs::read_to_string(p) {
        Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
        Err(_) => Settings::default(),
    };
    settings.normalize();
    settings
}

pub fn save(data_dir: &Path, settings: &Settings) -> Result<(), String> {
    let p = data_dir.join("settings.json");
    let s = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    fs::write(p, s).map_err(|e| e.to_string())
}
