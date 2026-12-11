slint::include_modules!();

pub mod auth;
pub mod demo;
pub mod fmt;
pub mod ha;
pub mod icons;
pub mod mobile;
pub mod platform;
pub mod raster;
pub mod rest;
pub mod store;
pub mod update;
pub mod view;

use crate::ha::{lock as hlock, Conn, Shared, Status};
use crate::store::Store;
use serde_json::{json, Value};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

static DIRTY: AtomicBool = AtomicBool::new(true);
static CONN: OnceLock<Conn> = OnceLock::new();
static STORE: OnceLock<Store> = OnceLock::new();

fn dirty() {
    DIRTY.store(true, Ordering::SeqCst);
}

/// Aangeroepen vanuit MainActivity.onResume/onPause.
pub fn lifecycle(resumed: bool) {
    let Some(c) = CONN.get() else { return };
    if resumed {
        c.reconnect();
        if let Some(s) = STORE.get().cloned() {
            std::thread::spawn(move || {
                let _ = mobile::update_sensors(&s);
            });
        }
    } else {
        c.disconnect();
    }
}

thread_local! {
    static WINDOW: RefCell<Option<slint::Weak<AppWindow>>> = RefCell::new(None);
}

/// Terugknop: sluit wat open staat of gaat een stap terug. false = niets meer te sluiten.
pub fn back() -> bool {
    let Some(ui) = WINDOW.with(|w| w.borrow().as_ref().and_then(|w| w.upgrade())) else { return false };
    let a = ui.global::<App>();
    if a.get_detail_open() {
        a.set_detail_open(false);
    } else if a.get_area_open() {
        a.set_area_open(false);
    } else if a.get_editing() {
        a.set_editing(false);
    } else if a.get_tab() == 7 {
        a.set_tab(if a.get_page() == "widgets" { 5 } else { 3 });
    } else if a.get_tab() == 6 && a.get_pick_mode() >= 2 && a.get_pick_mode() < 100 {
        a.set_pick_mode(0);
        a.set_tab(7);
    } else if a.get_tab() != 0 {
        a.set_pick_mode(0);
        a.set_tab(0);
    } else {
        return false;
    }
    true
}

fn ss(s: impl AsRef<str>) -> SharedString {
    s.as_ref().into()
}

/// Werkt een bestaand VecModel rij voor rij bij (geen geflikker, scrollpositie blijft).
fn put<T: Clone + PartialEq + 'static>(cur: ModelRc<T>, set: impl FnOnce(ModelRc<T>), new: Vec<T>) {
    if let Some(vm) = cur.as_any().downcast_ref::<VecModel<T>>() {
        for (i, v) in new.iter().enumerate() {
            if i < vm.row_count() {
                if vm.row_data(i).as_ref() != Some(v) {
                    vm.set_row_data(i, v.clone());
                }
            } else {
                vm.push(v.clone());
            }
        }
        while vm.row_count() > new.len() {
            vm.remove(vm.row_count() - 1);
        }
    } else {
        set(ModelRc::new(VecModel::from(new)));
    }
}

// ───────────── plaatjes ─────────────

#[derive(Clone)]
enum Img {
    Loading,
    Ready(slint::Image, slint::Color, slint::Color),
    Failed,
}

thread_local! {
    static IMAGES: RefCell<HashMap<String, Img>> = RefCell::new(HashMap::new());
}

fn two_colors(img: &image::RgbaImage) -> (u32, u32) {
    // grove histogram op verzadigde kleuren, de twee meest voorkomende tinten
    let mut buckets: HashMap<u32, (u64, u64, u64, u64)> = HashMap::new();
    for p in img.pixels().step_by(7) {
        let (r, g, b) = (p[0] as u32, p[1] as u32, p[2] as u32);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        if max < 40 || max - min < 30 {
            continue;
        }
        let key = (r / 48) << 8 | (g / 48) << 4 | (b / 48);
        let e = buckets.entry(key).or_default();
        e.0 += r as u64;
        e.1 += g as u64;
        e.2 += b as u64;
        e.3 += 1;
    }
    let mut v: Vec<(u32, (u64, u64, u64, u64))> = buckets.into_iter().collect();
    v.sort_by_key(|(_, c)| std::cmp::Reverse(c.3));
    let col = |c: &(u64, u64, u64, u64)| ((c.0 / c.3) as u32) << 16 | ((c.1 / c.3) as u32) << 8 | (c.2 / c.3) as u32;
    let a = v.first().map(|x| col(&x.1)).unwrap_or(0x04B6FF);
    let b = v
        .iter()
        .skip(1)
        .find(|x| {
            let c = col(&x.1);
            let d = |s: u32| ((a >> s) & 255) as i32 - ((c >> s) & 255) as i32;
            d(16).abs() + d(8).abs() + d(0).abs() > 120
        })
        .map(|x| col(&x.1))
        .unwrap_or(0x7C4DFF);
    (a, b)
}

/// Plaatje voor een HA-pad of URL; None zolang het nog laadt.
fn image(url: &str) -> Option<(slint::Image, slint::Color, slint::Color)> {
    if url.is_empty() {
        return None;
    }
    let found = IMAGES.with(|m| m.borrow().get(url).cloned());
    match found {
        Some(Img::Ready(i, a, b)) => return Some((i, a, b)),
        Some(_) => return None,
        None => {}
    }
    IMAGES.with(|m| m.borrow_mut().insert(url.to_string(), Img::Loading));
    let Some(store) = STORE.get().cloned() else { return None };
    let url = url.to_string();
    std::thread::spawn(move || {
        let res = rest::bytes(&store, &url).ok().and_then(|b| image::load_from_memory(&b).ok()).map(|i| {
            let i = if i.width() > 600 || i.height() > 600 { i.thumbnail(600, 600) } else { i };
            let rgba = i.to_rgba8();
            let (a, b) = two_colors(&rgba);
            let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(rgba.as_raw(), rgba.width(), rgba.height());
            (buf, a, b)
        });
        let _ = slint::invoke_from_event_loop(move || {
            let v = match res {
                Some((buf, a, b)) => Img::Ready(slint::Image::from_rgba8(buf), view::rgb(a), view::rgb(b)),
                None => Img::Failed,
            };
            IMAGES.with(|m| {
                let mut m = m.borrow_mut();
                if m.len() > 80 {
                    m.retain(|_, v| matches!(v, Img::Loading));
                }
                m.insert(url, v);
            });
            dirty();
        });
    });
    None
}

// ───────────── toestand van de app ─────────────

#[derive(Default)]
struct Login {
    url: String,
    flow: String,
    fields: Vec<(String, String, bool, String)>, // naam, label, geheim, waarde
}

#[derive(Default)]
struct Ctx {
    area: Option<String>,
    detail: Option<String>,
    detail_raw: HashMap<String, Vec<String>>,
    detail_graph: Option<(String, String, String, String, String)>,
    detail_timeline: Vec<LogRow>,
    detail_pic: Option<String>,
    detail_loaded_for: String,
    page: String,
    log: Vec<LogRow>,
    log_state: String,
    notices: Vec<(String, String, String, f64)>,
    todo_lists: Vec<String>,
    todo_idx: usize,
    todo: Vec<TodoItem>,
    chat: Vec<Msg>,
    conv_id: Option<String>,
    login: Login,
    last_send: HashMap<String, Instant>,
    toast_seq: i32,
}

type Shared2 = Arc<Mutex<Ctx>>;

fn lock(c: &Shared2) -> std::sync::MutexGuard<'_, Ctx> {
    c.lock().unwrap_or_else(|e| e.into_inner())
}

struct App2 {
    ui: slint::Weak<AppWindow>,
    ctx: Shared2,
    home: Shared,
    store: Store,
    conn: Conn,
}

impl Clone for App2 {
    fn clone(&self) -> Self {
        App2 { ui: self.ui.clone(), ctx: self.ctx.clone(), home: self.home.clone(), store: self.store.clone(), conn: self.conn.clone() }
    }
}

