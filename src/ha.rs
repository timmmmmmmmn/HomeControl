//! Websocket-verbinding met Home Assistant en het lokale model van het huis
//! (entiteiten, apparaten, ruimtes, verdiepingen). Eén draad houdt de verbinding open en herstelt hem.

use crate::auth::{self, Creds, RefreshError};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::net::TcpStream;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

#[derive(Clone, Debug, Default)]
pub struct Entity {
    pub id: String,
    pub state: String,
    pub attrs: Map<String, Value>,
    pub lc: f64,
    pub lu: f64,
}

impl Entity {
    pub fn domain(&self) -> &str {
        self.id.split('.').next().unwrap_or("")
    }
    pub fn attr(&self, k: &str) -> &Value {
        self.attrs.get(k).unwrap_or(&Value::Null)
    }
    pub fn str_attr(&self, k: &str) -> Option<&str> {
        self.attrs.get(k).and_then(|v| v.as_str())
    }
    pub fn num(&self, k: &str) -> Option<f64> {
        self.attrs.get(k).and_then(|v| v.as_f64())
    }
    pub fn features(&self) -> u64 {
        self.attrs.get("supported_features").and_then(|v| v.as_u64()).unwrap_or(0)
    }
    pub fn unavailable(&self) -> bool {
        self.state == "unavailable" || self.state == "unknown" && matches!(self.domain(), "light" | "switch" | "media_player" | "climate" | "fan" | "cover")
    }
    pub fn friendly(&self) -> String {
        self.str_attr("friendly_name").map(str::to_string).unwrap_or_else(|| self.id.split('.').nth(1).unwrap_or("").replace('_', " "))
    }
}

/// Uit de entiteitenregistratie (compacte vorm van list_for_display).
#[derive(Clone, Debug, Default)]
pub struct Reg {
    pub area: Option<String>,
    pub device: Option<String>,
    pub icon: Option<String>,
    pub name: Option<String>,
    pub hidden: bool,
    pub category: bool,
    pub precision: Option<i64>,
    pub platform: String,
}

#[derive(Clone, Debug, Default)]
pub struct Device {
    pub area: Option<String>,
    pub name: String,
}

#[derive(Clone, Debug, Default)]
pub struct Area {
    pub id: String,
    pub name: String,
    pub floor: Option<String>,
    pub icon: Option<String>,
    pub temp: Option<String>,
    pub humidity: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Floor {
    pub id: String,
    pub name: String,
    pub level: i64,
    pub icon: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Status {
    #[default]
    Idle,
    Connecting,
    Connected,
    Offline,
    AuthFailed,
}

#[derive(Default)]
pub struct Home {
    pub entities: BTreeMap<String, Entity>,
    pub reg: HashMap<String, Reg>,
    pub devices: HashMap<String, Device>,
    pub areas: Vec<Area>,
    pub floors: Vec<Floor>,
    pub config: Value,
    pub user: String,
    pub user_id: String,
    pub admin: bool,
    pub status: Status,
    pub error: String,
    pub loaded: bool,
    /// verhoogd bij elke wijziging, zodat de UI weet dat er opnieuw getekend moet worden
    pub rev: u64,
    pub services: Value,
}

impl Home {
    pub fn get(&self, id: &str) -> Option<&Entity> {
        self.entities.get(id)
    }

    /// Ruimte van een entiteit: eigen ruimte, anders die van het apparaat.
    pub fn area_of(&self, id: &str) -> Option<&str> {
        let r = self.reg.get(id)?;
        if let Some(a) = &r.area {
            return Some(a);
        }
        let d = r.device.as_ref()?;
        self.devices.get(d)?.area.as_deref()
    }

    pub fn area(&self, id: &str) -> Option<&Area> {
        self.areas.iter().find(|a| a.id == id)
    }

    /// Normale (niet verborgen, geen config/diagnose) entiteit?
    pub fn visible(&self, id: &str) -> bool {
        match self.reg.get(id) {
            Some(r) => !r.hidden && !r.category,
            None => true,
        }
    }

    /// Naam zoals HA hem toont, zonder ruimtenaam of apparaatnaam ervoor als `strip` gezet is.
    pub fn name(&self, e: &Entity, strip: Option<&str>) -> String {
        let mut n = e.friendly();
        if let Some(r) = self.reg.get(&e.id) {
            if let Some(own) = &r.name {
                n = own.clone();
            }
        }
        if let Some(p) = strip {
            if let Some(rest) = strip_prefix_ci(&n, p) {
                n = rest;
            }
        }
        n
    }

    pub fn location_name(&self) -> String {
        self.config["location_name"].as_str().unwrap_or("Thuis").to_string()
    }
}

fn strip_prefix_ci(s: &str, p: &str) -> Option<String> {
    if p.is_empty() || s.len() <= p.len() + 1 {
        return None;
    }
    let (head, tail) = s.split_at(s.char_indices().nth(p.chars().count()).map(|(i, _)| i)?);
    if head.to_lowercase() == p.to_lowercase() && tail.starts_with(' ') {
        let t = tail.trim_start();
        let mut c = t.chars();
        return c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str());
    }
    None
}

pub type Shared = Arc<Mutex<Home>>;

pub fn lock(h: &Shared) -> MutexGuard<'_, Home> {
    h.lock().unwrap_or_else(|e| e.into_inner())
}

