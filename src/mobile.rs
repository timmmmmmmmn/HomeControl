//! "Mobile App"-integratie: de telefoon als apparaat in HA, met sensoren (batterij e.d.)
//! en meldingen via een eigen websocket-kanaal (geen Google-push nodig).

use crate::auth::{self, RefreshError};
use crate::rest;
use crate::store::{MobileApp, Store};
use jni::objects::{GlobalRef, JValue};
use jni::JavaVM;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tungstenite::Message;

pub const APP_ID: &str = "nl.tim.homecontrol";

fn webhook(store: &Store, m: &MobileApp, body: Value) -> Result<Value, String> {
    let url = m.cloudhook_url.clone().unwrap_or_else(|| format!("/api/webhook/{}", m.webhook_id));
    rest::post_json(store, &url, body)
}

/// Registreert dit toestel (of werkt de registratie bij). Geeft de apparaatnaam terug.
pub fn register(store: &Store, version: &str) -> Result<String, String> {
    let info = crate::platform::device_info();
    let name = info["device_name"].as_str().unwrap_or("Telefoon").to_string();
    let existing = store.get().mobile_app;
    let device_id = existing.as_ref().map(|m| m.device_id.clone()).filter(|d| !d.is_empty()).unwrap_or_else(|| {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
        format!("hc{:x}", t)
    });
    let body = json!({
        "device_id": device_id,
        "app_id": APP_ID,
        "app_name": "Home Control",
        "app_version": version,
        "device_name": name,
        "manufacturer": info["manufacturer"],
        "model": info["model"],
        "os_name": "Android",
        "os_version": info["os_version"],
        "supports_encryption": false,
        "app_data": { "push_websocket_channel": true }
    });
    if let Some(m) = existing.filter(|m| !m.webhook_id.is_empty()) {
        // bestaande registratie bijwerken
        let mut upd = body.clone();
        upd.as_object_mut().map(|o| {
            o.remove("device_id");
            o.remove("app_id");
            o.remove("supports_encryption");
        });
        if webhook(store, &m, json!({ "type": "update_registration", "data": upd })).is_ok() {
            return Ok(name);
        }
    }
    let v = rest::post_json(store, "/api/mobile_app/registrations", body)?;
    let wh = v["webhook_id"].as_str().ok_or("HA gaf geen webhook terug")?.to_string();
    store.update(|s| {
        s.mobile_app = Some(MobileApp {
            webhook_id: wh,
            device_id,
            cloudhook_url: v["cloudhook_url"].as_str().map(str::to_string),
            remote_ui_url: v["remote_ui_url"].as_str().map(str::to_string),
            sensors: true,
            push: true,
            registered_sensors: vec![],
        })
    });
    Ok(name)
}

struct Sensor {
    id: &'static str,
    name: &'static str,
    class: Option<&'static str>,
    unit: Option<&'static str>,
    icon: &'static str,
    kind: &'static str,
    diag: bool,
}

const SENSORS: [Sensor; 6] = [
    Sensor { id: "battery_level", name: "Batterijniveau", class: Some("battery"), unit: Some("%"), icon: "mdi:battery", kind: "sensor", diag: false },
    Sensor { id: "battery_state", name: "Batterijstatus", class: None, unit: None, icon: "mdi:battery-charging", kind: "sensor", diag: false },
    Sensor { id: "is_charging", name: "Laadt op", class: Some("battery_charging"), unit: None, icon: "mdi:power-plug", kind: "binary_sensor", diag: false },
    Sensor { id: "charger_type", name: "Lader", class: None, unit: None, icon: "mdi:power-plug", kind: "sensor", diag: false },
    Sensor { id: "battery_temperature", name: "Batterijtemperatuur", class: Some("temperature"), unit: Some("°C"), icon: "mdi:thermometer", kind: "sensor", diag: true },
    Sensor { id: "app_version", name: "Home Control-versie", class: None, unit: None, icon: "mdi:information-outline", kind: "sensor", diag: true },
];

fn sensor_value(info: &Value, id: &str) -> Value {
    match id {
        "app_version" => info["app_version"].clone(),
        k => info[k].clone(),
    }
}

