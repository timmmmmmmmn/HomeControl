//! Demohuis: inloggen met het adres "demo" laat de app zien zonder Home Assistant
//! (voor de website en om de app te proberen). Bediening werkt, alleen lokaal.

use crate::ha::{apply_entities, Area, Floor, Home, Reg};
use serde_json::{json, Value};

pub const URL: &str = "https://demo";

pub fn is_demo(url: &str) -> bool {
    url == URL
}

fn e(s: &str, attrs: Value) -> Value {
    json!({ "s": s, "a": attrs, "lc": chrono::Utc::now().timestamp() as f64 - 1800.0 })
}

pub fn populate(h: &mut Home) {
    h.floors = vec![
        Floor { id: "boven".into(), name: "Eerste verdieping".into(), level: 1, icon: None },
        Floor { id: "beneden".into(), name: "Begane grond".into(), level: 0, icon: None },
    ];
    let area = |id: &str, name: &str, floor: &str, icon: &str| Area {
        id: id.into(),
        name: name.into(),
        floor: Some(floor.into()),
        icon: Some(format!("mdi:{icon}")),
        temp: None,
        humidity: None,
    };
    h.areas = vec![
        area("badkamer", "Badkamer", "boven", "shower"),
        area("keuken", "Keuken", "beneden", "stove"),
        area("slaapkamer", "Slaapkamer", "boven", "bed"),
        area("tuin", "Tuin", "beneden", "tree"),
        area("werkkamer", "Werkkamer", "boven", "desk"),
        area("woonkamer", "Woonkamer", "beneden", "sofa"),
    ];
    let light = |name: &str, on: bool, bri: f64, rgb: Option<[u8; 3]>| {
        let mut a = json!({ "friendly_name": name, "supported_color_modes": ["color_temp", "hs"], "min_color_temp_kelvin": 2200, "max_color_temp_kelvin": 6500, "color_temp_kelvin": 2700 });
        if on {
            a["brightness"] = json!(bri);
            if let Some(c) = rgb {
                a["rgb_color"] = json!(c);
            }
        }
        e(if on { "on" } else { "off" }, a)
    };
    let sensor = |name: &str, v: &str, unit: &str, dc: &str| e(v, json!({ "friendly_name": name, "unit_of_measurement": unit, "device_class": dc, "state_class": "measurement" }));
    let ents = json!({
        "light.woonkamer_plafond": light("Woonkamer Plafondlamp", true, 200.0, None),
        "light.woonkamer_leeslamp": light("Woonkamer Leeslamp", true, 120.0, Some([255, 166, 87])),
        "light.woonkamer_ledstrip": light("Woonkamer Ledstrip", true, 255.0, Some([124, 77, 255])),
        "light.keuken_spots": light("Keuken Spots", false, 0.0, None),
        "light.keuken_eiland": light("Keuken Kookeiland", true, 180.0, None),
        "light.slaapkamer_nachtlamp": light("Slaapkamer Nachtlamp", false, 0.0, None),
        "light.werkkamer_bureau": light("Werkkamer Bureaulamp", true, 230.0, None),
        "light.tuin_verlichting": light("Tuin Verlichting", true, 150.0, Some([255, 200, 120])),
        "light.badkamer_spiegel": light("Badkamer Spiegel", false, 0.0, None),
        "climate.woonkamer": e("heat", json!({ "friendly_name": "Woonkamer Thermostaat", "current_temperature": 20.4, "temperature": 21.0, "hvac_modes": ["off", "heat", "auto"], "hvac_action": "heating", "min_temp": 7, "max_temp": 30, "target_temp_step": 0.5, "preset_modes": ["comfort", "eco", "away", "sleep"], "preset_mode": "comfort", "supported_features": 17 })),
        "climate.slaapkamer_airco": e("cool", json!({ "friendly_name": "Slaapkamer Airco", "current_temperature": 22.8, "temperature": 19.5, "hvac_modes": ["off", "cool", "heat", "dry", "fan_only", "auto"], "hvac_action": "cooling", "fan_modes": ["auto", "quiet", "low", "medium", "high"], "fan_mode": "quiet", "swing_modes": ["off", "vertical", "both"], "swing_mode": "vertical", "min_temp": 16, "max_temp": 30, "target_temp_step": 0.5, "supported_features": 425 })),
        "media_player.woonkamer": e("playing", json!({ "friendly_name": "Woonkamer Speaker", "device_class": "speaker", "media_title": "Golden Hour", "media_artist": "Avondzon", "media_duration": 213, "media_position": 74, "media_position_updated_at": chrono::Utc::now().to_rfc3339(), "volume_level": 0.42, "is_volume_muted": false, "source": "Spotify", "source_list": ["Spotify", "Radio 2", "TV", "Bluetooth"], "shuffle": false, "repeat": "off", "supported_features": 152511 })),
        "media_player.keuken": e("idle", json!({ "friendly_name": "Keuken Speaker", "device_class": "speaker", "volume_level": 0.3, "supported_features": 152511 })),
        "cover.woonkamer_rolluik": e("open", json!({ "friendly_name": "Woonkamer Rolluik", "current_position": 70, "device_class": "shutter", "supported_features": 15 })),
        "switch.koffiezetapparaat": e("off", json!({ "friendly_name": "Keuken Koffiezetapparaat", "device_class": "outlet" })),
        "switch.tuin_sproeier": e("off", json!({ "friendly_name": "Tuin Sproeier", "icon": "mdi:sprinkler-variant" })),
        "fan.badkamer": e("off", json!({ "friendly_name": "Badkamer Afzuiging", "percentage": 0, "supported_features": 1 })),
        "lock.voordeur": e("locked", json!({ "friendly_name": "Voordeur" })),
        "vacuum.robbie": e("docked", json!({ "friendly_name": "Robbie Stofzuiger", "fan_speed_list": ["Stil", "Normaal", "Turbo"], "fan_speed": "Normaal" })),
        "sensor.woonkamer_temperatuur": sensor("Woonkamer Temperatuur", "20.4", "°C", "temperature"),
        "sensor.slaapkamer_temperatuur": sensor("Slaapkamer Temperatuur", "22.8", "°C", "temperature"),
        "sensor.badkamer_luchtvochtigheid": sensor("Badkamer Luchtvochtigheid", "64", "%", "humidity"),
        "sensor.werkkamer_temperatuur": sensor("Werkkamer Temperatuur", "19.6", "°C", "temperature"),
        "sensor.verbruik": sensor("Stroomverbruik", "412", "W", "power"),
        "sensor.zonnepanelen": sensor("Zonnepanelen", "1.8", "kW", "power"),
        "binary_sensor.achterdeur": e("off", json!({ "friendly_name": "Achterdeur", "device_class": "door" })),
        "binary_sensor.tuin_beweging": e("on", json!({ "friendly_name": "Tuin Beweging", "device_class": "motion" })),
        "scene.film": e("2026-12-10T20:00:00+00:00", json!({ "friendly_name": "Filmavond", "icon": "mdi:movie-open" })),
        "scene.diner": e("2026-12-09T18:00:00+00:00", json!({ "friendly_name": "Diner", "icon": "mdi:silverware-fork-knife" })),
        "scene.welterusten": e("2026-12-08T23:00:00+00:00", json!({ "friendly_name": "Welterusten", "icon": "mdi:weather-night" })),
        "scene.ochtend": e("2026-12-11T07:00:00+00:00", json!({ "friendly_name": "Goedemorgen", "icon": "mdi:weather-sunset-up" })),
        "weather.thuis": e("partlycloudy", json!({ "friendly_name": "Thuis", "temperature": 8.4 })),
        "automation.lampen_bij_zonsondergang": e("on", json!({ "friendly_name": "Lampen bij zonsondergang" })),
        "automation.verwarming_nacht": e("on", json!({ "friendly_name": "Verwarming 's nachts lager" })),
        "update.home_assistant": e("off", json!({ "friendly_name": "Home Assistant", "installed_version": "2026.12.2", "latest_version": "2026.12.2" })),
    });
    apply_entities(h, &json!({ "a": ents }));
    let areas = [
        ("woonkamer", "woonkamer"), ("keuken", "keuken"), ("slaapkamer", "slaapkamer"), ("werkkamer", "werkkamer"), ("tuin", "tuin"),
        ("badkamer", "badkamer"), ("voordeur", "woonkamer"), ("robbie", "woonkamer"), ("koffiezetapparaat", "keuken"), ("verbruik", ""), ("zonnepanelen", ""),
    ];
    for id in h.entities.keys().cloned().collect::<Vec<_>>() {
        let obj = id.split('.').nth(1).unwrap_or("");
        let area = areas.iter().find(|(k, _)| obj.starts_with(k)).map(|(_, a)| a.to_string()).filter(|a| !a.is_empty());
        h.reg.insert(id, Reg { area, ..Default::default() });
    }
    h.config = json!({ "location_name": "Demohuis", "version": "demo" });
    h.user = "Sam".into();
    h.admin = true;
    h.loaded = true;
}