type Reply = Box<dyn FnOnce(Result<Value, String>) + Send>;
type Listener = Box<dyn FnMut(&Value) + Send>;

enum Cmd {
    Send(Value, Option<Reply>),
    Subscribe(Value, Listener, Option<Sender<u64>>),
    Unsubscribe(u64),
    Reconnect,
    Disconnect,
}

/// Handvat naar de verbindingsdraad. Goedkoop te klonen.
#[derive(Clone)]
pub struct Conn {
    tx: Sender<Cmd>,
}

impl Conn {
    pub fn send(&self, msg: Value, reply: impl FnOnce(Result<Value, String>) + Send + 'static) {
        let _ = self.tx.send(Cmd::Send(msg, Some(Box::new(reply))));
    }

    pub fn fire(&self, msg: Value) {
        let _ = self.tx.send(Cmd::Send(msg, None));
    }

    /// Blokkerend verzoek (alleen vanaf een achtergronddraad gebruiken).
    pub fn request(&self, msg: Value, timeout: Duration) -> Result<Value, String> {
        let (tx, rx) = channel();
        self.send(msg, move |r| {
            let _ = tx.send(r);
        });
        rx.recv_timeout(timeout).map_err(|_| "Geen antwoord van Home Assistant".to_string())?
    }

    pub fn call_service(&self, domain: &str, service: &str, data: Value, target: Value, reply: impl FnOnce(Result<Value, String>) + Send + 'static) {
        let mut m = json!({ "type": "call_service", "domain": domain, "service": service, "service_data": data });
        if !target.is_null() {
            m["target"] = target;
        }
        self.send(m, reply);
    }

    /// Abonnement; geeft (via `id`) het abonnementsnummer terug om op te zeggen.
    pub fn subscribe(&self, msg: Value, f: impl FnMut(&Value) + Send + 'static) -> Receiver<u64> {
        let (tx, rx) = channel();
        let _ = self.tx.send(Cmd::Subscribe(msg, Box::new(f), Some(tx)));
        rx
    }

    pub fn unsubscribe(&self, id: u64) {
        let _ = self.tx.send(Cmd::Unsubscribe(id));
    }

    pub fn reconnect(&self) {
        let _ = self.tx.send(Cmd::Reconnect);
    }

    pub fn disconnect(&self) {
        let _ = self.tx.send(Cmd::Disconnect);
    }
}

/// Toegang tot de opgeslagen inloggegevens, zodat de draad ververste tokens kan bewaren.
pub trait CredStore: Send + 'static {
    fn get(&self) -> Option<Creds>;
    fn set(&self, c: Creds);
}

pub fn start(home: Shared, creds: impl CredStore, changed: Arc<dyn Fn() + Send + Sync>) -> Conn {
    let (tx, rx) = channel();
    std::thread::Builder::new()
        .name("ha-ws".into())
        .spawn(move || run(home, creds, rx, changed))
        .expect("draad");
    Conn { tx }
}

type Ws = WebSocket<MaybeTlsStream<TcpStream>>;

struct Session {
    ws: Ws,
    next: u64,
    pending: HashMap<u64, Reply>,
    subs: HashMap<u64, Listener>,
    entities_sub: u64,
    last_pong: Instant,
    last_ping: Instant,
}