impl App2 {
    fn toast(&self, msg: impl Into<String>) {
        let msg = msg.into();
        let w = self.ui.clone();
        let ctx = self.ctx.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = w.upgrade() {
                let mut c = lock(&ctx);
                c.toast_seq += 1;
                let a = ui.global::<App>();
                a.set_toast(msg.into());
                a.set_toast_seq(c.toast_seq);
            }
        });
    }

    fn haptic(&self, k: i32) {
        if self.store.get().haptics {
            platform::haptic(k);
        }
    }

    /// Servicecall met foutmelding als toast.
    fn service(&self, domain: &str, service: &str, data: Value) {
        let me = self.clone();
        let what = format!("{domain}.{service}");
        self.conn.call_service(domain, service, data, Value::Null, move |r| {
            if let Err(e) = r {
                me.toast(format!("{what}: {e}"));
            }
        });
    }

    fn optimistic(&self, id: &str, f: impl FnOnce(&mut ha::Entity)) {
        let mut h = hlock(&self.home);
        if let Some(e) = h.entities.get_mut(id) {
            f(e);
            h.rev += 1;
        }
        drop(h);
        dirty();
    }

    fn tap(&self, id: &str) {
        let Some(e) = hlock(&self.home).get(id).cloned() else { return };
        let d = e.domain().to_string();
        let target = json!({ "entity_id": id });
        let on = fmt::is_on(&e);
        match d.as_str() {
            "scene" | "script" => {
                self.service(&d, "turn_on", target);
                self.toast(format!("{} gestart", hlock(&self.home).name(&e, None)));
            }
            "button" | "input_button" => {
                self.service(&d, "press", target);
                self.toast("Ingedrukt");
            }
            "lock" => self.service("lock", if e.state == "locked" { "unlock" } else { "lock" }, target),
            "cover" => self.service("cover", "toggle", target),
            "media_player" => self.service("media_player", if on && e.state != "idle" { "media_play_pause" } else { "turn_on" }, target),
            "climate" => {
                self.service("climate", if on { "turn_off" } else { "turn_on" }, target);
            }
            "light" | "switch" | "input_boolean" | "fan" | "automation" | "siren" | "humidifier" | "remote" | "valve" => {
                self.service(&d, "toggle", target);
                if matches!(d.as_str(), "light" | "switch" | "input_boolean" | "fan" | "automation") {
                    self.optimistic(id, |e| e.state = if on { "off".into() } else { "on".into() });
                }
            }
            "update" => {}
            _ => {
                self.open(id);
                return;
            }
        }
        self.haptic(if on { 2 } else { 1 });
    }

    fn open(&self, id: &str) {
        {
            let mut c = lock(&self.ctx);
            c.detail = Some(id.to_string());
            c.detail_graph = None;
            c.detail_timeline.clear();
            c.detail_pic = None;
            c.detail_loaded_for.clear();
        }
        self.haptic(0);
        if let Some(ui) = self.ui.upgrade() {
            self.render(&ui);
            ui.global::<App>().set_detail_open(true);
        }
        self.load_history(id);
        self.load_extra(id);
    }

    fn load_history(&self, id: &str) {
        let Some(e) = hlock(&self.home).get(id).cloned() else { return };
        if matches!(e.domain(), "scene" | "script" | "button" | "input_button" | "update" | "camera" | "image" | "weather" | "todo") {
            return;
        }
        let now = chrono::Utc::now();
        let start = now - chrono::Duration::hours(24);
        let me = self.clone();
        let id = id.to_string();
        let numeric = e.domain() == "sensor" && e.state.parse::<f64>().is_ok() || matches!(e.domain(), "number" | "input_number");
        self.conn.send(
            json!({
                "type": "history/history_during_period",
                "start_time": start.to_rfc3339(),
                "end_time": now.to_rfc3339(),
                "entity_ids": [id],
                "minimal_response": true,
                "no_attributes": true,
                "significant_changes_only": false
            }),
            move |r| {
                let Ok(v) = r else { return };
                let list = v[&id].as_array().cloned().unwrap_or_default();
                let mut c = lock(&me.ctx);
                if c.detail.as_deref() != Some(id.as_str()) {
                    return;
                }
                let st = |x: &Value| x["s"].as_str().unwrap_or("").to_string();
                let t = |x: &Value| x["lu"].as_f64().or_else(|| x["lc"].as_f64()).unwrap_or(0.0);
                if numeric {
                    let pts: Vec<(f64, f64)> = list.iter().filter_map(|x| Some((t(x), st(x).parse::<f64>().ok()?))).collect();
                    let unit = e.str_attr("unit_of_measurement").unwrap_or("").to_string();
                    if let Some((line, fill, lo, hi)) = view::graph(&pts, start.timestamp() as f64, now.timestamp() as f64) {
                        let p = hlock(&me.home).reg.get(&id).and_then(|r| r.precision);
                        let f = |v: f64| format!("{} {}", fmt::number(v, p.or(Some(1))), unit).trim().to_string();
                        let avg = pts.iter().map(|p| p.1).sum::<f64>() / pts.len() as f64;
                        c.detail_graph = Some((line, fill, f(lo), f(hi), format!("gem. {}", f(avg))));
                    }
                } else {
                    let h = hlock(&me.home);
                    // alleen echte toestandswissels (kenmerkwijzigingen geven dubbele regels)
                    let mut changes: Vec<&Value> = vec![];
                    for x in &list {
                        if !st(x).is_empty() && changes.last().map_or(true, |p| st(p) != st(x)) {
                            changes.push(x);
                        }
                    }
                    let mut rows: Vec<LogRow> = changes
                        .into_iter()
                        .rev()
                        .take(12)
                        .filter_map(|x| view::log_row(&h, &json!({ "entity_id": id, "state": st(x), "when": t(x) })))
                        .collect();
                    for r in rows.iter_mut() {
                        r.id = ss("");
                        r.name = r.text.clone();
                        r.text = ss("");
                    }
                    c.detail_timeline = rows;
                }
                drop(c);
                dirty();
            },
        );
    }

    fn load_extra(&self, id: &str) {
        let Some(e) = hlock(&self.home).get(id).cloned() else { return };
        match e.domain() {
            "camera" => {
                lock(&self.ctx).detail_pic = Some(format!("/api/camera_proxy/{id}?t={}", chrono::Utc::now().timestamp() / 10));
            }
            "image" => {
                lock(&self.ctx).detail_pic = e.str_attr("entity_picture").map(str::to_string);
            }
            "weather" => {
                let me = self.clone();
                let id2 = id.to_string();
                let rx = self.conn.subscribe(json!({ "type": "weather/subscribe_forecast", "entity_id": id, "forecast_type": "daily" }), move |ev| {
                    let rows: Vec<LogRow> = ev["forecast"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .take(7)
                        .map(|f| {
                            let t = f["datetime"].as_str().and_then(fmt::parse_iso).unwrap_or(0.0);
                            let dt = chrono::DateTime::from_timestamp(t as i64, 0).map(|d| d.with_timezone(&chrono::Local));
                            use chrono::Datelike;
                            let day = dt.map(|d| fmt::DAGEN[d.weekday().num_days_from_monday() as usize].to_string()).unwrap_or_default();
                            let hi = f["temperature"].as_f64().map(|v| format!("{}°", fmt::number(v, Some(0)))).unwrap_or_default();
                            let lo = f["templow"].as_f64().map(|v| format!(" / {}°", fmt::number(v, Some(0)))).unwrap_or_default();
                            let rain = f["precipitation"].as_f64().filter(|r| *r > 0.0).map(|r| format!(" · {} mm", fmt::number(r, Some(1)))).unwrap_or_default();
                            let cond = f["condition"].as_str().unwrap_or("");
                            LogRow {
                                id: ss(""),
                                icon: ss(icons::get(icons::weather_icon(cond))),
                                name: ss(fmt::weather(cond)),
                                text: ss(format!("{hi}{lo}{rain}")),
                                when: ss(day),
                                col: view::rgb(0x04B6FF),
                                head: ss(""),
                            }
                        })
                        .collect();
                    let mut c = lock(&me.ctx);
                    if c.detail.as_deref() == Some(id2.as_str()) {
                        c.detail_timeline = rows;
                        dirty();
                    }
                });
                let conn = self.conn.clone();
                std::thread::spawn(move || {
                    if let Ok(sid) = rx.recv_timeout(Duration::from_secs(5)) {
                        std::thread::sleep(Duration::from_secs(4));
                        conn.unsubscribe(sid);
                    }
                });
            }
            _ => {}
        }
    }

    fn control(&self, id: &str, key: &str, val: &str) {
        let raw = lock(&self.ctx).detail_raw.get(key).cloned().unwrap_or_default();
        let pick = || val.parse::<usize>().ok().and_then(|i| raw.get(i).cloned()).unwrap_or_default();
        let d = id.split('.').next().unwrap_or("").to_string();
        let t = json!({ "entity_id": id });
        let num = val.parse::<f64>().unwrap_or(0.0);
        let with = |k: &str, v: Value| {
            let mut x = t.clone();
            x[k] = v;
            x
        };
        self.haptic(0);
        match key {
            "hvac_mode" => self.service("climate", "set_hvac_mode", with("hvac_mode", json!(pick()))),
            "fan_mode" => self.service("climate", "set_fan_mode", with("fan_mode", json!(pick()))),
            "swing_mode" => self.service("climate", "set_swing_mode", with("swing_mode", json!(pick()))),
            "swing_horizontal_mode" => self.service("climate", "set_swing_horizontal_mode", with("swing_horizontal_mode", json!(pick()))),
            "preset_mode" => self.service(&d, "set_preset_mode", with("preset_mode", json!(pick()))),
            "humidity" => self.service(&d, "set_humidity", with("humidity", json!(num.round()))),
            "effect" => self.service("light", "turn_on", with("effect", json!(pick()))),
            "percentage" => self.service("fan", "set_percentage", with("percentage", json!(num.round()))),
            "oscillating" => self.service("fan", "oscillate", with("oscillating", json!(val == "1"))),
            "sound_mode" => self.service("media_player", "select_sound_mode", with("sound_mode", json!(pick()))),
            "option" => self.service(&d, "select_option", with("option", json!(pick()))),
            "value" => {
                let step = hlock(&self.home).get(id).and_then(|e| e.num("step")).unwrap_or(1.0);
                let v = (num / step).round() * step;
                self.service(&d, "set_value", with("value", json!(v)));
            }
            "text" => self.service(&d, "set_value", with("value", json!(val))),
            "tilt" => self.service("cover", "set_cover_tilt_position", with("tilt_position", json!(num.round()))),
            "vacuum" => self.service("vacuum", &pick(), t),
            "fan_speed" => self.service("vacuum", "set_fan_speed", with("fan_speed", json!(pick()))),
            "lock" => self.service("lock", &pick(), t),
            "alarm" => self.service("alarm_control_panel", &pick(), t),
            "mode" => self.service("humidifier", "set_mode", with("mode", json!(pick()))),
            "temperature" => self.service("water_heater", "set_temperature", with("temperature", json!(num))),
            "operation_mode" => self.service("water_heater", "set_operation_mode", with("operation_mode", json!(pick()))),
            "service" => {
                let s = pick();
                if let Some((dd, ss_)) = s.split_once('.') {
                    self.service(dd, ss_, t);
                }
            }
            _ => {}
        }
    }

    // ───────────── render ─────────────

    fn render(&self, ui: &AppWindow) {
        let a = ui.global::<App>();
        let settings = self.store.get();
        let h = hlock(&self.home);
        let tab = a.get_tab();
        a.set_logged_in(settings.creds.is_some());
        a.set_status(match h.status {
            Status::Idle => 0,
            Status::Connecting => 1,
            Status::Connected => 2,
            Status::Offline => 3,
            Status::AuthFailed => 4,
        });
        a.set_status_text(ss(match h.status {
            Status::Connected => "Verbonden".to_string(),
            Status::Connecting => "Verbinden…".to_string(),
            Status::Idle => "Niet verbonden".to_string(),
            Status::Offline => if h.error.is_empty() { "Geen verbinding".into() } else { format!("Geen verbinding: {}", h.error) },
            Status::AuthFailed => h.error.clone(),
        }));
        a.set_loaded(h.loaded);
        let hidden = settings.show_hidden;
        let mut c = lock(&self.ctx);

        // Thuis (altijd: hij is het startscherm en goedkoop)
        if tab == 0 || !h.loaded {
            let blocks = settings.home_blocks(|| view::default_favorites(&h));
            let in_groups: Vec<String> = blocks.iter().filter(|b| b.kind == 3).flat_map(|b| b.entities.clone()).collect();
            let hv = view::home(&h, &in_groups);
            a.set_greeting(ss(&hv.greeting));
            a.set_hero_sub(ss(&hv.sub));
            a.set_hero_icon(ss(&hv.icon));
            a.set_hero_g1(hv.g1);
            a.set_hero_g2(hv.g2);
            a.set_lights_on(hv.lights_on);
            put(a.get_blocks(), |m| a.set_blocks(m), view::blocks(&h, &blocks, &hv, hidden, a.get_editing()));
        }
        // nu speelt (Thuis + Media)
        let players = view::media_players(&h);
        let playing = players.iter().find(|e| e.state == "playing" || e.state == "paused").copied();
        a.set_has_media(playing.is_some());
        if let Some(p) = playing {
            let art = view::art_url(p).and_then(|u| image(&u));
            a.set_now_playing(view::media(&h, p, art));
        }
        if tab == 2 {
            let list: Vec<Media> = players.iter().map(|e| view::media(&h, e, view::art_url(e).and_then(|u| image(&u)))).collect();
            // gekozen speler vasthouden op id
            let want = settings.media_player.clone();
            if let Some(i) = list.iter().position(|m| m.id.as_str() == want) {
                a.set_player_idx(i as i32);
            } else if a.get_player_idx() as usize >= list.len() {
                a.set_player_idx(0);
            }
            put(a.get_players(), |m| a.set_players(m), list);
        }
        if tab == 1 {
            put(a.get_floors(), |m| a.set_floors(m), view::floors(&h, hidden));
        }
        if let Some(id) = c.area.clone() {
            let av = view::area(&h, &id, hidden);
            a.set_area_name(ss(&av.name));
            a.set_area_icon(ss(&av.icon));
            a.set_area_sub(ss(&av.sub));
            a.set_area_has_lights(av.has_lights);
            a.set_area_lights_on(av.lights_on);
            put(a.get_area_sections(), |m| a.set_area_sections(m), av.sections);
        }
        if tab == 3 {
            put(a.get_more(), |m| a.set_more(m), view::more(&h, c.notices.len()));
        }
        if tab == 6 {
            let pick = a.get_pick_mode() > 0;
            put(a.get_results(), |m| a.set_results(m), view::search(&h, &a.get_search(), hidden, pick));
        }
        if tab == 7 {
            let page = c.page.clone();
            a.set_page(ss(&page));
            a.set_page_title(ss(view::page_title(&page)));
            match page.as_str() {
                "logbook" => {
                    put(a.get_log(), |m| a.set_log(m), c.log.clone());
                    a.set_log_state(ss(&c.log_state));
                }
                "notices" => {
                    let rows: Vec<LogRow> = c
                        .notices
                        .iter()
                        .map(|(id, title, msg, t)| LogRow { id: ss(id), icon: ss(""), name: ss(title), text: ss(msg), when: ss(fmt::ago(*t)), col: view::rgb(0xFF3B30), head: ss("") })
                        .collect();
                    put(a.get_notices(), |m| a.set_notices(m), rows);
                }
                "todo" => {
                    let lists: Vec<(String, String)> = h.entities.values().filter(|e| e.domain() == "todo").map(|e| (e.id.clone(), h.name(e, None))).collect();
                    c.todo_lists = lists.iter().map(|l| l.0.clone()).collect();
                    put(a.get_todo_lists(), |m| a.set_todo_lists(m), lists.iter().map(|l| ss(&l.1)).collect());
                    a.set_todo_idx(c.todo_idx as i32);
                    put(a.get_todo(), |m| a.set_todo(m), c.todo.clone());
                }
                "widgets" => {}
                _ => {
                    let (tiles, filters) = view::list(&h, &page, a.get_list_filter(), hidden);
                    put(a.get_list_filters(), |m| a.set_list_filters(m), filters.iter().map(ss).collect());
                    put(a.get_list_tiles(), |m| a.set_list_tiles(m), tiles);
                }
            }
            if page == "widgets" {
                put(a.get_tiles(), |m| a.set_tiles(m), tile_rows(&h, &settings.tiles));
            }
        }
        if tab == 5 {
            if let Some(cr) = &settings.creds {
                a.set_server(ss(&cr.url));
            }
            a.set_user(ss(&h.user));
            a.set_ha_version(ss(h.config["version"].as_str().unwrap_or("")));
            a.set_mobile(settings.mobile_app.is_some());
            a.set_push(settings.mobile_app.as_ref().map_or(false, |m| m.push));
            a.set_haptics(settings.haptics);
            a.set_show_hidden(settings.show_hidden);
            a.set_auto_update(settings.auto_update);
        }
        // detail
        if let Some(id) = c.detail.clone() {
            if let Some(e) = h.get(&id) {
                let fav = settings.home_blocks(Vec::new).iter().any(|b| b.kind == 3 && b.entities.contains(&id));
                let mut dv = view::detail(&h, e, fav);
                if let Some((line, fill, lo, hi, st)) = &c.detail_graph {
                    dv.detail.graph = ss(line);
                    dv.detail.graph_fill = ss(fill);
                    dv.detail.graph_min = ss(lo);
                    dv.detail.graph_max = ss(hi);
                    dv.detail.graph_state = ss(st);
                    dv.detail.has_graph = true;
                }
                dv.detail.timeline = ModelRc::new(VecModel::from(c.detail_timeline.clone()));
                if let Some(p) = c.detail_pic.clone() {
                    if let Some((img, _, _)) = image(&p) {
                        dv.detail.pic = img;
                        dv.detail.has_pic = true;
                    }
                }
                if e.domain() == "media_player" {
                    a.set_detail_media(view::media(&h, e, view::art_url(e).and_then(|u| image(&u))));
                }
                c.detail_raw = dv.raw;
                a.set_detail(dv.detail);
                put(a.get_controls(), |m| a.set_controls(m), dv.controls);
                put(a.get_attributes(), |m| a.set_attributes(m), dv.attrs);
            }
        }
        // chat
        put(a.get_chat(), |m| a.set_chat(m), c.chat.clone());
        // eerste keer na laden: standaardopbouw vastleggen, zodat bewerken en sterren werken
        if h.loaded && settings.home.is_empty() && !h.entities.is_empty() {
            let blocks = settings.home_blocks(|| view::default_favorites(&h));
            self.store.update(|s| s.home = blocks);
        }
    }

    // ───────────── inloggen ─────────────

    fn set_login(&self, step: i32, err: &str, busy: bool) {
        let w = self.ui.clone();
        let fields: Vec<Field> = lock(&self.ctx)
            .login
            .fields
            .iter()
            .map(|(n, l, s, v)| Field { name: ss(n), label: ss(l), secret: *s, value: ss(v) })
            .collect();
        let err = err.to_string();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = w.upgrade() {
                let a = ui.global::<App>();
                a.set_login_step(step);
                a.set_login_error(err.into());
                a.set_busy(busy);
                a.set_fields(ModelRc::new(VecModel::from(fields)));
            }
        });
    }

    fn apply_step(&self, r: Result<auth::Step, String>) {
        match r {
            Ok(auth::Step::Form { flow, step, fields, error }) => {
                let label = |n: &str| match n {
                    "username" => "Gebruikersnaam".to_string(),
                    "password" => "Wachtwoord".to_string(),
                    "code" => "Code uit je authenticator-app".to_string(),
                    o => o.to_string(),
                };
                let mut c = lock(&self.ctx);
                let old: HashMap<String, String> = c.login.fields.iter().map(|f| (f.0.clone(), f.3.clone())).collect();
                c.login.flow = flow;
                c.login.fields = fields
                    .iter()
                    .filter(|f| f.kind != "boolean")
                    .map(|f| (f.name.clone(), label(&f.name), f.name == "password", if step == "init" { old.get(&f.name).cloned().unwrap_or_default() } else { String::new() }))
                    .collect();
                drop(c);
                self.set_login(1, &error, false);
            }
            Ok(auth::Step::Done(creds)) => {
                self.store.update(|s| {
                    // andere server: eigen indeling, tegels en koppeling horen bij de oude
                    if !s.last_url.is_empty() && s.last_url != creds.url {
                        s.home.clear();
                        s.favorites.clear();
                        s.favorites_set = false;
                        s.tiles = vec![String::new(); 5];
                        s.mobile_app = None;
                    }
                    s.last_url = creds.url.clone();
                    s.creds = Some(creds);
                });
                lock(&self.ctx).login = Login::default();
                self.set_login(0, "", false);
                self.conn.reconnect();
                dirty();
            }
            Err(e) => {
                let step = if lock(&self.ctx).login.flow.is_empty() { 0 } else { 1 };
                self.set_login(step, &e, false);
            }
        }
    }

    fn login_next(&self, ui: &AppWindow) {
        let a = ui.global::<App>();
        let step = a.get_login_step();
        let me = self.clone();
        if step == 0 && a.get_url().trim().eq_ignore_ascii_case("demo") {
            self.apply_step(Ok(auth::Step::Done(auth::Creds { url: demo::URL.into(), access: "demo".into(), refresh: String::new(), expires: 0 })));
            return;
        }
        if step == 0 {
            let url = auth::normalize(&a.get_url());
            if url.len() < 10 {
                a.set_login_error("Vul het adres van je Home Assistant in".into());
                return;
            }
            a.set_busy(true);
            a.set_login_error("".into());
            lock(&self.ctx).login.url = url.clone();
            std::thread::spawn(move || {
                let r = auth::probe(&url).and_then(|_| auth::start(&url));
                me.apply_step(r);
            });
        } else {
            let (url, flow, data) = {
                let c = lock(&self.ctx);
                let mut d = serde_json::Map::new();
                for (n, _, _, v) in &c.login.fields {
                    d.insert(n.clone(), json!(v));
                }
                (c.login.url.clone(), c.login.flow.clone(), Value::Object(d))
            };
            a.set_busy(true);
            std::thread::spawn(move || {
                let r = auth::submit(&url, &flow, data);
                me.apply_step(r);
            });
        }
    }

    fn login_token(&self, ui: &AppWindow) {
        let a = ui.global::<App>();
        if a.get_login_step() != 2 {
            if lock(&self.ctx).login.url.is_empty() {
                lock(&self.ctx).login.url = auth::normalize(&a.get_url());
            }
            a.set_login_step(2);
            a.set_login_error("".into());
            return;
        }
        let tok = a.get_token().trim().to_string();
        let url = {
            let mut c = lock(&self.ctx);
            if c.login.url.is_empty() {
                c.login.url = auth::normalize(&a.get_url());
            }
            c.login.url.clone()
        };
        a.set_busy(true);
        let me = self.clone();
        std::thread::spawn(move || {
            let r = auth::agent().get(&format!("{url}/api/")).set("Authorization", &format!("Bearer {tok}")).call();
            match r {
                Ok(_) => me.apply_step(Ok(auth::Step::Done(auth::Creds { url, access: tok, refresh: String::new(), expires: 0 }))),
                Err(ureq::Error::Status(401, _)) => me.set_login(2, "Token geweigerd", false),
                Err(e) => me.set_login(2, &e.to_string(), false),
            }
        });
    }

    fn logout(&self) {
        let st = self.store.clone();
        if let Some(c) = st.get().creds {
            std::thread::spawn(move || auth::revoke(&c));
        }
        self.store.update(|s| {
            if let Some(c) = s.creds.take() {
                s.last_url = c.url;
            }
        });
        platform::set_push(false);
        self.conn.disconnect();
        {
            let mut h = hlock(&self.home);
            *h = ha::Home::default();
        }
        if let Some(ui) = self.ui.upgrade() {
            let a = ui.global::<App>();
            a.set_tab(0);
            a.set_login_step(0);
            a.set_detail_open(false);
            a.set_area_open(false);
        }
        dirty();
    }

    // ───────────── pagina's ─────────────

    fn open_page(&self, key: &str) {
        if key == "web" {
            if let Some(c) = self.store.get().creds {
                platform::open_url(&c.url);
            }
            return;
        }
        lock(&self.ctx).page = key.to_string();
        if let Some(ui) = self.ui.upgrade() {
            let a = ui.global::<App>();
            a.set_list_filter(0);
            a.set_page(key.into());
            a.set_tab(7);
        }
        match key {
            "logbook" => self.load_logbook(),
            "todo" => self.load_todo(),
            _ => {}
        }
        dirty();
    }

    fn load_logbook(&self) {
        lock(&self.ctx).log_state = "Laden…".into();
        let me = self.clone();
        let start = chrono::Utc::now() - chrono::Duration::hours(36);
        self.conn.send(json!({ "type": "logbook/get_events", "start_time": start.to_rfc3339() }), move |r| {
            let mut c = lock(&me.ctx);
            match r {
                Ok(v) => {
                    let h = hlock(&me.home);
                    let mut rows = vec![];
                    let mut last_day = String::new();
                    let evs = v.as_array().cloned().unwrap_or_default();
                    for ev in evs.iter().rev().take(300) {
                        let id = ev["entity_id"].as_str().unwrap_or("");
                        if id.starts_with("sensor.") || id.starts_with("update.") {
                            continue;
                        }
                        let Some(mut row) = view::log_row(&h, ev) else { continue };
                        let t = ev["when"].as_f64().unwrap_or(0.0);
                        let day = fmt::when(t).split(' ').next().unwrap_or("").to_string();
                        let day = match day.as_str() {
                            "vandaag" => "Vandaag".to_string(),
                            "gisteren" => "Gisteren".to_string(),
                            _ => fmt::when(t).rsplit_once(' ').map(|x| x.0.to_string()).unwrap_or_default(),
                        };
                        if day != last_day {
                            row.head = ss(&day);
                            last_day = day;
                        }
                        rows.push(row);
                    }
                    c.log_state = if rows.is_empty() { "Nog niets gebeurd".into() } else { String::new() };
                    c.log = rows;
                }
                Err(e) => c.log_state = e,
            }
            drop(c);
            dirty();
        });
    }

    fn load_todo(&self) {
        let (lists, idx) = {
            let h = hlock(&self.home);
            let l: Vec<String> = h.entities.values().filter(|e| e.domain() == "todo").map(|e| e.id.clone()).collect();
            (l, lock(&self.ctx).todo_idx)
        };
        let Some(id) = lists.get(idx.min(lists.len().saturating_sub(1))).cloned() else { return };
        let me = self.clone();
        self.conn.send(json!({ "type": "todo/item/list", "entity_id": id }), move |r| {
            if let Ok(v) = r {
                let items: Vec<TodoItem> = v["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|i| TodoItem {
                        uid: ss(i["uid"].as_str().unwrap_or("")),
                        text: ss(i["summary"].as_str().unwrap_or("")),
                        done: i["status"] == "completed",
                        due: ss(i["due"].as_str().unwrap_or("")),
                    })
                    .collect();
                let mut items = items;
                items.sort_by_key(|i| i.done);
                lock(&me.ctx).todo = items;
                dirty();
            }
        });
    }

    fn todo_entity(&self) -> Option<String> {
        let c = lock(&self.ctx);
        c.todo_lists.get(c.todo_idx).cloned()
    }

    fn subscribe_notices(&self) {
        let me = self.clone();
        let _ = self.conn.subscribe(json!({ "type": "persistent_notification/subscribe" }), move |ev| {
            let mut c = lock(&me.ctx);
            let kind = ev["type"].as_str().unwrap_or("");
            if kind == "current" {
                c.notices.clear();
            }
            for (id, n) in ev["notifications"].as_object().into_iter().flatten() {
                if kind == "removed" {
                    c.notices.retain(|x| &x.0 != id);
                } else {
                    c.notices.retain(|x| &x.0 != id);
                    c.notices.push((
                        id.clone(),
                        n["title"].as_str().unwrap_or("Melding").to_string(),
                        n["message"].as_str().unwrap_or("").to_string(),
                        n["created_at"].as_str().and_then(fmt::parse_iso).unwrap_or(0.0),
                    ));
                }
            }
            c.notices.sort_by(|a, b| b.3.partial_cmp(&a.3).unwrap_or(std::cmp::Ordering::Equal));
            drop(c);
            dirty();
        });
    }

    fn ask(&self, text: String) {
        let text = text.trim().to_string();
        if text.is_empty() {
            return;
        }
        let conv = {
            let mut c = lock(&self.ctx);
            c.chat.push(Msg { me: true, text: ss(&text) });
            c.conv_id.clone()
        };
        if let Some(ui) = self.ui.upgrade() {
            let a = ui.global::<App>();
            a.set_ask("".into());
            a.set_thinking(true);
        }
        dirty();
        let me = self.clone();
        let mut msg = json!({ "type": "conversation/process", "text": text, "language": "nl" });
        if let Some(c) = conv {
            msg["conversation_id"] = json!(c);
        }
        self.conn.send(msg, move |r| {
            let answer = match r {
                Ok(v) => {
                    lock(&me.ctx).conv_id = v["conversation_id"].as_str().map(str::to_string);
                    v["response"]["speech"]["plain"]["speech"].as_str().unwrap_or("Klaar").to_string()
                }
                Err(e) => format!("Dat lukte niet: {e}"),
            };
            lock(&me.ctx).chat.push(Msg { me: false, text: ss(answer) });
            let w = me.ui.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = w.upgrade() {
                    ui.global::<App>().set_thinking(false);
                }
            });
            dirty();
        });
    }

    fn pick(&self, ui: &AppWindow, id: &str) {
        let a = ui.global::<App>();
        let mode = a.get_pick_mode();
        if mode == 0 {
            self.store.update(|s| {
                s.recent_search.retain(|x| x != id);
                s.recent_search.insert(0, id.to_string());
                s.recent_search.truncate(10);
            });
            self.open(id);
            return;
        }
        if mode == 1 || mode >= 100 {
            let name = self.store.update(|s| {
                let idx = if mode >= 100 { (mode - 100) as usize } else { s.home.iter().position(|b| b.kind == 3).unwrap_or(usize::MAX) };
                match s.home.get_mut(idx) {
                    Some(b) => {
                        if !b.entities.iter().any(|f| f == id) {
                            b.entities.push(id.to_string());
                        }
                        b.title.clone()
                    }
                    None => {
                        s.home.push(store::Block { kind: 3, title: "Favorieten".into(), entities: vec![id.to_string()], ..Default::default() });
                        "Favorieten".into()
                    }
                }
            });
            a.set_pick_mode(0);
            a.set_tab(0);
            self.toast(format!("Toegevoegd aan {name}"));
        } else {
            let slot = (mode - 2) as usize;
            self.store.update(|s| {
                while s.tiles.len() <= slot {
                    s.tiles.push(String::new());
                }
                s.tiles[slot] = id.to_string();
            });
            platform::refresh_tiles();
            a.set_pick_mode(0);
            a.set_tab(7);
            self.toast(format!("Tegel {} ingesteld", slot + 1));
        }
        a.set_search("".into());
        dirty();
    }

    fn check_update(&self, manual: bool) {
        static BUSY: AtomicBool = AtomicBool::new(false);
        if BUSY.swap(true, Ordering::SeqCst) {
            return;
        }
        let me = self.clone();
        std::thread::spawn(move || {
            let set = |s: &str| {
                let w = me.ui.clone();
                let s = s.to_string();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = w.upgrade() {
                        ui.global::<App>().set_update_state(s.into());
                    }
                });
            };
            let current = platform::version_code();
            set("Controleren…");
            let res = update::latest(&auth::agent());
            me.store.update(|s| s.update_checked = auth::now());
            match res {
                Ok(Some(r)) if current > 0 && r.code > current => {
                    set(&format!("{} downloaden…", r.name));
                    let dir = STORE_DIR.get().cloned().unwrap_or_default();
                    let apk = dir.join("update.apk");
                    match update::download(&r.url, &apk) {
                        Ok(()) => {
                            set(&format!("{} klaar", r.name));
                            me.toast(format!("Versie {} installeren", r.name));
                            platform::install_apk(&apk.to_string_lossy());
                        }
                        Err(_) => {
                            set("Download mislukt");
                            if manual {
                                me.toast("Update downloaden mislukt");
                            }
                        }
                    }
                }
                Ok(_) => {
                    set("Nieuwste versie");
                    if manual {
                        me.toast("Je hebt de nieuwste versie");
                    }
                }
                Err(_) => {
                    set("Niet bereikbaar");
                    if manual {
                        me.toast("Kan niet controleren op updates");
                    }
                }
            }
            BUSY.store(false, Ordering::SeqCst);
        });
    }

    fn set_mobile(&self, on: bool, push: bool) {
        let me = self.clone();
        std::thread::spawn(move || {
            if on {
                let v = platform::version_code();
                match mobile::register(&me.store, &format!("1.0.{v}")) {
                    Ok(name) => {
                        me.store.update(|s| {
                            if let Some(m) = s.mobile_app.as_mut() {
                                m.push = push;
                            }
                        });
                        let _ = mobile::update_sensors(&me.store);
                        if push {
                            platform::request_notifications();
                        }
                        platform::set_push(push);
                        let svc = name.to_lowercase().replace(|c: char| !c.is_ascii_alphanumeric(), "_");
                        me.toast(if push { format!("Gekoppeld: notify.mobile_app_{svc}") } else { format!("Gekoppeld als {name}") });
                        let w = me.ui.clone();
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(ui) = w.upgrade() {
                                ui.global::<App>().set_mobile_name(name.into());
                            }
                        });
                    }
                    Err(e) => me.toast(format!("Koppelen mislukt: {e}")),
                }
            } else {
                platform::set_push(false);
                me.store.update(|s| s.mobile_app = None);
                me.toast("Ontkoppeld (verwijder het apparaat eventueel in HA)");
            }
            dirty();
        });
    }
}