/// Stuurt de telefoonsensoren naar HA (registreert ze de eerste keer).
pub fn update_sensors(store: &Store) -> Result<(), String> {
    let Some(m) = store.get().mobile_app.filter(|m| m.sensors && !m.webhook_id.is_empty()) else { return Ok(()) };
    let info = crate::platform::device_info();
    if info.is_null() {
        return Ok(());
    }
    for s in SENSORS.iter().filter(|s| !m.registered_sensors.iter().any(|r| r == s.id)) {
        let mut data = json!({
            "unique_id": s.id, "name": s.name, "type": s.kind, "icon": s.icon,
            "state": sensor_value(&info, s.id),
        });
        if let Some(c) = s.class {
            data["device_class"] = json!(c);
        }
        if let Some(u) = s.unit {
            data["unit_of_measurement"] = json!(u);
            data["state_class"] = json!("measurement");
        }
        if s.diag {
            data["entity_category"] = json!("diagnostic");
        }
        webhook(store, &m, json!({ "type": "register_sensor", "data": data }))?;
        store.update(|st| {
            if let Some(mm) = st.mobile_app.as_mut() {
                mm.registered_sensors.push(s.id.to_string());
            }
        });
    }
    let states: Vec<Value> = SENSORS
        .iter()
        .map(|s| json!({ "unique_id": s.id, "type": s.kind, "icon": s.icon, "state": sensor_value(&info, s.id) }))
        .collect();
    webhook(store, &m, json!({ "type": "update_sensor_states", "data": states })).map(|_| ())
}

/// Knop in een melding ingedrukt → event naar HA.
pub fn fire_action(store: &Store, action: &str, reply: Option<&str>) -> Result<(), String> {
    let m = store.get().mobile_app.ok_or("Niet geregistreerd")?;
    let mut data = json!({ "action": action });
    if let Some(r) = reply {
        data["reply_text"] = json!(r);
    }
    webhook(store, &m, json!({ "type": "fire_event", "data": { "event_type": "mobile_app_notification_action", "event_data": data } })).map(|_| ())
}

pub static PUSH_STOP: AtomicBool = AtomicBool::new(false);

fn deliver(vm: &JavaVM, svc: &GlobalRef, ev: &Value) {
    let Ok(mut env) = vm.attach_current_thread() else { return };
    let title = ev["title"].as_str().unwrap_or("Home Assistant");
    let msg = ev["message"].as_str().unwrap_or("");
    let data = ev["data"].to_string();
    let (Ok(t), Ok(m), Ok(d)) = (env.new_string(title), env.new_string(msg), env.new_string(&data)) else { return };
    let r = env.call_method(svc.as_obj(), "show", "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V", &[JValue::Object(&t), JValue::Object(&m), JValue::Object(&d)]);
    if r.is_err() {
        let _ = env.exception_describe();
        let _ = env.exception_clear();
    }
}

fn set_state(vm: &JavaVM, svc: &GlobalRef, s: &str) {
    let Ok(mut env) = vm.attach_current_thread() else { return };
    let Ok(j) = env.new_string(s) else { return };
    if env.call_method(svc.as_obj(), "status", "(Ljava/lang/String;)V", &[JValue::Object(&j)]).is_err() {
        let _ = env.exception_clear();
    }
}

