//! Material Design Icons (dezelfde set als Home Assistant), gecomprimeerd meegeleverd.

use crate::ha::Entity;
use std::collections::HashMap;
use std::io::Read;
use std::sync::OnceLock;

static MDI: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();

fn table() -> &'static HashMap<&'static str, &'static str> {
    MDI.get_or_init(|| {
        let mut s = String::new();
        let _ = flate2::read::GzDecoder::new(&include_bytes!("../assets/mdi.tsv.gz")[..]).read_to_string(&mut s);
        let s: &'static str = Box::leak(s.into_boxed_str());
        s.lines().filter_map(|l| l.split_once('\t')).collect()
    })
}

/// Pad voor "mdi:lightbulb" of "lightbulb"; leeg als onbekend.
pub fn path(name: &str) -> &'static str {
    let n = name.strip_prefix("mdi:").unwrap_or(name);
    table().get(n).copied().unwrap_or("")
}

pub fn get(name: &str) -> String {
    let p = path(name);
    if p.is_empty() { path("help-circle-outline").to_string() } else { p.to_string() }
}

fn on(e: &Entity) -> bool {
    crate::fmt::is_on(e)
}

/// Standaardicoon zoals de HA-frontend dat kiest (domein + device_class + toestand).
pub fn default_name(e: &Entity) -> String {
    let dc = e.str_attr("device_class").unwrap_or("");
    let s = e.state.as_str();
    let n: &str = match e.domain() {
        "light" => if on(e) { "lightbulb" } else { "lightbulb-outline" },
        "switch" => match dc {
            "outlet" => if on(e) { "power-plug" } else { "power-plug-off" },
            _ => if on(e) { "toggle-switch-variant" } else { "toggle-switch-variant-off" },
        },
        "input_boolean" => if on(e) { "check-circle-outline" } else { "close-circle-outline" },
        "fan" => if on(e) { "fan" } else { "fan-off" },
        "climate" => match s {
            "heat" => "fire",
            "cool" => "snowflake",
            "dry" => "water-percent",
            "fan_only" => "fan",
            "off" => "power",
            _ => "thermostat",
        },
        "water_heater" => "water-boiler",
        "humidifier" => "air-humidifier",
        "media_player" => match dc {
            "tv" => if on(e) { "television" } else { "television-off" },
            "speaker" => if on(e) { "speaker" } else { "speaker-off" },
            "receiver" => "audio-video",
            _ => if s == "playing" { "speaker-play" } else if s == "off" || s == "unavailable" { "cast-off" } else { "cast" },
        },
        "cover" => cover_icon(dc, s),
        "lock" => match s {
            "unlocked" | "open" => "lock-open-variant",
            "jammed" => "lock-alert",
            "locking" | "unlocking" => "lock-clock",
            _ => "lock",
        },
        "scene" => "palette",
        "script" => "script-text",
        "automation" => if on(e) { "robot" } else { "robot-off" },
        "button" | "input_button" => match dc {
            "restart" => "restart",
            "update" => "package-up",
            "identify" => "crosshairs-question",
            _ => "gesture-tap-button",
        },
        "person" => if s == "home" { "account" } else { "account-arrow-right" },
        "device_tracker" => match e.str_attr("source_type") {
            Some("router") | Some("bluetooth") | Some("bluetooth_le") => if s == "home" { "lan-connect" } else { "lan-disconnect" },
            _ => if s == "home" { "cellphone" } else { "cellphone-off" },
        },
        "zone" => "map-marker-radius",
        "sun" => if s == "above_horizon" { "white-balance-sunny" } else { "weather-night" },
        "weather" => weather_icon(s),
        "camera" => "video",
        "image" => "image",
        "vacuum" => "robot-vacuum",
        "lawn_mower" => "robot-mower",
        "alarm_control_panel" => match s {
            "disarmed" => "shield-off",
            "triggered" => "bell-ring",
            "pending" | "arming" => "shield-sync",
            _ => "shield-lock",
        },
        "update" => if on(e) { "package-up" } else { "package" },
        "number" | "input_number" => "ray-vertex",
        "select" | "input_select" => "format-list-bulleted",
        "text" | "input_text" => "form-textbox",
        "input_datetime" | "datetime" | "date" | "time" => "calendar-clock",
        "timer" => "timer-outline",
        "counter" => "counter",
        "todo" => "clipboard-list",
        "calendar" => "calendar",
        "remote" => "remote",
        "siren" => "bullhorn",
        "valve" => if s == "open" { "valve-open" } else { "valve-closed" },
        "notify" => "message",
        "tts" => "speaker-message",
        "stt" => "microphone-message",
        "conversation" => "forum-outline",
        "assist_satellite" => "account-voice",
        "event" => "eye-check",
        "tag" => "tag-outline",
        "binary_sensor" => binary_icon(dc, on(e)),
        "sensor" => sensor_icon(e, dc),
        _ => "bookmark",
    };
    n.to_string()
}

fn cover_icon(dc: &str, s: &str) -> &'static str {
    let open = matches!(s, "open" | "opening");
    match dc {
        "garage" => if open { "garage-open" } else { "garage" },
        "door" => if open { "door-open" } else { "door-closed" },
        "gate" => if open { "gate-open" } else { "gate" },
        "window" => if open { "window-open" } else { "window-closed" },
        "blind" | "curtain" => if open { "blinds-open" } else { "blinds" },
        _ => if open { "window-shutter-open" } else { "window-shutter" },
    }
}

