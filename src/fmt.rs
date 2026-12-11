//! Toestanden leesbaar en in het Nederlands maken, plus kleuren voor "aan".

use crate::ha::{Entity, Home};
use chrono::{Datelike, Local, TimeZone, Timelike};

pub fn is_on(e: &Entity) -> bool {
    let s = e.state.as_str();
    match e.domain() {
        "media_player" => matches!(s, "playing" | "paused" | "on" | "buffering"),
        "climate" => s != "off" && s != "unavailable" && s != "unknown",
        "cover" | "valve" => matches!(s, "open" | "opening" | "closing"),
        "lock" => matches!(s, "unlocked" | "open" | "unlocking" | "opening"),
        "person" | "device_tracker" => s == "home",
        "vacuum" | "lawn_mower" => matches!(s, "cleaning" | "mowing" | "returning"),
        "alarm_control_panel" => s != "disarmed",
        "timer" => s == "active",
        "sun" => s == "above_horizon",
        _ => s == "on",
    }
}

/// Kan je hem met één tik aan/uit zetten?
pub fn toggleable(d: &str) -> bool {
    matches!(d, "light" | "switch" | "input_boolean" | "fan" | "automation" | "cover" | "lock" | "media_player" | "climate" | "siren" | "humidifier" | "valve" | "remote")
}

/// Iets dat je uitvoert in plaats van aan/uit zet.
pub fn runnable(d: &str) -> bool {
    matches!(d, "scene" | "script" | "button" | "input_button")
}

fn dec(v: f64, prec: usize) -> String {
    let s = format!("{v:.prec$}");
    s.replace('.', ",")
}

pub fn number(v: f64, prec: Option<i64>) -> String {
    match prec {
        Some(p) => dec(v, p.clamp(0, 6) as usize),
        None => {
            if (v - v.round()).abs() < 1e-9 {
                format!("{}", v.round() as i64)
            } else if v.abs() >= 100.0 {
                dec(v, 1)
            } else {
                let s = dec(v, 2);
                s.trim_end_matches('0').trim_end_matches(',').to_string()
            }
        }
    }
}

pub fn ago(ts: f64) -> String {
    let d = (chrono::Utc::now().timestamp() as f64 - ts).max(0.0) as i64;
    match d {
        0..=44 => "zojuist".into(),
        45..=89 => "1 minuut geleden".into(),
        90..=3599 => format!("{} minuten geleden", (d + 30) / 60),
        3600..=5399 => "1 uur geleden".into(),
        5400..=86399 => format!("{} uur geleden", (d + 1800) / 3600),
        86400..=172799 => "gisteren".into(),
        _ => format!("{} dagen geleden", d / 86400),
    }
}

pub const MAANDEN: [&str; 12] = ["jan", "feb", "mrt", "apr", "mei", "jun", "jul", "aug", "sep", "okt", "nov", "dec"];
pub const DAGEN: [&str; 7] = ["ma", "di", "wo", "do", "vr", "za", "zo"];

pub fn clock(ts: f64) -> String {
    let t = Local.timestamp_opt(ts as i64, 0).single().unwrap_or_else(Local::now);
    format!("{:02}:{:02}", t.hour(), t.minute())
}

pub fn when(ts: f64) -> String {
    let t = Local.timestamp_opt(ts as i64, 0).single().unwrap_or_else(Local::now);
    let today = Local::now().date_naive();
    let d = t.date_naive();
    if d == today {
        format!("vandaag {:02}:{:02}", t.hour(), t.minute())
    } else if d.succ_opt() == Some(today) {
        format!("gisteren {:02}:{:02}", t.hour(), t.minute())
    } else {
        format!("{} {} {} {:02}:{:02}", DAGEN[t.weekday().num_days_from_monday() as usize], t.day(), MAANDEN[t.month0() as usize], t.hour(), t.minute())
    }
}

pub fn parse_iso(s: &str) -> Option<f64> {
    chrono::DateTime::parse_from_rfc3339(s).ok().map(|d| d.timestamp() as f64)
}

