//! Van het HA-model naar de structuren van de interface.

use crate::fmt;
use crate::ha::{Entity, Home};
use crate::icons;
use crate::{AreaCard, Ctl, Detail, FloorRow, KV, LogRow, Media, NavRow, Person, Section, Tile};
use chrono::{Local, Timelike};
use serde_json::Value;
use slint::{Color, Model, ModelRc, SharedString, VecModel};
use std::collections::HashMap;

pub fn rgb(c: u32) -> Color {
    Color::from_rgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

fn ss(s: impl AsRef<str>) -> SharedString {
    s.as_ref().into()
}

fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

pub fn domain_title(d: &str) -> &'static str {
    match d {
        "light" => "Lampen",
        "switch" => "Schakelaars",
        "climate" => "Klimaat",
        "media_player" => "Media",
        "cover" => "Zonwering en ramen",
        "fan" => "Ventilatoren",
        "lock" => "Sloten",
        "scene" => "Scènes",
        "script" => "Scripts",
        "automation" => "Automatiseringen",
        "sensor" => "Sensoren",
        "binary_sensor" => "Meldingen en sensoren",
        "camera" => "Camera's",
        "vacuum" => "Stofzuigers",
        "button" | "input_button" => "Knoppen",
        "number" | "input_number" => "Getallen",
        "select" | "input_select" => "Keuzes",
        "input_boolean" => "Aan/uit-hulpjes",
        "person" => "Personen",
        "device_tracker" => "Apparaten",
        "update" => "Updates",
        "weather" => "Weer",
        "todo" => "Lijstjes",
        "calendar" => "Agenda's",
        "alarm_control_panel" => "Alarm",
        "remote" => "Afstandsbedieningen",
        "humidifier" => "Luchtbevochtigers",
        "water_heater" => "Boilers",
        "valve" => "Kranen",
        "siren" => "Sirenes",
        _ => "Overig",
    }
}

const DOMAIN_ORDER: [&str; 24] = [
    "light", "climate", "media_player", "cover", "fan", "switch", "lock", "vacuum", "humidifier", "water_heater", "scene", "script", "input_boolean", "button", "input_button",
    "select", "input_select", "number", "input_number", "camera", "binary_sensor", "sensor", "automation", "update",
];

fn domain_rank(d: &str) -> usize {
    DOMAIN_ORDER.iter().position(|x| *x == d).unwrap_or(DOMAIN_ORDER.len())
}

/// Domeinen die we niet als tegel tonen
fn boring(d: &str) -> bool {
    matches!(d, "zone" | "sun" | "conversation" | "stt" | "tts" | "notify" | "event" | "tag" | "assist_satellite" | "wake_word" | "ai_task" | "image" | "persistent_notification" | "timer_list")
}

pub fn icon_name(h: &Home, e: &Entity) -> String {
    if let Some(i) = h.reg.get(&e.id).and_then(|r| r.icon.clone()) {
        return i;
    }
    if let Some(i) = e.str_attr("icon") {
        return i.to_string();
    }
    icons::default_name(e)
}

pub fn icon_of(h: &Home, e: &Entity) -> String {
    icons::get(&icon_name(h, e))
}

pub fn kind(d: &str) -> i32 {
    if fmt::runnable(d) {
        1
    } else if fmt::toggleable(d) {
        0
    } else {
        2
    }
}

const IDLE: u32 = 0x8A8A8E;

pub fn tile(h: &Home, e: &Entity, strip: Option<&str>) -> Tile {
    let on = fmt::is_on(e);
    let col = fmt::active_color(e).unwrap_or(match e.domain() {
        "scene" | "script" => 0x7C4DFF,
        "button" | "input_button" => 0x04B6FF,
        _ => IDLE,
    });
    let area = h.area_of(&e.id).and_then(|a| h.area(a)).map(|a| a.name.clone()).unwrap_or_default();
    let pct = if e.domain() == "light" && on {
        e.num("brightness").map(|b| (b / 255.0) as f32).unwrap_or(-1.0)
    } else {
        -1.0
    };
    Tile {
        id: ss(&e.id),
        name: ss(h.name(e, strip)),
        state: ss(fmt::state(h, e)),
        icon: ss(icon_of(h, e)),
        on: on || fmt::runnable(e.domain()),
        col: rgb(col),
        avail: e.state != "unavailable",
        kind: kind(e.domain()),
        pct,
        area: ss(area),
    }
}

/// Voor tegels/widgets buiten de app: [id, naam, toestand, aan, beschikbaar, icoon, kleur]
pub fn row_from_rest(v: &Value) -> Vec<String> {
    let e = Entity {
        id: v["entity_id"].as_str().unwrap_or("").to_string(),
        state: v["state"].as_str().unwrap_or("").to_string(),
        attrs: v["attributes"].as_object().cloned().unwrap_or_default(),
        lc: 0.0,
        lu: 0.0,
    };
    let h = Home::default();
    let icon = e.str_attr("icon").map(str::to_string).unwrap_or_else(|| icons::default_name(&e));
    vec![
        e.id.clone(),
        e.friendly(),
        fmt::state(&h, &e),
        if fmt::is_on(&e) { "1" } else { "0" }.into(),
        if e.state == "unavailable" { "0" } else { "1" }.into(),
        icons::get(&icon),
        format!("{}", fmt::active_color(&e).unwrap_or(IDLE)),
    ]
}

fn first_name(s: &str) -> String {
    s.split_whitespace().next().unwrap_or("").to_string()
}

fn initials(s: &str) -> String {
    s.split_whitespace().filter_map(|w| w.chars().next()).take(2).collect::<String>().to_uppercase()
}

pub struct HomeView {
    pub greeting: String,
    pub sub: String,
    pub icon: String,
    pub g1: Color,
    pub g2: Color,
    pub lights_on: i32,
    pub scenes: Vec<Tile>,
    pub active: Vec<Tile>,
}

pub fn lights_on(h: &Home) -> Vec<&Entity> {
    h.entities
        .values()
        .filter(|e| e.domain() == "light" && e.state == "on" && h.visible(&e.id) && e.attr("entity_id").is_null())
        .collect()
}