impl Session {
    fn send(&mut self, mut msg: Value) -> Result<u64, String> {
        self.next += 1;
        let id = self.next;
        msg["id"] = json!(id);
        self.ws.send(Message::text(msg.to_string())).map_err(|e| e.to_string())?;
        Ok(id)
    }
}

fn set_status(home: &Shared, changed: &Arc<dyn Fn() + Send + Sync>, s: Status, err: &str) {
    {
        let mut h = lock(home);
        if h.status == s && h.error == err {
            return;
        }
        h.status = s;
        h.error = err.to_string();
        h.rev += 1;
    }
    changed();
}

fn run(home: Shared, creds: impl CredStore, rx: Receiver<Cmd>, changed: Arc<dyn Fn() + Send + Sync>) {
    let mut backoff = 1u64;
    let mut paused = false;
    loop {
        if paused {
            // wachten op Reconnect
            match rx.recv() {
                Ok(Cmd::Reconnect) => paused = false,
                Ok(Cmd::Send(_, Some(r))) => r(Err("Niet verbonden".into())),
                Ok(_) => {}
                Err(_) => return,
            }
            continue;
        }
        let Some(mut c) = creds.get() else {
            set_status(&home, &changed, Status::Idle, "");
            paused = true;
            continue;
        };
        if crate::demo::is_demo(&c.url) {
            if demo_loop(&home, &rx, &changed) {
                return;
            }
            continue;
        }
        set_status(&home, &changed, Status::Connecting, "");
        match auth::fresh(&c) {
            Ok(Some(n)) => {
                creds.set(n.clone());
                c = n;
            }
            Ok(None) => {}
            Err(RefreshError::Revoked) => {
                set_status(&home, &changed, Status::AuthFailed, "Je sessie is verlopen. Log opnieuw in.");
                paused = true;
                continue;
            }
            Err(RefreshError::Network(e)) => {
                set_status(&home, &changed, Status::Offline, &e);
                if wait(&rx, &mut backoff) {
                    return;
                }
                continue;
            }
        }
        match connect(&c) {
            Ok(ws) => {
                backoff = 1;
                let mut s = Session { ws, next: 0, pending: HashMap::new(), subs: HashMap::new(), entities_sub: 0, last_pong: Instant::now(), last_ping: Instant::now() };
                let end = session(&home, &mut s, &rx, &changed);
                for (_, r) in s.pending.drain() {
                    r(Err("Verbinding verbroken".into()));
                }
                let _ = s.ws.close(None);
                match end {
                    End::Quit => return,
                    End::Paused => {
                        set_status(&home, &changed, Status::Idle, "");
                        paused = true;
                    }
                    End::Reconnect => {}
                    End::Lost(e) => {
                        log::warn!("verbinding weg: {e}");
                        set_status(&home, &changed, Status::Offline, &e);
                        if wait(&rx, &mut backoff) {
                            return;
                        }
                    }
                }
            }
            Err(ConnErr::Auth) => {
                // token geweigerd: bij OAuth eenmaal verversen en opnieuw, anders inloggen
                if !c.long_lived() {
                    if let Ok(n) = auth::refresh(&c) {
                        creds.set(n);
                        continue;
                    }
                }
                set_status(&home, &changed, Status::AuthFailed, "Inloggegevens geweigerd. Log opnieuw in.");
                paused = true;
            }
            Err(ConnErr::Other(e)) => {
                set_status(&home, &changed, Status::Offline, &e);
                if wait(&rx, &mut backoff) {
                    return;
                }
            }
        }
    }
}

/// Demohuis: geen server, servicecalls lokaal. true = stoppen.
fn demo_loop(home: &Shared, rx: &Receiver<Cmd>, changed: &Arc<dyn Fn() + Send + Sync>) -> bool {
    {
        let mut h = lock(home);
        if !h.loaded {
            crate::demo::populate(&mut h);
        }
        h.status = Status::Connected;
        h.rev += 1;
    }
    changed();
    loop {
        match rx.recv() {
            Ok(Cmd::Send(m, r)) => {
                let v = crate::demo::handle(&mut lock(home), &m);
                if let Some(r) = r {
                    r(Ok(v));
                }
                changed();
            }
            Ok(Cmd::Subscribe(_, _, back)) => {
                if let Some(b) = back {
                    let _ = b.send(0);
                }
            }
            Ok(Cmd::Reconnect) | Ok(Cmd::Unsubscribe(_)) => {}
            Ok(Cmd::Disconnect) => return false,
            Err(_) => return true,
        }
    }
}