pub fn weather_icon(s: &str) -> &'static str {
    match s {
        "clear-night" => "weather-night",
        "cloudy" => "weather-cloudy",
        "exceptional" => "alert-circle-outline",
        "fog" => "weather-fog",
        "hail" => "weather-hail",
        "lightning" => "weather-lightning",
        "lightning-rainy" => "weather-lightning-rainy",
        "partlycloudy" => "weather-partly-cloudy",
        "pouring" => "weather-pouring",
        "rainy" => "weather-rainy",
        "snowy" => "weather-snowy",
        "snowy-rainy" => "weather-snowy-rainy",
        "sunny" => "weather-sunny",
        "windy" => "weather-windy",
        "windy-variant" => "weather-windy-variant",
        _ => "weather-cloudy",
    }
}

fn binary_icon(dc: &str, on: bool) -> &'static str {
    match (dc, on) {
        ("door", true) => "door-open",
        ("door", false) => "door-closed",
        ("garage_door", true) => "garage-open",
        ("garage_door", false) => "garage",
        ("window", true) => "window-open",
        ("window", false) => "window-closed",
        ("motion", true) | ("occupancy", true) | ("presence", true) => "motion-sensor",
        ("motion", false) | ("occupancy", false) | ("presence", false) => "motion-sensor-off",
        ("moisture", true) => "water",
        ("moisture", false) => "water-off",
        ("smoke", true) => "smoke-detector-variant-alert",
        ("smoke", false) => "smoke-detector-variant",
        ("battery", true) => "battery-outline",
        ("battery", false) => "battery",
        ("battery_charging", true) => "battery-charging",
        ("battery_charging", false) => "battery",
        ("plug", true) | ("power", true) => "power-plug",
        ("plug", false) | ("power", false) => "power-plug-off",
        ("connectivity", true) => "check-network-outline",
        ("connectivity", false) => "close-network-outline",
        ("lock", true) => "lock-open-variant",
        ("lock", false) => "lock",
        ("light", true) => "brightness-7",
        ("light", false) => "brightness-5",
        ("sound", true) => "music-note",
        ("sound", false) => "music-note-off",
        ("vibration", true) => "vibrate",
        ("vibration", false) => "crop-portrait",
        ("problem", true) | ("safety", true) => "alert-circle",
        ("problem", false) | ("safety", false) => "check-circle",
        ("running", true) => "play",
        ("running", false) => "stop",
        ("update", true) => "package-up",
        ("update", false) => "package",
        ("heat", true) => "fire",
        ("heat", false) => "thermometer",
        ("cold", true) => "snowflake",
        ("cold", false) => "thermometer",
        (_, true) => "checkbox-marked-circle",
        (_, false) => "checkbox-blank-circle-outline",
    }
}

fn sensor_icon(e: &Entity, dc: &str) -> &'static str {
    match dc {
        "temperature" => "thermometer",
        "humidity" | "moisture" => "water-percent",
        "battery" => {
            let v = e.state.parse::<f64>().unwrap_or(-1.0);
            if v < 0.0 {
                "battery-unknown"
            } else if v >= 95.0 {
                "battery"
            } else if v < 10.0 {
                "battery-alert-variant-outline"
            } else {
                ["battery-10", "battery-20", "battery-30", "battery-40", "battery-50", "battery-60", "battery-70", "battery-80", "battery-90"][((v / 10.0) as usize).clamp(1, 9) - 1]
            }
        }
        "power" | "apparent_power" | "reactive_power" => "flash",
        "energy" | "energy_storage" => "lightning-bolt",
        "voltage" => "sine-wave",
        "current" => "current-ac",
        "illuminance" => "brightness-5",
        "pressure" | "atmospheric_pressure" => "gauge",
        "signal_strength" => "wifi",
        "timestamp" | "date" => "clock-outline",
        "duration" => "progress-clock",
        "carbon_dioxide" => "molecule",
        "carbon_monoxide" => "molecule-co",
        "pm25" | "pm10" | "pm1" => "air-filter",
        "gas" => "meter-gas",
        "water" => "water",
        "monetary" => "cash",
        "distance" => "arrow-left-right",
        "speed" | "wind_speed" => "weather-windy",
        "frequency" => "sine-wave",
        "data_size" | "data_rate" => "database",
        "precipitation" | "precipitation_intensity" => "weather-rainy",
        "irradiance" => "sun-wireless",
        "volume" | "volume_storage" => "car-coolant-level",
        "weight" => "weight",
        "enum" => "format-list-bulleted",
        _ => {
            let u = e.str_attr("unit_of_measurement").unwrap_or("");
            match u {
                "°C" | "°F" => "thermometer",
                "%" => "percent-outline",
                "W" | "kW" => "flash",
                "kWh" | "Wh" => "lightning-bolt",
                "€" | "EUR" => "cash",
                _ => "eye",
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn lookup() {
        assert!(super::path("mdi:lightbulb").starts_with('M'));
        assert!(super::path("air-conditioner").starts_with('M'));
        assert_eq!(super::path("bestaat-niet"), "");
    }
}