pub fn default_favorites(h: &Home) -> Vec<String> {
    let mut v: Vec<&Entity> = h
        .entities
        .values()
        .filter(|e| matches!(e.domain(), "light" | "climate") && h.visible(&e.id) && e.state != "unavailable")
        .collect();
    v.sort_by_key(|e| (domain_rank(e.domain()), e.attr("entity_id").is_null(), h.name(e, None).to_lowercase()));
    v.into_iter().take(8).map(|e| e.id.clone()).collect()
}

pub fn home(h: &Home, favs: &[String]) -> HomeView {
    let hour = Local::now().hour();
    let user = first_name(&h.user);
    let hello = match hour {
        5..=11 => "Goedemorgen",
        12..=17 => "Goedemiddag",
        18..=23 => "Goedenavond",
        _ => "Goedenacht",
    };
    let greeting = if user.is_empty() { hello.to_string() } else { format!("{hello}, {user}") };
    let weather = h.entities.values().find(|e| e.domain() == "weather" && e.state != "unavailable");
    let lights = lights_on(h);
    let mut parts = vec![];
    if let Some(w) = weather {
        parts.push(fmt::state(h, w));
    }
    parts.push(match lights.len() {
        0 => "Alle lampen uit".into(),
        1 => "1 lamp aan".into(),
        n => format!("{n} lampen aan"),
    });
    let (g1, g2) = match hour {
        5..=10 => (0xFFB74D, 0xFF6E91),
        11..=17 => (0x04B6FF, 0x34C759),
        18..=21 => (0xFF7A45, 0x7C4DFF),
        _ => (0x3D5AFE, 0x7C4DFF),
    };
    let icon = weather.map(|w| icons::weather_icon(&w.state)).unwrap_or("home-variant");
    let mut scenes: Vec<&Entity> = h.entities.values().filter(|e| e.domain() == "scene" && h.visible(&e.id) && e.state != "unavailable").collect();
    scenes.sort_by(|a, b| b.state.cmp(&a.state));
    let scenes = scenes.into_iter().take(12).map(|e| tile(h, e, None)).collect();
    let mut active: Vec<&Entity> = h
        .entities
        .values()
        .filter(|e| {
            matches!(e.domain(), "light" | "switch" | "fan" | "climate" | "cover" | "media_player")
                && e.attr("entity_id").is_null()
                && h.visible(&e.id)
                && !favs.contains(&e.id)
                && (if e.domain() == "media_player" { e.state == "playing" } else { fmt::is_on(e) })
                && h.reg.get(&e.id).map_or(false, |r| r.platform != "mobile_app")
                && !(e.domain() == "switch" && h.area_of(&e.id).is_none())
        })
        .collect();
    active.sort_by_key(|e| (domain_rank(e.domain()), h.name(e, None).to_lowercase()));
    HomeView {
        greeting,
        sub: parts.join(" · "),
        icon: icons::get(icon),
        g1: rgb(g1),
        g2: rgb(g2),
        lights_on: lights.len() as i32,
        scenes,
        active: active.into_iter().take(12).map(|e| tile(h, e, None)).collect(),
    }
}

/// Blokken van het Thuis-scherm naar de interface. Verborgen blokken alleen tijdens bewerken.
pub fn blocks(h: &Home, list: &[crate::store::Block], hv: &HomeView, hidden: bool, editing: bool) -> Vec<crate::Block> {
    let mut areas: Option<Vec<AreaCard>> = None;
    list.iter()
        .enumerate()
        .filter(|(_, b)| editing || !b.hidden)
        .map(|(i, b)| {
            let tiles: Vec<Tile> = match b.kind {
                2 => hv.scenes.clone(),
                3 => b.entities.iter().filter_map(|id| h.get(id)).map(|e| tile(h, e, None)).collect(),
                4 => hv.active.clone(),
                _ => vec![],
            };
            let ar = if b.kind == 5 {
                areas.get_or_insert_with(|| floors(h, hidden).iter().flat_map(|f| f.areas.iter().collect::<Vec<_>>()).collect::<Vec<AreaCard>>()).clone()
            } else {
                vec![]
            };
            crate::Block { idx: i as i32, kind: b.kind, title: ss(&b.title), style: b.style, hidden: b.hidden, tiles: model(tiles), areas: model(ar) }
        })
        .collect()
}

pub fn people(h: &Home, pic: &mut dyn FnMut(&str) -> Option<slint::Image>) -> Vec<Person> {
    let mut v: Vec<&Entity> = h.entities.values().filter(|e| e.domain() == "person" && e.state != "unknown").collect();
    v.sort_by_key(|e| (e.state != "home", h.name(e, None)));
    v.into_iter()
        .map(|e| {
            let name = h.name(e, None);
            let img = e.str_attr("entity_picture").and_then(|u| pic(u));
            Person {
                id: ss(&e.id),
                name: ss(first_name(&name)),
                state: ss(fmt::state(h, e)),
                home: e.state == "home",
                has_pic: img.is_some(),
                pic: img.unwrap_or_default(),
                initials: ss(initials(&name)),
            }
        })
        .collect()
}

/// Entiteiten per ruimte (zonder verborgen/diagnose, tenzij gevraagd)
fn area_entities<'a>(h: &'a Home, area: &str, hidden: bool) -> Vec<&'a Entity> {
    h.entities
        .values()
        .filter(|e| !boring(e.domain()) && h.area_of(&e.id) == Some(area) && (hidden || h.visible(&e.id)))
        .collect()
}

fn area_temp(h: &Home, a: &crate::ha::Area, list: &[&Entity]) -> String {
    let t = a
        .temp
        .as_ref()
        .and_then(|id| h.get(id))
        .or_else(|| list.iter().copied().find(|e| e.domain() == "sensor" && e.str_attr("device_class") == Some("temperature") && e.state.parse::<f64>().is_ok()))
        .or_else(|| list.iter().copied().find(|e| e.domain() == "climate" && e.num("current_temperature").is_some()));
    match t {
        Some(e) if e.domain() == "climate" => format!("{}°", fmt::number(e.num("current_temperature").unwrap_or(0.0), Some(1))),
        Some(e) => e.state.parse::<f64>().map(|v| format!("{}°", fmt::number(v, Some(1)))).unwrap_or_default(),
        None => String::new(),
    }
}