/// Draait in de voorgronddienst: houdt het meldingenkanaal open tot PUSH_STOP.
pub fn push_loop(dir: &Path, vm: JavaVM, svc: GlobalRef) {
    PUSH_STOP.store(false, Ordering::SeqCst);
    let store = Store::open(dir);
    let mut backoff = 2u64;
    let mut last_sensors = Instant::now() - Duration::from_secs(3600);
    while !PUSH_STOP.load(Ordering::SeqCst) {
        let Some(m) = store.get().mobile_app.filter(|m| m.push) else { return };
        let c = match rest::creds(&store) {
            Ok(c) => c,
            Err(e) => {
                set_state(&vm, &svc, &e);
                if store.get().creds.is_none() || e.contains("opnieuw") {
                    return;
                }
                sleep_unless_stopped(backoff);
                backoff = (backoff * 2).min(300);
                continue;
            }
        };
        let url = format!("{}/api/websocket", c.url.replacen("http", "ws", 1));
        let res = (|| -> Result<(), String> {
            let (mut ws, _) = tungstenite::connect(&url).map_err(|e| e.to_string())?;
            let read = |ws: &mut tungstenite::WebSocket<_>| -> Result<Value, String> {
                loop {
                    match ws.read().map_err(|e: tungstenite::Error| e.to_string())? {
                        Message::Text(t) => return serde_json::from_str::<Value>(t.as_str()).map_err(|e| e.to_string()),
                        Message::Close(_) => return Err("gesloten".into()),
                        _ => {}
                    }
                }
            };
            read(&mut ws)?;
            ws.send(Message::text(json!({ "type": "auth", "access_token": c.access }).to_string())).map_err(|e| e.to_string())?;
            if read(&mut ws)?["type"] != "auth_ok" {
                return Err("auth".into());
            }
            ws.send(Message::text(json!({ "id": 1, "type": "mobile_app/push_notification_channel", "webhook_id": m.webhook_id, "support_confirm": true }).to_string())).map_err(|e| e.to_string())?;
            if let tungstenite::stream::MaybeTlsStream::Rustls(s) = ws.get_mut() {
                let _ = s.sock.set_read_timeout(Some(Duration::from_secs(1)));
            } else if let tungstenite::stream::MaybeTlsStream::Plain(s) = ws.get_mut() {
                let _ = s.set_read_timeout(Some(Duration::from_secs(1)));
            }
            set_state(&vm, &svc, "Verbonden");
            backoff = 2;
            let mut next = 2u64;
            let mut last_ping = Instant::now();
            let mut last_pong = Instant::now();
            while !PUSH_STOP.load(Ordering::SeqCst) {
                match ws.read() {
                    Ok(Message::Text(t)) => {
                        let v: Value = serde_json::from_str(t.as_str()).unwrap_or(Value::Null);
                        match v["type"].as_str() {
                            Some("event") => {
                                let ev = &v["event"];
                                deliver(&vm, &svc, ev);
                                if let Some(cid) = ev["hass_confirm_id"].as_str() {
                                    next += 1;
                                    let _ = ws.send(Message::text(json!({ "id": next, "type": "mobile_app/push_notification_confirm", "webhook_id": m.webhook_id, "confirm_id": cid }).to_string()));
                                }
                            }
                            Some("pong") => last_pong = Instant::now(),
                            Some("result") if v["id"] == 1 && v["success"] == false => return Err(v["error"]["message"].as_str().unwrap_or("kanaal geweigerd").into()),
                            _ => {}
                        }
                    }
                    Ok(Message::Close(_)) => return Err("gesloten".into()),
                    Ok(_) => {}
                    Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                    Err(e) => return Err(e.to_string()),
                }
                if last_ping.elapsed() > Duration::from_secs(50) {
                    if last_pong.elapsed() > Duration::from_secs(120) {
                        return Err("geen antwoord".into());
                    }
                    next += 1;
                    last_ping = Instant::now();
                    ws.send(Message::text(json!({ "id": next, "type": "ping" }).to_string())).map_err(|e| e.to_string())?;
                }
                if last_sensors.elapsed() > Duration::from_secs(900) {
                    last_sensors = Instant::now();
                    let _ = update_sensors(&store);
                }
                // token verloopt: netjes opnieuw verbinden vóór het zover is
                if c.expires > 0 && c.expires - auth::now() < 60 {
                    return Ok(());
                }
            }
            let _ = ws.close(None);
            Ok(())
        })();
        if let Err(e) = res {
            log::warn!("push: {e}");
            if e == "auth" {
                if let Some(cr) = store.get().creds {
                    if let Err(RefreshError::Revoked) = auth::refresh(&cr) {
                        set_state(&vm, &svc, "Log opnieuw in");
                        return;
                    }
                }
            }
            set_state(&vm, &svc, "Opnieuw verbinden…");
            sleep_unless_stopped(backoff);
            backoff = (backoff * 2).min(300);
        }
    }
}

fn sleep_unless_stopped(secs: u64) {
    for _ in 0..secs * 4 {
        if PUSH_STOP.load(Ordering::SeqCst) {
            return;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}
