//! Profili: insiemi di valori salvati per una camera, in un file JSON nella
//! cartella di configurazione dell'utente.

use crate::{ControlId, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub camera_id: String,
    pub values: BTreeMap<ControlId, i64>,
    /// Da applicare all'avvio e ogni volta che la camera ricompare.
    #[serde(default)]
    pub load_at_start: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Ogni quanti secondi riscrivere i valori del profilo attivo (0 = mai).
    #[serde(default)]
    pub rewrite_interval_secs: u64,
    /// Ogni quanti secondi rileggere i valori in automatico (0 = mai).
    #[serde(default)]
    pub read_auto_interval_secs: u64,
    #[serde(default)]
    pub hide_tray_icon: bool,
    /// Due camere collegate: ogni modifica a una viene tradotta sull'altra.
    #[serde(default)]
    pub linked_cameras: Option<(String, String)>,
    /// Scorciatoie globali: combinazione di tasti -> nome del profilo.
    #[serde(default)]
    pub shortcuts: Vec<Shortcut>,
    /// Profilo automatico quando si apre un'app.
    #[serde(default)]
    pub app_rules: Vec<AppRule>,
    /// Interfaccia di comando locale (solo 127.0.0.1) per OBS e Stream Deck.
    #[serde(default)]
    pub api_enabled: bool,
    #[serde(default = "default_api_port")]
    pub api_port: u16,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            rewrite_interval_secs: 0,
            read_auto_interval_secs: 0,
            hide_tray_icon: false,
            linked_cameras: None,
            shortcuts: Vec::new(),
            app_rules: Vec::new(),
            api_enabled: false,
            api_port: DEFAULT_API_PORT,
        }
    }
}

pub const DEFAULT_API_PORT: u16 = 47800;