pub fn floors(h: &Home, hidden: bool) -> Vec<FloorRow> {
    let card = |a: &crate::ha::Area| -> AreaCard {
        let list = area_entities(h, &a.id, hidden);
        let lights: Vec<&&Entity> = list.iter().filter(|e| e.domain() == "light").collect();
        let on: Vec<&&Entity> = lights.iter().copied().filter(|e| e.state == "on").collect();
        let playing = list.iter().any(|e| e.domain() == "media_player" && e.state == "playing");
        let mut sub = vec![];
        if !on.is_empty() {
            sub.push(if on.len() == 1 { "1 lamp aan".to_string() } else { format!("{} lampen aan", on.len()) });
        }
        if playing {
            sub.push("muziek".into());
        }
        if let Some(c) = list.iter().find(|e| e.domain() == "climate" && fmt::is_on(e)) {
            sub.push(fmt::hvac(&c.state).to_lowercase());
        }
        if sub.is_empty() {
            sub.push(if list.is_empty() { "Leeg".into() } else if list.len() == 1 { "1 apparaat".into() } else { format!("{} apparaten", list.len()) });
        }
        let col = on.first().and_then(|e| fmt::active_color(e)).unwrap_or(if playing { 0x4361EE } else { 0xFFB300 });
        AreaCard {
            id: ss(&a.id),
            name: ss(&a.name),
            icon: ss(icons::get(a.icon.as_deref().unwrap_or_else(|| guess_area_icon(&a.name)))),
            sub: ss(sub.join(" · ")),
            temp: ss(area_temp(h, a, &list)),
            lights: on.len() as i32,
            has_lights: !lights.is_empty(),
            col: rgb(col),
            active: !on.is_empty() || playing,
        }
    };
    let mut out = vec![];
    for f in &h.floors {
        let areas: Vec<AreaCard> = h.areas.iter().filter(|a| a.floor.as_deref() == Some(&f.id)).map(card).collect();
        if !areas.is_empty() {
            out.push(FloorRow { name: ss(&f.name), icon: ss(icons::get(f.icon.as_deref().unwrap_or("home-floor-1"))), areas: model(areas) });
        }
    }
    let loose: Vec<AreaCard> = h.areas.iter().filter(|a| a.floor.as_ref().map_or(true, |id| !h.floors.iter().any(|f| &f.id == id))).map(card).collect();
    if !loose.is_empty() {
        out.push(FloorRow { name: ss(if out.is_empty() { "Ruimtes" } else { "Overige ruimtes" }), icon: ss(""), areas: model(loose) });
    }
    out
}

fn guess_area_icon(name: &str) -> &'static str {
    let n = name.to_lowercase();
    if n.contains("slaap") {
        "bed"
    } else if n.contains("keuken") {
        "stove"
    } else if n.contains("woon") {
        "sofa"
    } else if n.contains("badk") {
        "shower"
    } else if n.contains("buiten") || n.contains("tuin") {
        "tree"
    } else if n.contains("meter") {
        "meter-electric"
    } else if n.contains("overloop") || n.contains("hal") || n.contains("gang") {
        "stairs"
    } else if n.contains("zolder") {
        "home-roof"
    } else if n.contains("garage") {
        "garage"
    } else if n.contains("kantoor") || n.contains("werk") {
        "desk"
    } else if n == "ai" {
        "robot"
    } else {
        "texture-box"
    }
}

pub struct AreaView {
    pub name: String,
    pub icon: String,
    pub sub: String,
    pub has_lights: bool,
    pub lights_on: bool,
    pub sections: Vec<Section>,
}