/// Voert een servicecall lokaal uit op het demohuis.
pub fn handle(h: &mut Home, msg: &Value) -> Value {
    if msg["type"] != "call_service" {
        return match msg["type"].as_str() {
            Some("conversation/process") => json!({ "response": { "speech": { "plain": { "speech": "Dit is het demohuis. Log in met je eigen Home Assistant om echt te praten." } } } }),
            Some("logbook/get_events") | Some("history/history_during_period") => json!([]),
            _ => json!({}),
        };
    }
    let service = msg["service"].as_str().unwrap_or("");
    let data = &msg["service_data"];
    let ids: Vec<String> = match &data["entity_id"] {
        Value::String(s) => vec![s.clone()],
        Value::Array(a) => a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect(),
        _ => vec![],
    };
    for id in ids {
        let Some(e) = h.entities.get_mut(&id) else { continue };
        let on = e.state == "on";
        match service {
            "toggle" => e.state = if on { "off".into() } else { "on".into() },
            "turn_on" => {
                e.state = if e.id.starts_with("climate.") { "heat".into() } else { "on".into() };
                for k in ["brightness", "color_temp_kelvin", "hs_color", "effect"] {
                    if let Some(v) = data.get(k) {
                        e.attrs.insert(k.into(), v.clone());
                    }
                }
                if e.id.starts_with("light.") && !e.attrs.contains_key("brightness") {
                    e.attrs.insert("brightness".into(), json!(255));
                }
            }
            "turn_off" => e.state = "off".into(),
            "lock" => e.state = "locked".into(),
            "unlock" => e.state = "unlocked".into(),
            "media_play_pause" => e.state = if e.state == "playing" { "paused".into() } else { "playing".into() },
            "set_temperature" => {
                e.attrs.insert("temperature".into(), data["temperature"].clone());
            }
            "set_hvac_mode" => e.state = data["hvac_mode"].as_str().unwrap_or("off").to_string(),
            "volume_set" => {
                e.attrs.insert("volume_level".into(), data["volume_level"].clone());
            }
            "set_cover_position" => {
                e.attrs.insert("current_position".into(), data["position"].clone());
            }
            "open_cover" => e.state = "open".into(),
            "close_cover" => e.state = "closed".into(),
            _ => {}
        }
    }
    h.rev += 1;
    json!({})
}
