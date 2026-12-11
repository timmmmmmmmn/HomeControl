//! Instellingen en inloggegevens, als JSON in de app-map.

use crate::auth::Creds;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub creds: Option<Creds>,
    /// favorieten in volgorde
    pub favorites: Vec<String>,
    /// 0 systeem, 1 licht, 2 donker
    pub theme: i32,
    pub auto_update: bool,
    pub update_checked: i64,
    pub show_hidden: bool,
    /// Quick Settings-tegels (index = tegel 1..N)
    pub tiles: Vec<String>,
    /// widget-id → entiteiten
    pub widgets: Vec<(i32, Vec<String>)>,
    pub haptics: bool,
    pub mobile_app: Option<MobileApp>,
    pub assist_pipeline: String,
    pub recent_search: Vec<String>,
    pub media_player: String,
    pub favorites_set: bool,
    /// opbouw van het Thuis-scherm; leeg = standaard
    pub home: Vec<Block>,
    /// server van de laatste keer inloggen (indeling hoort bij die server)
    pub last_url: String,
}

/// Eén blok op het Thuis-scherm.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Block {
    /// 0 begroeting, 1 nu speelt, 2 scènes, 3 eigen groep, 4 nu aan, 5 ruimtes
    pub kind: i32,
    pub title: String,
    pub entities: Vec<String>,
    /// groepen: 0 tegels, 1 klein, 2 groot, 3 lijst
    pub style: i32,
    pub hidden: bool,
}

pub const BLOCK_NAMES: [&str; 6] = ["Begroeting", "Nu speelt", "Scènes", "Groep", "Nu aan", "Ruimtes"];

impl Block {
    pub fn new(kind: i32) -> Block {
        Block { kind, title: BLOCK_NAMES.get(kind as usize).unwrap_or(&"Groep").to_string(), ..Default::default() }
    }
}

impl Settings {
    /// Thuis-opbouw, met de oude favorieten als eerste groep.
    pub fn home_blocks(&self, default_favs: impl FnOnce() -> Vec<String>) -> Vec<Block> {
        if !self.home.is_empty() {
            return self.home.clone();
        }
        let favs = if self.favorites_set { self.favorites.clone() } else { default_favs() };
        vec![
            Block::new(0),
            Block::new(1),
            Block::new(2),
            Block { kind: 3, title: "Favorieten".into(), entities: favs, ..Default::default() },
            Block::new(4),
        ]
    }
}

/// Registratie als "Mobile App"-apparaat in HA (voor meldingen en telefoonsensoren).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MobileApp {
    pub webhook_id: String,
    pub device_id: String,
    pub cloudhook_url: Option<String>,
    pub remote_ui_url: Option<String>,
    pub sensors: bool,
    pub push: bool,
    pub registered_sensors: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            creds: None,
            favorites: vec![],
            theme: 0,
            auto_update: true,
            update_checked: 0,
            show_hidden: false,
            tiles: vec![String::new(); 5],
            widgets: vec![],
            haptics: true,
            mobile_app: None,
            assist_pipeline: String::new(),
            recent_search: vec![],
            media_player: String::new(),
            favorites_set: false,
            home: vec![],
            last_url: String::new(),
        }
    }
}

#[derive(Clone)]
pub struct Store {
    path: PathBuf,
    inner: Arc<Mutex<Settings>>,
}

impl Store {
    pub fn open(dir: &Path) -> Store {
        let path = dir.join("instellingen.json");
        let s = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Store { path, inner: Arc::new(Mutex::new(s)) }
    }

    pub fn get(&self) -> Settings {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn update<R>(&self, f: impl FnOnce(&mut Settings) -> R) -> R {
        let mut s = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let r = f(&mut s);
        if let Ok(b) = serde_json::to_vec_pretty(&*s) {
            let tmp = self.path.with_extension("tmp");
            if std::fs::write(&tmp, b).is_ok() {
                let _ = std::fs::rename(&tmp, &self.path);
            }
        }
        r
    }
}

impl crate::ha::CredStore for Store {
    fn get(&self) -> Option<Creds> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).creds.clone()
    }
    fn set(&self, c: Creds) {
        self.update(|s| s.creds = Some(c));
    }
}