pub fn area(h: &Home, id: &str, hidden: bool) -> AreaView {
    let a = h.area(id).cloned().unwrap_or_default();
    let list = area_entities(h, id, hidden);
    let mut by: HashMap<&'static str, Vec<&Entity>> = HashMap::new();
    for e in &list {
        by.entry(domain_title(e.domain())).or_default().push(e);
    }
    let mut groups: Vec<(&'static str, Vec<&Entity>)> = by.into_iter().collect();
    groups.sort_by_key(|(_, v)| domain_rank(v[0].domain()));
    let sections = groups
        .into_iter()
        .map(|(t, mut v)| {
            v.sort_by_key(|e| h.name(e, Some(&a.name)).to_lowercase());
            let on = v.iter().filter(|e| fmt::is_on(e) && fmt::toggleable(e.domain())).count();
            Section {
                title: ss(t),
                right: ss(if on > 0 { format!("{on} aan") } else { String::new() }),
                tiles: model(v.iter().map(|e| tile(h, e, Some(&a.name))).collect()),
            }
        })
        .collect();
    let lights: Vec<&&Entity> = list.iter().filter(|e| e.domain() == "light").collect();
    let temp = area_temp(h, &a, &list);
    let mut sub = vec![];
    if !temp.is_empty() {
        sub.push(temp);
    }
    sub.push(format!("{} apparaten", list.len()));
    AreaView {
        icon: icons::get(a.icon.as_deref().unwrap_or_else(|| guess_area_icon(&a.name))),
        name: a.name.clone(),
        sub: sub.join(" · "),
        has_lights: !lights.is_empty(),
        lights_on: lights.iter().any(|e| e.state == "on"),
        sections,
    }
}

pub fn area_lights(h: &Home, id: &str) -> Vec<String> {
    area_entities(h, id, false).into_iter().filter(|e| e.domain() == "light").map(|e| e.id.clone()).collect()
}

// ───────────── media ─────────────

pub fn mmss(s: f64) -> String {
    let s = s.max(0.0) as i64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

pub fn media_players(h: &Home) -> Vec<&Entity> {
    let mut v: Vec<&Entity> = h
        .entities
        .values()
        .filter(|e| e.domain() == "media_player" && h.visible(&e.id) && !matches!(e.state.as_str(), "unavailable" | "off" | "standby" | "unknown"))
        .collect();
    let rank = |e: &Entity| match e.state.as_str() {
        "playing" => 0,
        "paused" => 1,
        _ => if e.str_attr("media_title").is_some() { 2 } else { 3 },
    };
    v.sort_by_key(|e| (rank(e), h.name(e, None).to_lowercase()));
    v
}

pub fn media(h: &Home, e: &Entity, art: Option<(slint::Image, Color, Color)>) -> Media {
    let f = e.features();
    let playing = e.state == "playing";
    let dur = e.num("media_duration").unwrap_or(0.0);
    let mut pos = e.num("media_position").unwrap_or(0.0);
    if playing {
        if let Some(t) = e.str_attr("media_position_updated_at").and_then(fmt::parse_iso) {
            pos += chrono::Utc::now().timestamp_millis() as f64 / 1000.0 - t;
        }
    }
    let pos = pos.min(dur.max(0.0));
    let sources: Vec<SharedString> = e.attr("source_list").as_array().into_iter().flatten().filter_map(|s| s.as_str()).map(ss).collect();
    let source = e.str_attr("source").unwrap_or("");
    let source_idx = sources.iter().position(|s| s.as_str() == source).map(|i| i as i32).unwrap_or(-1);
    let (img, g1, g2) = match art {
        Some((i, a, b)) => (Some(i), a, b),
        None => (None, rgb(0x04B6FF), rgb(0x7C4DFF)),
    };
    let repeat = match e.str_attr("repeat") {
        Some("all") => 1,
        Some("one") => 2,
        _ => 0,
    };
    Media {
        id: ss(&e.id),
        name: ss(h.name(e, None)),
        state: ss(fmt::state(h, e)),
        title: ss(e.str_attr("media_title").unwrap_or("")),
        artist: ss(e.str_attr("media_artist").or(e.str_attr("media_album_name")).or(e.str_attr("app_name")).unwrap_or("")),
        has_art: img.is_some(),
        art: img.unwrap_or_default(),
        playing,
        on: fmt::is_on(e),
        avail: e.state != "unavailable",
        vol: e.num("volume_level").unwrap_or(0.0) as f32,
        has_vol: f & 4 != 0,
        muted: e.attr("is_volume_muted").as_bool().unwrap_or(false),
        source: ss(source),
        sources: model(sources),
        source_idx,
        g1,
        g2,
        can_prev: f & 16 != 0,
        can_next: f & 32 != 0,
        can_power: f & 128 != 0 || f & 256 != 0,
        progress: if dur > 0.0 { (pos / dur) as f32 } else { 0.0 },
        pos: ss(if dur > 0.0 { mmss(pos) } else { String::new() }),
        dur: ss(if dur > 0.0 { mmss(dur) } else { String::new() }),
        icon: ss(icon_of(h, e)),
        shuffle: e.attr("shuffle").as_bool().unwrap_or(false),
        repeat,
        can_shuffle: f & 32768 != 0,
    }
}

pub fn art_url(e: &Entity) -> Option<String> {
    e.str_attr("entity_picture_local").or(e.str_attr("entity_picture")).map(str::to_string)
}

// ───────────── detail ─────────────

pub struct DetailView {
    pub detail: Detail,
    pub controls: Vec<Ctl>,
    /// sleutel → ruwe optiewaarden (bij keuzes tonen we vertaalde labels)
    pub raw: HashMap<String, Vec<String>>,
    pub attrs: Vec<KV>,
}

fn ctl(kind: i32, key: &str, label: &str) -> Ctl {
    Ctl { kind, key: ss(key), label: ss(label), value: 0.0, min: 0.0, max: 1.0, step: 1.0, text: ss(""), options: model(vec![]), sel: -1, unit: ss("") }
}

fn choice(raw: &mut HashMap<String, Vec<String>>, key: &str, label: &str, opts: &Value, current: Option<&str>, tr: fn(&str) -> String) -> Option<Ctl> {
    let list: Vec<String> = opts.as_array()?.iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
    if list.is_empty() {
        return None;
    }
    let mut c = ctl(2, key, label);
    c.sel = current.and_then(|cur| list.iter().position(|o| o == cur)).map(|i| i as i32).unwrap_or(-1);
    c.options = model(list.iter().map(|o| ss(tr(o))).collect());
    raw.insert(key.to_string(), list);
    Some(c)
}

fn buttons(raw: &mut HashMap<String, Vec<String>>, key: &str, label: &str, items: &[(&str, &str)]) -> Ctl {
    let mut c = ctl(3, key, label);
    c.options = model(items.iter().map(|(l, _)| ss(l)).collect());
    raw.insert(key.to_string(), items.iter().map(|(_, s)| s.to_string()).collect());
    c
}

fn same(s: &str) -> String {
    let mut c = s.replace('_', " ").chars().collect::<Vec<_>>();
    if let Some(f) = c.first_mut() {
        *f = f.to_ascii_uppercase();
    }
    c.into_iter().collect()
}

fn tr_mode(s: &str) -> String {
    match s {
        "auto" => "Automatisch".into(),
        "low" => "Laag".into(),
        "medium" | "middle" => "Middel".into(),
        "high" => "Hoog".into(),
        "quiet" | "Quiet" => "Stil".into(),
        "on" => "Aan".into(),
        "off" => "Uit".into(),
        "both" => "Beide".into(),
        "vertical" => "Verticaal".into(),
        "horizontal" => "Horizontaal".into(),
        "none" => "Geen".into(),
        "eco" => "Eco".into(),
        "away" => "Afwezig".into(),
        "home" => "Thuis".into(),
        "sleep" => "Slapen".into(),
        "comfort" => "Comfort".into(),
        "boost" => "Boost".into(),
        "activity" => "Activiteit".into(),
        "forward" => "Vooruit".into(),
        "reverse" => "Achteruit".into(),
        o => same(o),
    }
}

fn tr_hvac(s: &str) -> String {
    fmt::hvac(s).to_string()
}

fn slider(key: &str, label: &str, v: f64, min: f64, max: f64, step: f64, unit: &str) -> Ctl {
    let mut c = ctl(1, key, label);
    c.value = v as f32;
    c.min = min as f32;
    c.max = max as f32;
    c.step = step as f32;
    c.unit = ss(unit);
    c.text = ss(format!("{}{}", fmt::number(v, None), if unit.is_empty() { String::new() } else if unit == "%" { "%".into() } else { format!(" {unit}") }));
    c
}

const HIDE_ATTRS: [&str; 30] = [
    "friendly_name", "icon", "entity_picture", "entity_picture_local", "supported_features", "supported_color_modes", "color_mode", "entity_id", "attribution", "device_class",
    "unit_of_measurement", "state_class", "editable", "id", "hs_color", "rgb_color", "xy_color", "rgbw_color", "rgbww_color", "min_mireds", "max_mireds", "color_temp",
    "effect_list", "hvac_modes", "fan_modes", "swing_modes", "preset_modes", "source_list", "sound_mode_list", "options",
];

fn attr_text(v: &Value) -> String {
    match v {
        Value::Null => "–".into(),
        Value::Bool(b) => if *b { "Ja" } else { "Nee" }.into(),
        Value::Number(n) => n.as_f64().map(|f| fmt::number(f, None)).unwrap_or_else(|| n.to_string()),
        Value::String(s) => fmt::parse_iso(s).filter(|_| s.len() > 18).map(fmt::when).unwrap_or_else(|| s.clone()),
        Value::Array(a) => a.iter().map(attr_text).collect::<Vec<_>>().join(", "),
        Value::Object(_) => v.to_string(),
    }
}

fn attr_label(k: &str) -> String {
    match k {
        "brightness" => "Helderheid".into(),
        "color_temp_kelvin" => "Kleurtemperatuur (K)".into(),
        "min_color_temp_kelvin" => "Min. kleurtemperatuur".into(),
        "max_color_temp_kelvin" => "Max. kleurtemperatuur".into(),
        "current_temperature" => "Huidige temperatuur".into(),
        "temperature" => "Temperatuur".into(),
        "min_temp" => "Minimum".into(),
        "max_temp" => "Maximum".into(),
        "target_temp_step" => "Stap".into(),
        "hvac_action" => "Actie".into(),
        "fan_mode" => "Ventilator".into(),
        "swing_mode" => "Lamellen".into(),
        "preset_mode" => "Voorinstelling".into(),
        "humidity" => "Luchtvochtigheid".into(),
        "current_humidity" => "Huidige luchtvochtigheid".into(),
        "volume_level" => "Volume".into(),
        "is_volume_muted" => "Gedempt".into(),
        "media_title" => "Titel".into(),
        "media_artist" => "Artiest".into(),
        "media_album_name" => "Album".into(),
        "source" => "Bron".into(),
        "latitude" => "Breedtegraad".into(),
        "longitude" => "Lengtegraad".into(),
        "gps_accuracy" => "GPS-nauwkeurigheid".into(),
        "battery_level" => "Batterij".into(),
        "last_triggered" => "Laatst uitgevoerd".into(),
        "mode" => "Modus".into(),
        "current" => "Lopend".into(),
        "installed_version" => "Geïnstalleerd".into(),
        "latest_version" => "Nieuwste versie".into(),
        "release_url" => "Release-notities".into(),
        "user_id" => "Gebruiker".into(),
        "device_trackers" => "Trackers".into(),
        "source_type" => "Bron".into(),
        "effect" => "Effect".into(),
        o => same(o),
    }
}

pub fn detail(h: &Home, e: &Entity, fav: bool) -> DetailView {
    let d = e.domain().to_string();
    let on = fmt::is_on(e);
    let col = fmt::active_color(e).unwrap_or(match d.as_str() {
        "scene" | "script" => 0x7C4DFF,
        _ => 0x04B6FF,
    });
    let area = h.area_of(&e.id).and_then(|a| h.area(a)).map(|a| a.name.clone());
    let device = h.reg.get(&e.id).and_then(|r| r.device.as_ref()).and_then(|id| h.devices.get(id)).map(|d| d.name.clone());
    let mut sub = vec![];
    if let Some(a) = &area {
        sub.push(a.clone());
    }
    if let Some(dv) = device.filter(|dv| Some(dv) != area.as_ref() && !h.name(e, None).starts_with(dv.as_str())) {
        sub.push(dv);
    }
    sub.push(fmt::ago(e.lc));
    let mut det = Detail {
        id: ss(&e.id),
        domain: ss(&d),
        name: ss(h.name(e, None)),
        sub: ss(sub.join(" · ")),
        state: ss(fmt::state(h, e)),
        icon: ss(icon_of(h, e)),
        on,
        col: rgb(col),
        avail: e.state != "unavailable",
        fav,
        kind: kind(&d),
        ..Default::default()
    };
    let mut controls = vec![];
    let mut raw = HashMap::new();
    match d.as_str() {
        "light" => {
            let modes: Vec<&str> = e.attr("supported_color_modes").as_array().into_iter().flatten().filter_map(|v| v.as_str()).collect();
            det.has_bri = modes.iter().any(|m| *m != "onoff") || e.num("brightness").is_some();
            det.bri = (e.num("brightness").unwrap_or(0.0) / 255.0) as f32;
            det.has_ct = modes.contains(&"color_temp");
            let (lo, hi) = (e.num("min_color_temp_kelvin").unwrap_or(2000.0), e.num("max_color_temp_kelvin").unwrap_or(6500.0));
            det.ct = e.num("color_temp_kelvin").map(|k| ((k - lo) / (hi - lo).max(1.0)) as f32).unwrap_or(0.3);
            det.has_color = modes.iter().any(|m| matches!(*m, "hs" | "rgb" | "rgbw" | "rgbww" | "xy"));
            det.hue = e.attr("hs_color").get(0).and_then(|v| v.as_f64()).map(|h| (h / 360.0) as f32).unwrap_or(0.0);
            det.state = ss(if on { "Aan" } else if e.state == "off" { "Uit" } else { "" });
            if det.state.is_empty() {
                det.state = ss(fmt::state(h, e));
            }
            if let Some(c) = choice(&mut raw, "effect", "Effect", e.attr("effect_list"), e.str_attr("effect"), same) {
                controls.push(c);
            }
        }
        "climate" => {
            let cur = e.num("current_temperature");
            det.cur_temp = ss(cur.map(|t| format!("{}°", fmt::number(t, Some(1)))).unwrap_or_default());
            det.has_target = e.num("temperature").is_some();
            let t = e.num("temperature").unwrap_or(20.0);
            det.target = t as f32;
            det.target_text = ss(format!("{}°", fmt::number(t, if e.num("target_temp_step").unwrap_or(0.5) < 1.0 { Some(1) } else { Some(0) })));
            det.tstep = e.num("target_temp_step").unwrap_or(if e.str_attr("temperature_unit") == Some("°F") { 1.0 } else { 0.5 }) as f32;
            det.action = ss(match e.str_attr("hvac_action") {
                Some(a) => fmt::hvac_action(a).to_string(),
                None => fmt::hvac(&e.state).to_string(),
            });
            det.state = ss(fmt::hvac(&e.state));
            if let Some(c) = choice(&mut raw, "hvac_mode", "Modus", e.attr("hvac_modes"), Some(&e.state), tr_hvac) {
                controls.push(c);
            }
            if let Some(c) = choice(&mut raw, "fan_mode", "Ventilator", e.attr("fan_modes"), e.str_attr("fan_mode"), tr_mode) {
                controls.push(c);
            }
            if let Some(c) = choice(&mut raw, "swing_mode", "Lamellen", e.attr("swing_modes"), e.str_attr("swing_mode"), tr_mode) {
                controls.push(c);
            }
            if let Some(c) = choice(&mut raw, "swing_horizontal_mode", "Lamellen horizontaal", e.attr("swing_horizontal_modes"), e.str_attr("swing_horizontal_mode"), tr_mode) {
                controls.push(c);
            }
            if let Some(c) = choice(&mut raw, "preset_mode", "Voorinstelling", e.attr("preset_modes"), e.str_attr("preset_mode"), tr_mode) {
                controls.push(c);
            }
            if let (Some(hu), true) = (e.num("humidity"), e.features() & 4 != 0) {
                controls.push(slider("humidity", "Luchtvochtigheid", hu, e.num("min_humidity").unwrap_or(30.0), e.num("max_humidity").unwrap_or(99.0), 1.0, "%"));
            }
        }
        "cover" => {
            det.has_pos = e.num("current_position").is_some();
            det.pos = (e.num("current_position").unwrap_or(0.0) / 100.0) as f32;
            if let Some(t) = e.num("current_tilt_position") {
                controls.push(slider("tilt", "Kanteling", t, 0.0, 100.0, 1.0, "%"));
            }
        }
        "fan" => {
            if let Some(p) = e.num("percentage") {
                controls.push(slider("percentage", "Snelheid", p, 0.0, 100.0, e.num("percentage_step").unwrap_or(1.0), "%"));
            }
            if let Some(c) = choice(&mut raw, "preset_mode", "Voorinstelling", e.attr("preset_modes"), e.str_attr("preset_mode"), tr_mode) {
                controls.push(c);
            }
            if let Some(o) = e.attr("oscillating").as_bool() {
                let mut c = ctl(0, "oscillating", "Zwenken");
                c.value = if o { 1.0 } else { 0.0 };
                controls.push(c);
            }
        }
        "media_player" => {
            if let Some(c) = choice(&mut raw, "sound_mode", "Geluidsmodus", e.attr("sound_mode_list"), e.str_attr("sound_mode"), same) {
                controls.push(c);
            }
        }
        "select" | "input_select" => {
            if let Some(c) = choice(&mut raw, "option", "Keuze", e.attr("options"), Some(&e.state), same) {
                controls.push(c);
            }
            det.big = ss(same(&e.state));
        }
        "number" | "input_number" => {
            let v = e.state.parse::<f64>().unwrap_or(0.0);
            let (min, max, step) = (e.num("min").unwrap_or(0.0), e.num("max").unwrap_or(100.0), e.num("step").unwrap_or(1.0));
            let unit = e.str_attr("unit_of_measurement").unwrap_or("");
            let mut c = if e.str_attr("mode") == Some("box") || (max - min) / step > 1000.0 { ctl(4, "value", "Waarde") } else { slider("value", "Waarde", v, min, max, step, unit) };
            c.value = v as f32;
            c.step = step as f32;
            c.text = ss(fmt::state(h, e));
            controls.push(c);
            det.big = ss(fmt::state(h, e));
        }
        "input_text" | "text" => {
            let mut c = ctl(5, "text", "Tekst");
            c.text = ss(&e.state);
            controls.push(c);
        }
        "vacuum" => {
            controls.push(buttons(&mut raw, "vacuum", "Bediening", &[("Start", "start"), ("Pauze", "pause"), ("Stop", "stop"), ("Naar station", "return_to_base"), ("Zoeken", "locate")]));
            if let Some(c) = choice(&mut raw, "fan_speed", "Zuigkracht", e.attr("fan_speed_list"), e.str_attr("fan_speed"), tr_mode) {
                controls.push(c);
            }
        }
        "lock" => {
            let mut items = vec![("Op slot", "lock"), ("Ontgrendelen", "unlock")];
            if e.features() & 1 != 0 {
                items.push(("Openen", "open"));
            }
            controls.push(buttons(&mut raw, "lock", "Slot", &items));
        }
        "alarm_control_panel" => {
            controls.push(buttons(&mut raw, "alarm", "Alarm", &[("Uit", "alarm_disarm"), ("Thuis", "alarm_arm_home"), ("Afwezig", "alarm_arm_away"), ("Nacht", "alarm_arm_night")]));
        }
        "automation" => {
            controls.push(buttons(&mut raw, "service", "Acties", &[("Nu uitvoeren", "automation.trigger")]));
        }
        "timer" => {
            controls.push(buttons(&mut raw, "service", "Timer", &[("Start", "timer.start"), ("Pauze", "timer.pause"), ("Stop", "timer.cancel")]));
        }
        "counter" => {
            controls.push(buttons(&mut raw, "service", "Teller", &[("−1", "counter.decrement"), ("+1", "counter.increment"), ("Terugzetten", "counter.reset")]));
            det.big = ss(&e.state);
        }
        "humidifier" => {
            if let Some(hu) = e.num("humidity") {
                controls.push(slider("humidity", "Doel", hu, e.num("min_humidity").unwrap_or(0.0), e.num("max_humidity").unwrap_or(100.0), 1.0, "%"));
            }
            if let Some(c) = choice(&mut raw, "mode", "Modus", e.attr("available_modes"), e.str_attr("mode"), tr_mode) {
                controls.push(c);
            }
        }
        "water_heater" => {
            if let Some(t) = e.num("temperature") {
                let mut c = ctl(4, "temperature", "Temperatuur");
                c.value = t as f32;
                c.step = e.num("target_temp_step").unwrap_or(1.0) as f32;
                c.text = ss(format!("{}°", fmt::number(t, None)));
                controls.push(c);
            }
            if let Some(c) = choice(&mut raw, "operation_mode", "Modus", e.attr("operation_list"), e.str_attr("operation_mode"), tr_mode) {
                controls.push(c);
            }
        }
        "update" => {
            det.can_install = e.state == "on" && e.features() & 1 != 0 && !e.attr("in_progress").as_bool().unwrap_or(false);
            det.notes = ss(e.str_attr("release_summary").unwrap_or(""));
            det.big = ss(if e.state == "on" { e.str_attr("latest_version").unwrap_or("") } else { e.str_attr("installed_version").unwrap_or("") });
            if e.attr("in_progress").as_bool().unwrap_or(false) || e.num("update_percentage").is_some() {
                det.state = ss(format!("Installeren… {}", e.num("update_percentage").map(|p| format!("{p:.0}%")).unwrap_or_default()));
            }
        }
        "sensor" => {
            if e.state.parse::<f64>().is_ok() {
                det.big = ss(fmt::state(h, e));
            }
        }
        "weather" => {
            det.big = ss(e.num("temperature").map(|t| format!("{}°", fmt::number(t, Some(1)))).unwrap_or_default());
            det.state = ss(fmt::weather(&e.state));
        }
        _ => {}
    }
    let attrs: Vec<KV> = e
        .attrs
        .iter()
        .filter(|(k, v)| !HIDE_ATTRS.contains(&k.as_str()) && !v.is_null() && !k.ends_with("_list"))
        .map(|(k, v)| {
            let val = match (k.as_str(), v) {
                ("brightness", _) => v.as_f64().map(|b| format!("{}%", (b / 2.55).round())).unwrap_or_default(),
                ("hvac_action", Value::String(a)) => fmt::hvac_action(a).to_string(),
                ("hvac_mode", Value::String(a)) => fmt::hvac(a).to_string(),
                ("fan_mode" | "swing_mode" | "preset_mode" | "swing_horizontal_mode", Value::String(a)) => tr_mode(a),
                (k, Value::Number(_)) if k.contains("temp") && !k.contains("step") => format!("{}°", attr_text(v)),
                (k, Value::Number(_)) if k.contains("humidity") => format!("{}%", attr_text(v)),
                _ => attr_text(v),
            };
            KV { k: ss(attr_label(k)), v: ss(val.chars().take(300).collect::<String>()) }
        })
        .chain(std::iter::once(KV { k: ss("Entiteit"), v: ss(&e.id) }))
        .collect();
    DetailView { detail: det, controls, raw, attrs }
}

/// Grafiekpad (viewbox 1000×300) uit [(tijd, waarde)] over de laatste 24 uur.
pub fn graph(points: &[(f64, f64)], start: f64, end: f64) -> Option<(String, String, f64, f64)> {
    if points.len() < 2 {
        return None;
    }
    let lo = points.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let hi = points.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    let span = if (hi - lo).abs() < 1e-9 { 1.0 } else { hi - lo };
    let x = |t: f64| ((t - start) / (end - start)).clamp(0.0, 1.0) * 1000.0;
    let y = |v: f64| 285.0 - (v - lo) / span * 270.0;
    let mut line = String::new();
    let mut last_y = y(points[0].1);
    for (i, (t, v)) in points.iter().enumerate() {
        let (px, py) = (x(*t), y(*v));
        if i == 0 {
            line.push_str(&format!("M{px:.1} {py:.1}"));
        } else {
            line.push_str(&format!(" L{px:.1} {py:.1}"));
        }
        last_y = py;
    }
    line.push_str(&format!(" L1000 {last_y:.1}"));
    let fill = format!("{line} L1000 300 L{:.1} 300 Z", x(points[0].0));
    Some((line, fill, lo, hi))
}

pub fn search(h: &Home, q: &str, hidden: bool, pick: bool) -> Vec<Tile> {
    let q = q.trim().to_lowercase();
    let mut v: Vec<(usize, &Entity)> = h
        .entities
        .values()
        .filter(|e| !boring(e.domain()) && (hidden || h.visible(&e.id)))
        .filter(|e| !pick || fmt::toggleable(e.domain()) || fmt::runnable(e.domain()) || matches!(e.domain(), "sensor" | "binary_sensor" | "climate"))
        .filter_map(|e| {
            if q.is_empty() {
                return Some((domain_rank(e.domain()) + 10, e));
            }
            let name = h.name(e, None).to_lowercase();
            let area = h.area_of(&e.id).and_then(|a| h.area(a)).map(|a| a.name.to_lowercase()).unwrap_or_default();
            if name.starts_with(&q) {
                Some((0, e))
            } else if name.contains(&q) {
                Some((1, e))
            } else if area.contains(&q) || e.id.contains(&q) {
                Some((2, e))
            } else {
                None
            }
        })
        .collect();
    v.sort_by_key(|(r, e)| (*r, h.name(e, None).to_lowercase()));
    v.into_iter().take(if q.is_empty() { 40 } else { 80 }).map(|(_, e)| tile(h, e, None)).collect()
}

pub fn list(h: &Home, page: &str, filter: i32, hidden: bool) -> (Vec<Tile>, Vec<String>) {
    let (filters, domains): (Vec<&str>, Vec<Vec<&str>>) = match page {
        "automations" => (vec!["Automatiseringen", "Scripts", "Scènes"], vec![vec!["automation"], vec!["script"], vec!["scene"]]),
        "entities" => (
            vec!["Alles", "Lampen", "Klimaat", "Schakelaars", "Sensoren"],
            vec![vec![], vec!["light"], vec!["climate", "fan", "humidifier", "water_heater"], vec!["switch", "input_boolean"], vec!["sensor", "binary_sensor"]],
        ),
        "people" => (vec!["Personen", "Apparaten"], vec![vec!["person"], vec!["device_tracker"]]),
        "updates" => (vec!["Beschikbaar", "Alles"], vec![vec!["update"], vec!["update"]]),
        "energy" => (vec![], vec![vec!["sensor"]]),
        _ => (vec![], vec![vec![]]),
    };
    let f = (filter.max(0) as usize).min(domains.len().saturating_sub(1));
    let ds = &domains[f];
    let mut v: Vec<&Entity> = h
        .entities
        .values()
        .filter(|e| !boring(e.domain()) && (hidden || h.visible(&e.id) || page == "updates"))
        .filter(|e| ds.is_empty() || ds.contains(&e.domain()))
        .filter(|e| match page {
            "updates" if f == 0 => e.state == "on",
            "energy" => matches!(e.str_attr("device_class"), Some("power" | "energy" | "gas" | "water" | "monetary")),
            _ => true,
        })
        .collect();
    v.sort_by_key(|e| match page {
        "energy" => (if e.str_attr("device_class") == Some("power") { 0 } else { 1 }, h.name(e, None).to_lowercase()),
        "automations" => (0, h.name(e, None).to_lowercase()),
        _ => (domain_rank(e.domain()), h.name(e, None).to_lowercase()),
    });
    (v.into_iter().take(400).map(|e| tile(h, e, None)).collect(), filters.into_iter().map(str::to_string).collect())
}

pub fn more(h: &Home, notices: usize) -> Vec<NavRow> {
    let updates = h.entities.values().filter(|e| e.domain() == "update" && e.state == "on").count();
    let todo = h.entities.values().filter(|e| e.domain() == "todo").count();
    let nav = |key: &str, icon: &str, label: &str, badge: String, col: u32| NavRow { key: ss(key), icon: ss(icons::get(icon)), label: ss(label), badge: ss(badge), col: rgb(col) };
    let mut v = vec![
        nav("notices", "bell", "Meldingen", if notices > 0 { notices.to_string() } else { String::new() }, 0xFF3B30),
        nav("logbook", "format-list-bulleted-type", "Logboek", String::new(), 0x34C759),
        nav("automations", "robot", "Automatiseringen en scènes", String::new(), 0x7C4DFF),
        nav("people", "account-group", "Personen", String::new(), 0xFF9500),
    ];
    if todo > 0 {
        v.push(nav("todo", "clipboard-list", "Lijstjes", String::new(), 0x04B6FF));
    }
    v.push(nav("energy", "lightning-bolt", "Energie", String::new(), 0xFFCC00));
    v.push(nav("updates", "package-up", "Updates", if updates > 0 { updates.to_string() } else { String::new() }, 0x007AFF));
    v.push(nav("entities", "devices", "Alle apparaten", h.entities.len().to_string(), 0x8E8E93));
    v.push(nav("widgets", "view-grid-plus", "Tegels en widgets", String::new(), 0x04B6FF));
    v.push(nav("web", "open-in-new", "Home Assistant in browser", String::new(), 0x18BCF2));
    v
}

pub fn page_title(page: &str) -> &'static str {
    match page {
        "notices" => "Meldingen",
        "logbook" => "Logboek",
        "automations" => "Automatiseringen",
        "people" => "Personen",
        "todo" => "Lijstjes",
        "energy" => "Energie",
        "updates" => "Updates",
        "entities" => "Alle apparaten",
        "widgets" => "Tegels en widgets",
        _ => "",
    }
}

pub fn log_row(h: &Home, ev: &Value) -> Option<LogRow> {
    let id = ev["entity_id"].as_str().unwrap_or("");
    let when = ev["when"].as_f64().or_else(|| ev["when"].as_str().and_then(fmt::parse_iso))?;
    let e = h.get(id);
    let name = ev["name"].as_str().map(str::to_string).or_else(|| e.map(|e| h.name(e, None))).unwrap_or_else(|| id.to_string());
    let text = match (e, ev["state"].as_str()) {
        (Some(e), Some(s)) => {
            let mut fake = e.clone();
            fake.state = s.to_string();
            if e.domain() == "media_player" && s == "playing" {
                "Begon met spelen".to_string()
            } else {
                fmt::state(h, &fake)
            }
        }
        _ => ev["message"].as_str().unwrap_or("").to_string(),
    };
    let (icon, col) = match e {
        Some(e) => {
            let mut fake = e.clone();
            if let Some(s) = ev["state"].as_str() {
                fake.state = s.to_string();
            }
            (icon_of(h, &fake), fmt::active_color(&fake).unwrap_or(IDLE))
        }
        None => (icons::get("information-outline"), IDLE),
    };
    Some(LogRow { id: ss(if e.is_some() { id } else { "" }), icon: ss(icon), name: ss(name), text: ss(text), when: ss(fmt::clock(when)), col: rgb(col), head: ss("") })
}