fn default_api_port() -> u16 {
    DEFAULT_API_PORT
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Shortcut {
    /// Formato Tauri, es. "CommandOrControl+Alt+1".
    pub accelerator: String,
    pub profile: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct AppRule {
    /// Nome del processo o parte di esso, es. "obs", "zoom", "FaceTime".
    pub app: String,
    pub profile: String,
}

/// File di esportazione dei profili.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ProfilesFile {
    pub format: String,
    pub version: u32,
    pub profiles: Vec<Profile>,
}

pub const PROFILES_FORMAT: &str = "gregcam-profiles";

impl ProfilesFile {
    pub fn new(profiles: Vec<Profile>) -> Self {
        ProfilesFile { format: PROFILES_FORMAT.into(), version: 1, profiles }
    }

    pub fn parse(text: &str) -> Result<Self> {
        let f: ProfilesFile = serde_json::from_str(text)?;
        if f.format != PROFILES_FORMAT {
            return Err(crate::Error::Unsupported("file non riconosciuto: non è un file di profili GregCamSettings"));
        }
        Ok(f)
    }
}

/// Cartella di configurazione. Fino alla 0.3 l'app si chiamava GregCam e usava
/// la cartella "GregCam": al primo avvio viene spostata nella nuova.
const CONFIG_DIR: &str = "GregCamSettings";
const LEGACY_CONFIG_DIR: &str = "GregCam";

fn migrate_legacy_dir(old: &std::path::Path, new: &std::path::Path) {
    let old_file = old.join("profiles.json");
    if new.join("profiles.json").exists() || !old_file.exists() {
        return;
    }
    if !new.exists() && std::fs::rename(old, new).is_ok() {
        return;
    }
    // Rinomina non riuscita (cartella nuova gia presente o su un altro disco): copio il file.
    if std::fs::create_dir_all(new).is_ok() {
        let _ = std::fs::copy(&old_file, new.join("profiles.json"));
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfileStore {
    #[serde(default)]
    pub profiles: Vec<Profile>,
    #[serde(default)]
    pub settings: Settings,
    #[serde(skip)]
    path: Option<PathBuf>,
}

impl ProfileStore {
    pub fn default_path() -> PathBuf {
        let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        let dir = base.join(CONFIG_DIR);
        migrate_legacy_dir(&base.join(LEGACY_CONFIG_DIR), &dir);
        dir.join("profiles.json")
    }

    pub fn load() -> Result<Self> {
        Self::load_from(Self::default_path())
    }

    pub fn load_from(path: PathBuf) -> Result<Self> {
        let mut store: ProfileStore = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => ProfileStore::default(),
            Err(e) => return Err(e.into()),
        };
        store.path = Some(path);
        Ok(store)
    }

    pub fn save(&self) -> Result<()> {
        let path = self.path.clone().unwrap_or_else(Self::default_path);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, path)?;
        Ok(())
    }

    pub fn for_camera<'a>(&'a self, camera_id: &'a str) -> impl Iterator<Item = &'a Profile> + 'a {
        self.profiles.iter().filter(move |p| p.camera_id == camera_id)
    }

    /// Il profilo da caricare all'avvio per questa camera, se c'e.
    pub fn startup_profile<'a>(&'a self, camera_id: &'a str) -> Option<&'a Profile> {
        self.for_camera(camera_id).find(|p| p.load_at_start)
    }

    /// Inserisce o sostituisce (stesso nome e stessa camera).
    pub fn upsert(&mut self, profile: Profile) {
        if profile.load_at_start {
            for p in self.profiles.iter_mut().filter(|p| p.camera_id == profile.camera_id) {
                p.load_at_start = false;
            }
        }
        match self
            .profiles
            .iter_mut()
            .find(|p| p.camera_id == profile.camera_id && p.name == profile.name)
        {
            Some(existing) => *existing = profile,
            None => self.profiles.push(profile),
        }
    }

    pub fn remove(&mut self, camera_id: &str, name: &str) -> bool {
        let before = self.profiles.len();
        self.profiles.retain(|p| !(p.camera_id == camera_id && p.name == name));
        before != self.profiles.len()
    }

    pub fn set_load_at_start(&mut self, camera_id: &str, name: Option<&str>) {
        for p in self.profiles.iter_mut().filter(|p| p.camera_id == camera_id) {
            p.load_at_start = Some(p.name.as_str()) == name;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(name: &str, start: bool) -> Profile {
        Profile {
            name: name.into(),
            camera_id: "cam".into(),
            values: BTreeMap::from([(ControlId::Brightness, 10)]),
            load_at_start: start,
        }
    }

    #[test]
    fn only_one_startup_profile_per_camera() {
        let mut s = ProfileStore::default();
        s.upsert(profile("a", true));
        s.upsert(profile("b", true));
        assert_eq!(s.startup_profile("cam").unwrap().name, "b");
        assert_eq!(s.for_camera("cam").filter(|p| p.load_at_start).count(), 1);
    }

    #[test]
    fn save_and_load() {
        let dir = std::env::temp_dir().join(format!("gregcam-test-{}", std::process::id()));
        let path = dir.join("profiles.json");
        let mut s = ProfileStore::load_from(path.clone()).unwrap();
        s.upsert(profile("a", true));
        s.save().unwrap();
        let loaded = ProfileStore::load_from(path).unwrap();
        assert_eq!(loaded.profiles, s.profiles);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn legacy_config_dir_is_moved() {
        let base = std::env::temp_dir().join(format!("gcs-migr-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (old, new) = (base.join("GregCam"), base.join("GregCamSettings"));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("profiles.json"), b"{}").unwrap();
        migrate_legacy_dir(&old, &new);
        assert!(new.join("profiles.json").exists());
        assert!(!old.exists());
        // Una seconda volta non tocca nulla.
        migrate_legacy_dir(&old, &new);
        assert!(new.join("profiles.json").exists());
        std::fs::remove_dir_all(&base).unwrap();
    }
}