fn cap(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

pub fn hvac(s: &str) -> &str {
    match s {
        "off" => "Uit",
        "heat" => "Verwarmen",
        "cool" => "Koelen",
        "heat_cool" => "Verwarmen/koelen",
        "auto" => "Automatisch",
        "dry" => "Drogen",
        "fan_only" => "Ventileren",
        other => other,
    }
}

pub fn hvac_action(s: &str) -> &str {
    match s {
        "heating" => "Verwarmt",
        "cooling" => "Koelt",
        "drying" => "Droogt",
        "fan" => "Ventileert",
        "idle" => "Inactief",
        "off" => "Uit",
        "preheating" => "Voorverwarmen",
        other => other,
    }
}

pub fn weather(s: &str) -> &str {
    match s {
        "clear-night" => "Helder",
        "cloudy" => "Bewolkt",
        "exceptional" => "Uitzonderlijk",
        "fog" => "Mist",
        "hail" => "Hagel",
        "lightning" => "Onweer",
        "lightning-rainy" => "Onweer en regen",
        "partlycloudy" => "Halfbewolkt",
        "pouring" => "Stortregen",
        "rainy" => "Regen",
        "snowy" => "Sneeuw",
        "snowy-rainy" => "Natte sneeuw",
        "sunny" => "Zonnig",
        "windy" | "windy-variant" => "Winderig",
        other => other,
    }
}

fn binary(dc: &str, on: bool) -> &'static str {
    match (dc, on) {
        ("door" | "garage_door" | "window" | "opening", true) => "Open",
        ("door" | "garage_door" | "window" | "opening", false) => "Dicht",
        ("motion" | "occupancy" | "presence" | "moving", true) => "Gedetecteerd",
        ("motion" | "occupancy" | "presence" | "moving", false) => "Vrij",
        ("moisture", true) => "Nat",
        ("moisture", false) => "Droog",
        ("smoke" | "gas" | "carbon_monoxide" | "sound" | "vibration" | "tamper", true) => "Gedetecteerd",
        ("smoke" | "gas" | "carbon_monoxide" | "sound" | "vibration" | "tamper", false) => "Niets",
        ("battery", true) => "Laag",
        ("battery", false) => "Normaal",
        ("battery_charging", true) => "Laadt op",
        ("battery_charging", false) => "Laadt niet",
        ("connectivity", true) => "Verbonden",
        ("connectivity", false) => "Niet verbonden",
        ("lock", true) => "Open",
        ("lock", false) => "Op slot",
        ("plug" | "power", true) => "Ingeplugd",
        ("plug" | "power", false) => "Uitgeplugd",
        ("problem", true) => "Probleem",
        ("problem", false) => "OK",
        ("safety", true) => "Onveilig",
        ("safety", false) => "Veilig",
        ("running", true) => "Draait",
        ("running", false) => "Draait niet",
        ("update", true) => "Update beschikbaar",
        ("update", false) => "Bijgewerkt",
        ("light", true) => "Licht",
        ("light", false) => "Donker",
        ("heat", true) => "Heet",
        ("cold", true) => "Koud",
        ("heat" | "cold", false) => "Normaal",
        ("presence_home", _) | (_, true) => "Aan",
        (_, false) => "Uit",
    }
}