/// Wacht met oplopende pauze; Reconnect breekt het wachten af. true = stoppen.
fn wait(rx: &Receiver<Cmd>, backoff: &mut u64) -> bool {
    let until = Instant::now() + Duration::from_secs(*backoff);
    *backoff = (*backoff * 2).min(30);
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return false;
        }
        match rx.recv_timeout(left) {
            Ok(Cmd::Reconnect) => {
                *backoff = 1;
                return false;
            }
            Ok(Cmd::Send(_, Some(r))) => r(Err("Niet verbonden".into())),
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout) => return false,
            Err(RecvTimeoutError::Disconnected) => return true,
        }
    }
}

enum ConnErr {
    Auth,
    Other(String),
}

fn ws_url(base: &str) -> String {
    let u = if let Some(r) = base.strip_prefix("https://") { format!("wss://{r}") } else if let Some(r) = base.strip_prefix("http://") { format!("ws://{r}") } else { base.to_string() };
    format!("{u}/api/websocket")
}

fn read_json(ws: &mut Ws) -> Result<Value, String> {
    loop {
        match ws.read().map_err(|e| e.to_string())? {
            Message::Text(t) => return serde_json::from_str(t.as_str()).map_err(|e| e.to_string()),
            Message::Close(_) => return Err("gesloten".into()),
            _ => {}
        }
    }
}

fn connect(c: &Creds) -> Result<Ws, ConnErr> {
    let url = ws_url(&c.url);
    let (mut ws, _) = tungstenite::connect(&url).map_err(|e| ConnErr::Other(match e {
        tungstenite::Error::Io(io) => format!("Kan {} niet bereiken ({io})", c.url),
        e => e.to_string(),
    }))?;
    let hello = read_json(&mut ws).map_err(ConnErr::Other)?;
    if hello["type"] != "auth_required" {
        return Err(ConnErr::Other("Onverwachte begroeting".into()));
    }
    ws.send(Message::text(json!({ "type": "auth", "access_token": c.access }).to_string())).map_err(|e| ConnErr::Other(e.to_string()))?;
    let r = read_json(&mut ws).map_err(ConnErr::Other)?;
    match r["type"].as_str() {
        Some("auth_ok") => {}
        Some("auth_invalid") => return Err(ConnErr::Auth),
        _ => return Err(ConnErr::Other(format!("Inloggen mislukt: {r}"))),
    }
    let to = Some(Duration::from_millis(40));
    match ws.get_mut() {
        MaybeTlsStream::Plain(s) => {
            let _ = s.set_read_timeout(to);
            let _ = s.set_nodelay(true);
        }
        MaybeTlsStream::Rustls(s) => {
            let _ = s.sock.set_read_timeout(to);
            let _ = s.sock.set_nodelay(true);
        }
        _ => {}
    }
    Ok(ws)
}

enum End {
    Quit,
    Paused,
    Reconnect,
    Lost(String),
}

const REGISTRY_EVENTS: [&str; 4] = ["entity_registry_updated", "device_registry_updated", "area_registry_updated", "floor_registry_updated"];