fn tile_rows(h: &ha::Home, ids: &[String]) -> Vec<Tile> {
    (0..5)
        .map(|i| {
            let id = ids.get(i).cloned().unwrap_or_default();
            match h.get(&id) {
                Some(e) => view::tile(h, e, None),
                None => Tile { id: ss(&id), name: ss(&id), ..Default::default() },
            }
        })
        .collect()
}

static STORE_DIR: OnceLock<PathBuf> = OnceLock::new();

const COLORS: [(Option<f64>, Option<[f64; 2]>); 7] = [
    (Some(2700.0), None),
    (Some(5000.0), None),
    (None, Some([0.0, 100.0])),
    (None, Some([30.0, 100.0])),
    (None, Some([120.0, 100.0])),
    (None, Some([220.0, 100.0])),
    (None, Some([285.0, 90.0])),
];

pub fn run(dir: PathBuf) {
    let _ = std::fs::create_dir_all(&dir);
    let _ = STORE_DIR.set(dir.clone());
    let store = Store::open(&dir);
    let _ = STORE.set(store.clone());
    let home: Shared = Arc::new(Mutex::new(ha::Home::default()));
    let conn = ha::start(home.clone(), store.clone(), Arc::new(dirty));
    let _ = CONN.set(conn.clone());

    let ui = AppWindow::new().expect("ui");
    WINDOW.with(|w| *w.borrow_mut() = Some(ui.as_weak()));
    let settings = store.get();
    ui.global::<T>().set_mode(settings.theme);
    let app = App2 { ui: ui.as_weak(), ctx: Arc::new(Mutex::new(Ctx::default())), home: home.clone(), store: store.clone(), conn: conn.clone() };
    let a = ui.global::<App>();
    a.set_suggestions(ModelRc::new(VecModel::from(vec![
        ss("Welke lampen staan aan?"),
        ss("Zet alle lampen uit"),
        ss("Hoe warm is het in de slaapkamer?"),
        ss("Wat is het weer?"),
    ])));
    a.set_auto_update(settings.auto_update);
    a.set_haptics(settings.haptics);
    a.set_show_hidden(settings.show_hidden);
    if let Some(m) = &settings.mobile_app {
        a.set_mobile(true);
        a.set_push(m.push);
    }
    let code = platform::version_code();
    a.set_version(if code > 0 { format!("1.0.{code}").into() } else { "ontwikkelversie".into() });

    macro_rules! on {
        ($me:ident, $name:ident, || $body:expr) => {{
            let $me = app.clone();
            a.$name(move || {
                #[allow(unused_variables)]
                let $me = &$me;
                $body
            });
        }};
        ($me:ident, $name:ident, |$($arg:ident),*| $body:expr) => {{
            let $me = app.clone();
            a.$name(move |$($arg),*| {
                #[allow(unused_variables)]
                let $me = &$me;
                $body
            });
        }};
    }

    on!(me, on_tap, |id| me.tap(&id));
    on!(me, on_open, |id| me.open(&id));
    on!(me, on_open_area, |id| {
        lock(&me.ctx).area = Some(id.to_string());
        me.haptic(0);
        if let Some(ui) = me.ui.upgrade() {
            me.render(&ui);
            ui.global::<App>().set_area_open(true);
        }
    });
    on!(me, on_area_all, |on| {
        let Some(area) = lock(&me.ctx).area.clone() else { return };
        let ids = view::area_lights(&hlock(&me.home), &area);
        if ids.is_empty() {
            return;
        }
        me.service("light", if on { "turn_on" } else { "turn_off" }, json!({ "entity_id": ids }));
        for id in &ids {
            me.optimistic(id, |e| e.state = if on { "on".into() } else { "off".into() });
        }
        me.haptic(if on { 1 } else { 2 });
    });
    on!(me, on_all_off, || {
        let ids: Vec<String> = view::lights_on(&hlock(&me.home)).iter().map(|e| e.id.clone()).collect();
        if ids.is_empty() {
            return;
        }
        me.service("light", "turn_off", json!({ "entity_id": ids }));
        for id in &ids {
            me.optimistic(id, |e| e.state = "off".into());
        }
        me.haptic(2);
        me.toast(if ids.len() == 1 { "1 lamp uitgezet".to_string() } else { format!("{} lampen uitgezet", ids.len()) });
    });
    on!(me, on_toggle_fav, |id| {
        let id = id.to_string();
        let added = me.store.update(|s| {
            let inside = s.home.iter().any(|b| b.kind == 3 && b.entities.contains(&id));
            if inside {
                for b in s.home.iter_mut().filter(|b| b.kind == 3) {
                    b.entities.retain(|e| *e != id);
                }
                false
            } else {
                match s.home.iter_mut().find(|b| b.kind == 3) {
                    Some(b) => b.entities.push(id.clone()),
                    None => s.home.push(store::Block { kind: 3, title: "Favorieten".into(), entities: vec![id.clone()], ..Default::default() }),
                }
                true
            }
        });
        me.haptic(0);
        me.toast(if added { "Op je startscherm gezet" } else { "Van je startscherm gehaald" });
        dirty();
    });
    on!(me, on_block_move, |i, dir| {
        me.store.update(|s| {
            let i = i as usize;
            let j = i as i32 + dir;
            if i < s.home.len() && j >= 0 && (j as usize) < s.home.len() {
                s.home.swap(i, j as usize);
            }
        });
        me.haptic(0);
        dirty();
    });
    on!(me, on_block_hide, |i| {
        me.store.update(|s| {
            if let Some(b) = s.home.get_mut(i as usize) {
                b.hidden = !b.hidden;
            }
        });
        dirty();
    });
    on!(me, on_block_style, |i, st| {
        me.store.update(|s| {
            if let Some(b) = s.home.get_mut(i as usize) {
                b.style = st;
            }
        });
        dirty();
    });
    on!(me, on_block_remove, |i| {
        let gone = me.store.update(|s| if (i as usize) < s.home.len() { Some(s.home.remove(i as usize).title) } else { None });
        if let Some(t) = gone {
            me.toast(format!("{t} verwijderd"));
        }
        dirty();
    });
    on!(me, on_block_add, |kind| {
        me.store.update(|s| {
            let mut b = store::Block::new(kind);
            if kind == 3 {
                b.title = format!("Groep {}", s.home.iter().filter(|b| b.kind == 3).count() + 1);
            }
            s.home.push(b);
        });
        me.haptic(0);
        dirty();
    });
    on!(me, on_block_rename, |i, t| {
        me.store.update(|s| {
            if let Some(b) = s.home.get_mut(i as usize) {
                b.title = t.to_string();
            }
        });
    });
    on!(me, on_tile_move, |i, id, dir| {
        me.store.update(|s| {
            if let Some(b) = s.home.get_mut(i as usize) {
                if let Some(p) = b.entities.iter().position(|e| e == id.as_str()) {
                    let q = (p as i32 + dir).clamp(0, b.entities.len() as i32 - 1) as usize;
                    b.entities.swap(p, q);
                }
            }
        });
        me.haptic(0);
        dirty();
    });
    on!(me, on_tile_remove, |i, id| {
        me.store.update(|s| {
            if let Some(b) = s.home.get_mut(i as usize) {
                b.entities.retain(|e| e != id.as_str());
            }
        });
        me.haptic(0);
        dirty();
    });
    on!(me, on_refresh, || me.conn.reconnect());
    on!(me, on_reconnect, || me.conn.reconnect());

    on!(me, on_set_bri, |id, v, fin| {
        let id = id.to_string();
        let b = (v * 255.0).round().clamp(0.0, 255.0);
        me.optimistic(&id, |e| {
            if b <= 0.0 {
                e.state = "off".into();
            } else {
                e.state = "on".into();
                e.attrs.insert("brightness".into(), json!(b));
            }
        });
        let now = Instant::now();
        let due = {
            let mut c = lock(&me.ctx);
            let last = c.last_send.get(&id).copied();
            let ok = fin || last.map_or(true, |t| now.duration_since(t) > Duration::from_millis(300));
            if ok {
                c.last_send.insert(id.clone(), now);
            }
            ok
        };
        if due {
            if b <= 0.0 {
                me.service("light", "turn_off", json!({ "entity_id": id }));
            } else {
                me.service("light", "turn_on", json!({ "entity_id": id, "brightness": b }));
            }
        }
    });
    on!(me, on_set_ct, |id, v| {
        let e = hlock(&me.home).get(&id).cloned();
        let (lo, hi) = e.map(|e| (e.num("min_color_temp_kelvin").unwrap_or(2000.0), e.num("max_color_temp_kelvin").unwrap_or(6500.0))).unwrap_or((2000.0, 6500.0));
        let k = (lo + v as f64 * (hi - lo)).round();
        me.service("light", "turn_on", json!({ "entity_id": id.as_str(), "color_temp_kelvin": k }));
        me.haptic(0);
    });
    on!(me, on_set_hue, |id, v| {
        me.service("light", "turn_on", json!({ "entity_id": id.as_str(), "hs_color": [(v * 360.0).round(), 100] }));
        me.haptic(0);
    });
    on!(me, on_set_color, |id, i| {
        let e = hlock(&me.home).get(&id).cloned();
        let modes: Vec<String> = e.as_ref().and_then(|e| e.attr("supported_color_modes").as_array().cloned()).unwrap_or_default().iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
        let (k, hs) = COLORS[(i.max(0) as usize).min(COLORS.len() - 1)];
        let mut data = json!({ "entity_id": id.as_str() });
        if let (Some(k), true) = (k, modes.iter().any(|m| m == "color_temp")) {
            data["color_temp_kelvin"] = json!(k);
        } else if let Some(hs) = hs {
            data["hs_color"] = json!(hs);
        } else {
            data["hs_color"] = json!([35, if i == 0 { 60 } else { 10 }]);
        }
        me.service("light", "turn_on", data);
        me.haptic(0);
    });
    on!(me, on_set_target, |id, t| {
        let e = hlock(&me.home).get(&id).cloned();
        let (lo, hi) = e.as_ref().map(|e| (e.num("min_temp").unwrap_or(7.0), e.num("max_temp").unwrap_or(35.0))).unwrap_or((7.0, 35.0));
        let t = ((t as f64) * 10.0).round() / 10.0;
        let t = t.clamp(lo, hi);
        me.optimistic(&id, |e| {
            e.attrs.insert("temperature".into(), json!(t));
        });
        me.haptic(0);
        // even wachten zodat snel tikken één aanroep wordt
        let me2 = me.clone();
        let id = id.to_string();
        let stamp = Instant::now();
        lock(&me.ctx).last_send.insert(format!("t:{id}"), stamp);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(600));
            if lock(&me2.ctx).last_send.get(&format!("t:{id}")) == Some(&stamp) {
                me2.service("climate", "set_temperature", json!({ "entity_id": id, "temperature": t }));
            }
        });
    });
    on!(me, on_set_pos, |id, v| {
        me.service("cover", "set_cover_position", json!({ "entity_id": id.as_str(), "position": (v * 100.0).round() }));
        me.haptic(0);
    });
    on!(me, on_cover, |id, s| {
        me.service("cover", &s, json!({ "entity_id": id.as_str() }));
        me.haptic(0);
    });
    on!(me, on_control, |id, key, val| me.control(&id, &key, &val));

    on!(me, on_media, |id, act| {
        let e = hlock(&me.home).get(&id).cloned();
        let t = json!({ "entity_id": id.as_str() });
        me.haptic(0);
        match act.as_str() {
            "play_pause" => {
                let playing = e.as_ref().map_or(false, |e| e.state == "playing");
                me.optimistic(&id, |e| e.state = if playing { "paused".into() } else { "playing".into() });
                me.service("media_player", "media_play_pause", t);
            }
            "next" => me.service("media_player", "media_next_track", t),
            "previous" => me.service("media_player", "media_previous_track", t),
            "mute" => {
                let m = e.as_ref().and_then(|e| e.attr("is_volume_muted").as_bool()).unwrap_or(false);
                me.service("media_player", "volume_mute", json!({ "entity_id": id.as_str(), "is_volume_muted": !m }));
            }
            "power" => {
                let on = e.as_ref().map_or(false, fmt::is_on);
                me.service("media_player", if on { "turn_off" } else { "turn_on" }, t);
            }
            "shuffle" => {
                let s = e.as_ref().and_then(|e| e.attr("shuffle").as_bool()).unwrap_or(false);
                me.service("media_player", "shuffle_set", json!({ "entity_id": id.as_str(), "shuffle": !s }));
            }
            "repeat" => {
                let r = e.as_ref().and_then(|e| e.str_attr("repeat").map(str::to_string)).unwrap_or_default();
                let next = match r.as_str() {
                    "off" | "" => "all",
                    "all" => "one",
                    _ => "off",
                };
                me.service("media_player", "repeat_set", json!({ "entity_id": id.as_str(), "repeat": next }));
            }
            _ => {}
        }
    });
    on!(me, on_media_vol, |id, v| {
        me.optimistic(&id, |e| {
            e.attrs.insert("volume_level".into(), json!(v));
        });
        me.service("media_player", "volume_set", json!({ "entity_id": id.as_str(), "volume_level": (v * 100.0).round() / 100.0 }));
    });
    on!(me, on_media_source, |id, i| {
        let src = hlock(&me.home).get(&id).and_then(|e| e.attr("source_list").get(i as usize).and_then(|s| s.as_str()).map(str::to_string));
        if let Some(s) = src {
            me.service("media_player", "select_source", json!({ "entity_id": id.as_str(), "source": s }));
            me.toast(format!("Afspelen op {s}"));
        }
    });
    on!(me, on_pick_player, |i| {
        let id = view::media_players(&hlock(&me.home)).get(i as usize).map(|e| e.id.clone()).unwrap_or_default();
        me.store.update(|s| s.media_player = id);
        dirty();
    });

    on!(me, on_query_changed, || dirty());
    {
        let me = app.clone();
        a.on_pick(move |id| {
            if let Some(ui) = me.ui.upgrade() {
                me.pick(&ui, &id);
            }
        });
    }
    on!(me, on_start_pick, |mode| {
        if let Some(ui) = me.ui.upgrade() {
            let a = ui.global::<App>();
            a.set_pick_mode(mode);
            let title = if mode == 1 {
                "Kies een favoriet".to_string()
            } else if mode >= 100 {
                let t = me.store.get().home.get((mode - 100) as usize).map(|b| b.title.clone()).unwrap_or_default();
                format!("Toevoegen aan {t}")
            } else {
                format!("Kies iets voor tegel {}", mode - 1)
            };
            a.set_pick_title(title.into());
            a.set_search("".into());
            a.set_tab(6);
        }
        dirty();
    });

    on!(me, on_open_page, |key| me.open_page(&key));
    on!(me, on_list_filter_changed, || dirty());
    on!(me, on_todo_check, |uid, done| {
        if let Some(e) = me.todo_entity() {
            me.service("todo", "update_item", json!({ "entity_id": e, "item": uid.as_str(), "status": if done { "completed" } else { "needs_action" } }));
            {
                let mut c = lock(&me.ctx);
                if let Some(it) = c.todo.iter_mut().find(|i| i.uid == uid) {
                    it.done = done;
                }
            }
            me.haptic(if done { 1 } else { 0 });
            dirty();
            let me2 = me.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(500));
                me2.load_todo();
            });
        }
    });
    on!(me, on_todo_add, |text| {
        if let Some(e) = me.todo_entity() {
            me.service("todo", "add_item", json!({ "entity_id": e, "item": text.as_str() }));
            let me2 = me.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(500));
                me2.load_todo();
            });
        }
    });
    on!(me, on_todo_pick, |i| {
        lock(&me.ctx).todo_idx = i.max(0) as usize;
        lock(&me.ctx).todo.clear();
        me.load_todo();
        dirty();
    });
    on!(me, on_todo_clear, || {
        if let Some(e) = me.todo_entity() {
            me.service("todo", "remove_completed_items", json!({ "entity_id": e }));
            let me2 = me.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(500));
                me2.load_todo();
            });
        }
    });
    on!(me, on_dismiss_notice, |id| {
        me.service("persistent_notification", "dismiss", json!({ "notification_id": id.as_str() }));
    });

    {
        let me = app.clone();
        a.on_send_ask(move || {
            let t = me.ui.upgrade().map(|u| u.global::<App>().get_ask().to_string()).unwrap_or_default();
            me.ask(t);
        });
    }
    on!(me, on_suggestion, |s| me.ask(s.to_string()));

    {
        let me = app.clone();
        a.on_login_next(move || {
            if let Some(ui) = me.ui.upgrade() {
                me.login_next(&ui);
            }
        });
    }
    {
        let me = app.clone();
        a.on_login_token(move || {
            if let Some(ui) = me.ui.upgrade() {
                me.login_token(&ui);
            }
        });
    }
    on!(me, on_login_field, |i, v| {
        if let Some(f) = lock(&me.ctx).login.fields.get_mut(i as usize) {
            f.3 = v.to_string();
        }
    });
    on!(me, on_login_back, || {
        lock(&me.ctx).login = Login::default();
        me.set_login(0, "", false);
    });
    on!(me, on_logout, || me.logout());

    on!(me, on_theme_changed, |i| {
        me.store.update(|s| s.theme = i);
        if let Some(ui) = me.ui.upgrade() {
            ui.global::<T>().set_mode(i);
            platform::set_dark(ui.global::<T>().get_dark());
        }
    });
    on!(me, on_setting, |key, v| {
        match key.as_str() {
            "haptics" => me.store.update(|s| s.haptics = v),
            "hidden" => me.store.update(|s| s.show_hidden = v),
            "update" => {
                me.store.update(|s| s.auto_update = v);
                if v {
                    me.check_update(false);
                }
            }
            "mobile" => me.set_mobile(v, v),
            "push" => {
                if me.store.get().mobile_app.is_none() {
                    me.set_mobile(true, v);
                } else {
                    me.store.update(|s| {
                        if let Some(m) = s.mobile_app.as_mut() {
                            m.push = v;
                        }
                    });
                    if v {
                        platform::request_notifications();
                    }
                    platform::set_push(v);
                }
            }
            _ => {}
        }
        dirty();
    });
    on!(me, on_check_update, || me.check_update(true));
    a.on_back(back);
    on!(me, on_add_tile, |i| platform::add_tile(i));
    on!(me, on_clear_tile, |i| {
        me.store.update(|s| {
            if let Some(t) = s.tiles.get_mut(i as usize) {
                t.clear();
            }
        });
        platform::refresh_tiles();
        dirty();
    });
    on!(me, on_pin_widget, || platform::pin_widget());
    on!(me, on_open_url, |u| platform::open_url(&u));
    on!(me, on_copy, |t| {
        platform::copy_text(&t);
        me.toast("Gekopieerd");
    });
    on!(me, on_install_update, |id| {
        me.service("update", "install", json!({ "entity_id": id.as_str() }));
        me.toast("Update wordt geïnstalleerd");
    });

    // render-lus: tekent opnieuw zodra er iets veranderd is
    let timer = slint::Timer::default();
    {
        let me = app.clone();
        let last_tab = Rc::new(RefCell::new((-1, false, false, false)));
        let mut tick = 0u32;
        let mut was_connected = false;
        timer.start(slint::TimerMode::Repeated, Duration::from_millis(100), move || {
            tick = tick.wrapping_add(1);
            let Some(ui) = me.ui.upgrade() else { return };
            let a = ui.global::<App>();
            // schermwissel → opnieuw tekenen
            let now = (a.get_tab(), a.get_detail_open(), a.get_area_open(), a.get_editing());
            let changed = *last_tab.borrow() != now;
            if changed {
                *last_tab.borrow_mut() = now;
                if !now.1 {
                    lock(&me.ctx).detail = None;
                }
                if !now.2 {
                    lock(&me.ctx).area = None;
                }
            }
            // elke seconde voor media-voortgang
            let media_tick = tick % 10 == 0 && (now.0 == 2 || now.1 || a.get_has_media());
            if DIRTY.swap(false, Ordering::SeqCst) || changed || media_tick {
                me.render(&ui);
            }
            // net verbonden: meldingen-abonnement en sensoren
            let connected = hlock(&me.home).status == Status::Connected;
            if connected && !was_connected {
                me.subscribe_notices();
                let st = me.store.clone();
                std::thread::spawn(move || {
                    let _ = mobile::update_sensors(&st);
                });
            }
            was_connected = connected;
            // open-verzoek vanuit widget/melding
            if tick % 5 == 0 {
                let req = platform::take_open_request();
                if !req.is_empty() && hlock(&me.home).loaded {
                    if let Some(id) = req.strip_prefix("entity:") {
                        me.open(id);
                    } else if req == "assist" {
                        a.set_tab(4);
                    }
                }
            }
        });
    }

    // eerste start
    let s = store.get();
    if s.creds.is_some() {
        conn.reconnect();
        if s.mobile_app.as_ref().map_or(false, |m| m.push) {
            platform::set_push(true);
        }
    }
    if s.auto_update && auth::now() - s.update_checked > 6 * 3600 {
        app.check_update(false);
    }
    platform::set_dark(ui.global::<T>().get_dark());
    #[cfg(not(target_os = "android"))]
    if let Ok(t) = std::env::var("HC_TAB") {
        a.set_tab(t.parse().unwrap_or(0));
    }
    ui.run().expect("run");
}

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: slint::android::AndroidApp) {
    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("homecontrol"));
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let dir = app.internal_data_path().unwrap_or_else(|| PathBuf::from("/data/local/tmp/homecontrol"));
    platform::set_android(app.vm_as_ptr() as usize, app.activity_as_ptr() as usize);
    slint::android::init(app).expect("slint android");
    run(dir);
}