pub fn state(h: &Home, e: &Entity) -> String {
    let s = e.state.as_str();
    match s {
        "unavailable" => return "Niet beschikbaar".into(),
        "unknown" if !matches!(e.domain(), "scene" | "button" | "input_button" | "event") => return "Onbekend".into(),
        _ => {}
    }
    let dc = e.str_attr("device_class").unwrap_or("");
    match e.domain() {
        "sensor" | "number" | "input_number" | "counter" => {
            if dc == "timestamp" {
                return parse_iso(s).map(when).unwrap_or_else(|| s.to_string());
            }
            if dc == "date" {
                return s.to_string();
            }
            let unit = e.str_attr("unit_of_measurement").unwrap_or("");
            match s.parse::<f64>() {
                Ok(v) => {
                    let p = h.reg.get(&e.id).and_then(|r| r.precision);
                    let n = number(v, p);
                    if unit.is_empty() {
                        n
                    } else if unit == "%" {
                        format!("{n}%")
                    } else {
                        format!("{n} {unit}")
                    }
                }
                Err(_) => cap(&s.replace('_', " ")),
            }
        }
        "binary_sensor" => binary(dc, s == "on").into(),
        "light" | "switch" | "input_boolean" | "fan" | "automation" | "siren" | "remote" | "humidifier" => {
            if s == "on" {
                if let Some(b) = e.num("brightness") {
                    return format!("{}%", (b / 2.55).round() as i64);
                }
                if let Some(p) = e.num("percentage") {
                    return format!("{}%", p.round() as i64);
                }
                "Aan".into()
            } else {
                "Uit".into()
            }
        }
        "climate" => {
            let mode = hvac(s).to_string();
            if s == "off" {
                return mode;
            }
            let action = e.str_attr("hvac_action").map(hvac_action);
            let target = e.num("temperature").map(|t| format!("{}°", number(t, None)));
            match (action, target) {
                (Some(a), Some(t)) => format!("{a} · {t}"),
                (None, Some(t)) => format!("{mode} · {t}"),
                (Some(a), None) => a.to_string(),
                _ => mode,
            }
        }
        "media_player" => {
            let base = match s {
                "playing" => "Speelt",
                "paused" => "Gepauzeerd",
                "idle" => "Inactief",
                "on" => "Aan",
                "off" => "Uit",
                "standby" => "Stand-by",
                "buffering" => "Laden",
                other => other,
            };
            if matches!(s, "playing" | "paused") {
                if let Some(t) = e.str_attr("media_title") {
                    let a = e.str_attr("media_artist").unwrap_or("");
                    return if a.is_empty() { t.to_string() } else { format!("{t} · {a}") };
                }
            }
            base.into()
        }
        "cover" => match s {
            "open" => match e.num("current_position") {
                Some(p) if p < 100.0 => format!("{}% open", p as i64),
                _ => "Open".into(),
            },
            "closed" => "Dicht".into(),
            "opening" => "Gaat open".into(),
            "closing" => "Gaat dicht".into(),
            o => o.into(),
        },
        "lock" => match s {
            "locked" => "Op slot",
            "unlocked" => "Open",
            "locking" => "Gaat op slot",
            "unlocking" => "Gaat open",
            "jammed" => "Vastgelopen",
            "open" => "Open",
            o => o,
        }
        .into(),
        "person" | "device_tracker" => match s {
            "home" => "Thuis".into(),
            "not_home" => "Weg".into(),
            z => {
                // zone-naam
                let zid = format!("zone.{z}");
                h.get(&zid).map(|ze| ze.friendly()).unwrap_or_else(|| cap(z))
            }
        },
        "sun" => if s == "above_horizon" { "Boven de horizon" } else { "Onder de horizon" }.into(),
        "weather" => {
            let t = e.num("temperature").map(|t| format!(" · {}°", number(t, None))).unwrap_or_default();
            format!("{}{t}", weather(s))
        }
        "scene" => match parse_iso(s) {
            Some(t) => format!("Gezet {}", ago(t)),
            None => "Scène".into(),
        },
        "button" | "input_button" => match parse_iso(s) {
            Some(t) => format!("Gedrukt {}", ago(t)),
            None => "Knop".into(),
        },
        "script" => if s == "on" { "Bezig" } else { "Uitvoeren" }.into(),
        "update" => {
            if s == "on" {
                format!("{} beschikbaar", e.str_attr("latest_version").unwrap_or("Update"))
            } else {
                "Bijgewerkt".into()
            }
        }
        "vacuum" => match s {
            "cleaning" => "Zuigt",
            "docked" => "In het station",
            "returning" => "Terug naar station",
            "idle" => "Inactief",
            "paused" => "Gepauzeerd",
            "error" => "Fout",
            o => o,
        }
        .into(),
        "alarm_control_panel" => match s {
            "disarmed" => "Uitgeschakeld",
            "armed_home" => "Thuis",
            "armed_away" => "Afwezig",
            "armed_night" => "Nacht",
            "armed_vacation" => "Vakantie",
            "arming" => "Inschakelen",
            "pending" => "Wachten",
            "triggered" => "Alarm!",
            o => o,
        }
        .into(),
        "todo" => match s.parse::<i64>() {
            Ok(0) => "Niets te doen".into(),
            Ok(1) => "1 item".into(),
            Ok(n) => format!("{n} items"),
            Err(_) => s.into(),
        },
        "calendar" => if s == "on" { "Nu bezig" } else { "Geen afspraak" }.into(),
        "timer" => match s {
            "active" => "Loopt",
            "paused" => "Gepauzeerd",
            _ => "Inactief",
        }
        .into(),
        "input_datetime" | "datetime" | "date" | "time" | "input_text" | "text" | "select" | "input_select" | "event" => {
            if e.domain() == "event" {
                return parse_iso(s).map(ago).unwrap_or_else(|| s.into());
            }
            s.into()
        }
        _ => match s {
            "on" => "Aan".into(),
            "off" => "Uit".into(),
            o => cap(&o.replace('_', " ")),
        },
    }
}

/// Kleur (0xRRGGBB) als de entiteit "actief" is, anders None.
pub fn active_color(e: &Entity) -> Option<u32> {
    if !is_on(e) {
        return None;
    }
    Some(match e.domain() {
        "light" => {
            if let Some(rgb) = e.attr("rgb_color").as_array() {
                let c: Vec<u32> = rgb.iter().filter_map(|v| v.as_u64()).map(|v| v as u32).collect();
                if c.len() == 3 {
                    // te witte kleuren naar warm geel trekken, zodat ze zichtbaar blijven
                    let (r, g, b) = (c[0], c[1], c[2]);
                    if r > 230 && g > 200 && b > 150 {
                        return Some(0xFFB74D);
                    }
                    return Some((r << 16) | (g << 8) | b);
                }
            }
            0xFFB300
        }
        "climate" => match e.state.as_str() {
            "heat" => 0xFF6F22,
            "cool" => 0x2196F3,
            "dry" => 0xEFBD07,
            "fan_only" => 0x00BCD4,
            "heat_cool" | "auto" => 0x008000,
            _ => 0x8A8A8A,
        },
        "lock" => 0xF44336,
        "person" | "device_tracker" => 0x4CAF50,
        "media_player" => 0x4361EE,
        "cover" | "valve" => 0x8E44AD,
        "fan" => 0x00BCD4,
        "binary_sensor" => 0xFF9800,
        "automation" | "input_boolean" | "switch" => 0x2F6BFF,
        "alarm_control_panel" => 0xF44336,
        "update" => 0x2196F3,
        "sun" => 0xFDD835,
        _ => 0x2F6BFF,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numbers() {
        assert_eq!(number(21.0, None), "21");
        assert_eq!(number(21.35, None), "21,35");
        assert_eq!(number(21.3, Some(1)), "21,3");
        assert_eq!(number(1234.56, None), "1234,6");
    }
}