fn session(home: &Shared, s: &mut Session, rx: &Receiver<Cmd>, changed: &Arc<dyn Fn() + Send + Sync>) -> End {
    macro_rules! tri {
        ($e:expr) => {
            match $e {
                Ok(v) => v,
                Err(e) => return End::Lost(e.to_string()),
            }
        };
    }
    tri!(s.send(json!({ "type": "supported_features", "features": { "coalesce_messages": 1 } })));
    s.entities_sub = tri!(s.send(json!({ "type": "subscribe_entities" })));
    load_registries(home, s, changed);
    for ev in REGISTRY_EVENTS {
        let id = tri!(s.send(json!({ "type": "subscribe_events", "event_type": ev })));
        s.subs.insert(id, Box::new(|_| {}));
    }
    let reg_ids: Vec<u64> = s.subs.keys().copied().collect();
    set_status(home, changed, Status::Connected, "");

    let mut reload_at: Option<Instant> = None;
    loop {
        // inkomend
        match s.ws.read() {
            Ok(Message::Text(t)) => {
                let v: Value = match serde_json::from_str(t.as_str()) {
                    Ok(v) => v,
                    Err(_) => continue,
                };
                let msgs = match v {
                    Value::Array(a) => a,
                    v => vec![v],
                };
                let mut dirty = false;
                for m in msgs {
                    let id = m["id"].as_u64().unwrap_or(0);
                    match m["type"].as_str() {
                        Some("event") if id == s.entities_sub => {
                            apply_entities(&mut lock(home), &m["event"]);
                            dirty = true;
                        }
                        Some("event") if reg_ids.contains(&id) => {
                            reload_at = Some(Instant::now() + Duration::from_millis(600));
                        }
                        Some("event") => {
                            if let Some(f) = s.subs.get_mut(&id) {
                                f(&m["event"]);
                            }
                        }
                        Some("result") => {
                            if let Some(r) = s.pending.remove(&id) {
                                if m["success"].as_bool() == Some(true) {
                                    r(Ok(m["result"].clone()));
                                } else {
                                    let e = m["error"]["message"].as_str().unwrap_or("Mislukt").to_string();
                                    r(Err(e));
                                }
                            }
                        }
                        Some("pong") => s.last_pong = Instant::now(),
                        _ => {}
                    }
                }
                if dirty {
                    lock(home).rev += 1;
                    changed();
                }
                continue;
            }
            Ok(Message::Close(_)) => return End::Lost("Server sloot de verbinding".into()),
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(e) => return End::Lost(e.to_string()),
        }
        // uitgaand
        loop {
            match rx.try_recv() {
                Ok(Cmd::Send(m, r)) => match s.send(m) {
                    Ok(id) => {
                        if let Some(r) = r {
                            s.pending.insert(id, r);
                        }
                    }
                    Err(e) => {
                        if let Some(r) = r {
                            r(Err(e.clone()));
                        }
                        return End::Lost(e);
                    }
                },
                Ok(Cmd::Subscribe(m, f, back)) => {
                    let id = tri!(s.send(m));
                    s.subs.insert(id, f);
                    if let Some(b) = back {
                        let _ = b.send(id);
                    }
                }
                Ok(Cmd::Unsubscribe(id)) => {
                    if s.subs.remove(&id).is_some() {
                        tri!(s.send(json!({ "type": "unsubscribe_events", "subscription": id })));
                    }
                }
                Ok(Cmd::Reconnect) => return End::Reconnect,
                Ok(Cmd::Disconnect) => return End::Paused,
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => return End::Quit,
            }
        }
        if reload_at.map_or(false, |t| Instant::now() >= t) {
            reload_at = None;
            load_registries(home, s, changed);
        }
        if s.last_ping.elapsed() > Duration::from_secs(25) {
            if s.last_pong + Duration::from_secs(60) < Instant::now() {
                return End::Lost("Geen antwoord meer".into());
            }
            s.last_ping = Instant::now();
            tri!(s.send(json!({ "type": "ping" })));
        }
    }
}

/// Haalt registraties en config op (antwoorden komen binnen via de gewone leeslus).
fn load_registries(home: &Shared, s: &mut Session, changed: &Arc<dyn Fn() + Send + Sync>) {
    let reqs: [(&str, fn(&mut Home, Value)); 7] = [
        ("config/entity_registry/list_for_display", apply_entity_reg),
        ("config/device_registry/list", apply_devices),
        ("config/area_registry/list", apply_areas),
        ("config/floor_registry/list", apply_floors),
        ("get_config", |h, v| h.config = v),
        ("auth/current_user", |h, v| {
            h.user = v["name"].as_str().unwrap_or("").to_string();
            h.user_id = v["id"].as_str().unwrap_or("").to_string();
            h.admin = v["is_admin"].as_bool().unwrap_or(false);
        }),
        ("get_services", |h, v| h.services = v),
    ];
    for (t, f) in reqs {
        let h = home.clone();
        let ch = changed.clone();
        if let Ok(id) = s.send(json!({ "type": t })) {
            s.pending.insert(
                id,
                Box::new(move |r| {
                    if let Ok(v) = r {
                        let mut x = lock(&h);
                        f(&mut x, v);
                        x.rev += 1;
                        drop(x);
                        ch();
                    }
                }),
            );
        }
    }
}

