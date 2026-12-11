//! REST-aanroepen naar HA voor dingen buiten de websocket: plaatjes, en widgets/tegels
//! die werken terwijl de app dicht is.

use crate::auth::{self, Creds, RefreshError};
use crate::store::Store;
use serde_json::Value;

/// Geldige inloggegevens (ververst en bewaard indien nodig).
pub fn creds(store: &Store) -> Result<Creds, String> {
    let c = store.get().creds.ok_or("Niet ingelogd")?;
    match auth::fresh(&c) {
        Ok(Some(n)) => {
            store.update(|s| s.creds = Some(n.clone()));
            Ok(n)
        }
        Ok(None) => Ok(c),
        Err(RefreshError::Revoked) => Err("Log opnieuw in".into()),
        Err(RefreshError::Network(e)) => Err(e),
    }
}

fn full(c: &Creds, path: &str) -> String {
    if path.starts_with("http://") || path.starts_with("https://") {
        path.to_string()
    } else {
        format!("{}{}", c.url, path)
    }
}

pub fn get_json(store: &Store, path: &str) -> Result<Value, String> {
    let c = creds(store)?;
    auth::agent()
        .get(&full(&c, path))
        .set("Authorization", &format!("Bearer {}", c.access))
        .call()
        .map_err(|e| e.to_string())?
        .into_json()
        .map_err(|e| e.to_string())
}

pub fn post_json(store: &Store, path: &str, body: Value) -> Result<Value, String> {
    let c = creds(store)?;
    let r = auth::agent()
        .post(&full(&c, path))
        .set("Authorization", &format!("Bearer {}", c.access))
        .send_json(body)
        .map_err(|e| e.to_string())?;
    let s = r.into_string().map_err(|e| e.to_string())?;
    Ok(serde_json::from_str(&s).unwrap_or(Value::Null))
}

/// Bytes ophalen (album-art, camerabeeld, profielfoto). Externe URL's zonder token.
pub fn bytes(store: &Store, path: &str) -> Result<Vec<u8>, String> {
    let c = creds(store)?;
    let url = full(&c, path);
    let mut req = auth::agent().get(&url);
    if url.starts_with(&c.url) {
        req = req.set("Authorization", &format!("Bearer {}", c.access));
    }
    let r = req.call().map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    std::io::Read::read_to_end(&mut r.into_reader().take(12 << 20), &mut buf).map_err(|e| e.to_string())?;
    Ok(buf)
}

use std::io::Read as _;

pub fn state(store: &Store, id: &str) -> Result<Value, String> {
    get_json(store, &format!("/api/states/{id}"))
}

pub fn service(store: &Store, domain: &str, service: &str, data: Value) -> Result<(), String> {
    post_json(store, &format!("/api/services/{domain}/{service}"), data).map(|_| ())
}

/// Aan/uit (of uitvoeren) zoals een tik op een tegel.
pub fn tap(store: &Store, id: &str) -> Result<(), String> {
    let domain = id.split('.').next().unwrap_or("");
    let data = serde_json::json!({ "entity_id": id });
    let (d, s) = match domain {
        "scene" => ("scene", "turn_on"),
        "script" => ("script", "turn_on"),
        "button" => ("button", "press"),
        "input_button" => ("input_button", "press"),
        "lock" => {
            let st = state(store, id)?;
            ("lock", if st["state"] == "locked" { "unlock" } else { "lock" })
        }
        "cover" => ("cover", "toggle"),
        "media_player" => ("media_player", "media_play_pause"),
        "climate" => {
            let st = state(store, id)?;
            ("climate", if st["state"] == "off" { "turn_on" } else { "turn_off" })
        }
        "light" | "switch" | "fan" | "input_boolean" | "automation" | "siren" | "humidifier" | "remote" | "valve" => (domain, "toggle"),
        _ => ("homeassistant", "toggle"),
    };
    service(store, d, s, data)
}