fn apply_entity_reg(h: &mut Home, v: Value) {
    h.reg = v["entities"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let id = e["ei"].as_str()?.to_string();
            Some((
                id,
                Reg {
                    area: e["ai"].as_str().map(str::to_string),
                    device: e["di"].as_str().map(str::to_string),
                    icon: e["ic"].as_str().map(str::to_string),
                    name: e["en"].as_str().map(str::to_string),
                    hidden: e["hb"].as_bool().unwrap_or(false),
                    category: e.get("ec").map_or(false, |c| !c.is_null()),
                    precision: e["dp"].as_i64(),
                    platform: e["pl"].as_str().unwrap_or("").to_string(),
                },
            ))
        })
        .collect();
}

fn apply_devices(h: &mut Home, v: Value) {
    h.devices = v
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| {
            let name = d["name_by_user"].as_str().or(d["name"].as_str()).unwrap_or("").to_string();
            Some((d["id"].as_str()?.to_string(), Device { area: d["area_id"].as_str().map(str::to_string), name }))
        })
        .collect();
}

fn apply_areas(h: &mut Home, v: Value) {
    h.areas = v
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            Some(Area {
                id: a["area_id"].as_str()?.to_string(),
                name: a["name"].as_str().unwrap_or("").to_string(),
                floor: a["floor_id"].as_str().map(str::to_string),
                icon: a["icon"].as_str().map(str::to_string),
                temp: a["temperature_entity_id"].as_str().map(str::to_string),
                humidity: a["humidity_entity_id"].as_str().map(str::to_string),
            })
        })
        .collect();
    h.areas.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
}

fn apply_floors(h: &mut Home, v: Value) {
    h.floors = v
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| {
            Some(Floor {
                id: f["floor_id"].as_str()?.to_string(),
                name: f["name"].as_str().unwrap_or("").to_string(),
                level: f["level"].as_i64().unwrap_or(0),
                icon: f["icon"].as_str().map(str::to_string),
            })
        })
        .collect();
    h.floors.sort_by_key(|f| std::cmp::Reverse(f.level));
}

/// Verwerkt een subscribe_entities-bericht (gecomprimeerd formaat: a = nieuw, c = wijziging, r = weg).
pub fn apply_entities(h: &mut Home, ev: &Value) {
    if let Some(add) = ev["a"].as_object() {
        for (id, s) in add {
            let lc = s["lc"].as_f64().unwrap_or(0.0);
            h.entities.insert(
                id.clone(),
                Entity {
                    id: id.clone(),
                    state: s["s"].as_str().unwrap_or("").to_string(),
                    attrs: s["a"].as_object().cloned().unwrap_or_default(),
                    lc,
                    lu: s["lu"].as_f64().unwrap_or(lc),
                },
            );
        }
        h.loaded = true;
    }
    if let Some(ch) = ev["c"].as_object() {
        for (id, d) in ch {
            let Some(e) = h.entities.get_mut(id) else { continue };
            if let Some(p) = d["+"].as_object() {
                if let Some(s) = p.get("s").and_then(|s| s.as_str()) {
                    e.state = s.to_string();
                }
                if let Some(a) = p.get("a").and_then(|a| a.as_object()) {
                    for (k, v) in a {
                        e.attrs.insert(k.clone(), v.clone());
                    }
                }
                if let Some(lc) = p.get("lc").and_then(|v| v.as_f64()) {
                    e.lc = lc;
                    e.lu = lc;
                }
                if let Some(lu) = p.get("lu").and_then(|v| v.as_f64()) {
                    e.lu = lu;
                }
            }
            if let Some(gone) = d["-"]["a"].as_array() {
                for k in gone.iter().filter_map(|k| k.as_str()) {
                    e.attrs.remove(k);
                }
            }
        }
    }
    if let Some(r) = ev["r"].as_array() {
        for id in r.iter().filter_map(|v| v.as_str()) {
            h.entities.remove(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compressed() {
        let mut h = Home::default();
        apply_entities(&mut h, &json!({"a": {"light.x": {"s": "on", "a": {"brightness": 100, "friendly_name": "Woonkamer Lamp"}, "c": "x", "lc": 1.0}}}));
        apply_entities(&mut h, &json!({"c": {"light.x": {"+": {"s": "off", "lc": 2.0}, "-": {"a": ["brightness"]}}}}));
        let e = h.get("light.x").unwrap();
        assert_eq!(e.state, "off");
        assert!(e.attrs.get("brightness").is_none());
        assert_eq!(e.lc, 2.0);
        assert_eq!(h.name(e, Some("woonkamer")), "Lamp");
        apply_entities(&mut h, &json!({"r": ["light.x"]}));
        assert!(h.entities.is_empty());
    }
}
