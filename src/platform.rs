//! Android-koppelingen via JNI. Rust → Java gaat via de statische klasse `Bridge`;
//! Java → Rust (tegels, widgets, levenscyclus) via de `Native`-functies onderaan. Op desktop no-op.

use crate::store::Store;
use jni::objects::{JClass, JObject, JObjectArray, JString, JValue};
use jni::sys::{jint, jintArray, jobjectArray, jstring};
use jni::{JNIEnv, JavaVM};
use serde_json::Value;
use std::path::Path;
use std::sync::OnceLock;

static ANDROID: OnceLock<(usize, usize)> = OnceLock::new();
/// Buiten de app (dienst): een Context om Bridge-functies als deviceInfo aan te roepen.
static CONTEXT: OnceLock<(usize, usize)> = OnceLock::new();

pub fn set_android(vm: usize, activity: usize) {
    let _ = ANDROID.set((vm, activity));
}

fn set_context(env: &mut JNIEnv, ctx: &JObject) {
    if CONTEXT.get().is_some() {
        return;
    }
    let (Ok(vm), Ok(g)) = (env.get_java_vm(), env.new_global_ref(ctx)) else { return };
    let raw = g.as_obj().as_raw() as usize;
    std::mem::forget(g);
    let _ = CONTEXT.set((vm.get_java_vm_pointer() as usize, raw));
}

pub fn is_android() -> bool {
    ANDROID.get().is_some() || CONTEXT.get().is_some()
}

fn bridge<'a>(env: &mut JNIEnv<'a>, activity: &JObject) -> jni::errors::Result<JClass<'a>> {
    let loader = env.call_method(activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?.l()?;
    let name = env.new_string("nl.tim.homecontrol.Bridge")?;
    let cls = env.call_method(&loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::Object(&name)])?.l()?;
    Ok(JClass::from(cls))
}

fn with_bridge(f: impl FnOnce(&mut JNIEnv, &JObject, &JClass) -> jni::errors::Result<()>) {
    let Some(&(vm, act)) = ANDROID.get().or(CONTEXT.get()) else { return };
    let Ok(vm) = (unsafe { JavaVM::from_raw(vm as *mut jni::sys::JavaVM) }) else { return };
    let Ok(mut env) = vm.attach_current_thread() else { return };
    let activity = unsafe { JObject::from_raw(act as jni::sys::jobject) };
    let res = match bridge(&mut env, &activity) {
        Ok(cls) => f(&mut env, &activity, &cls),
        Err(e) => Err(e),
    };
    if let Err(e) = res {
        log::warn!("jni: {e}");
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_describe();
            let _ = env.exception_clear();
        }
    }
}

fn call_str(method: &str, arg: &str) {
    let arg = arg.to_string();
    let m = method.to_string();
    with_bridge(move |env, act, cls| {
        let s = env.new_string(&arg)?;
        env.call_static_method(cls, m.as_str(), "(Landroid/app/Activity;Ljava/lang/String;)V", &[JValue::Object(act), JValue::Object(&s)])?;
        Ok(())
    });
}

fn call_void(method: &str) {
    let m = method.to_string();
    with_bridge(move |env, act, cls| {
        env.call_static_method(cls, m.as_str(), "(Landroid/app/Activity;)V", &[JValue::Object(act)])?;
        Ok(())
    });
}

pub fn open_url(url: &str) {
    if !is_android() {
        log::info!("open {url}");
        return;
    }
    call_str("openUrl", url);
}

pub fn install_apk(path: &str) {
    call_str("installApk", path);
}

pub fn copy_text(t: &str) {
    call_str("copy", t);
}

/// 0 = tik, 1 = aan, 2 = uit, 3 = fout
pub fn haptic(kind: i32) {
    with_bridge(move |env, act, cls| {
        env.call_static_method(cls, "haptic", "(Landroid/app/Activity;I)V", &[JValue::Object(act), JValue::Int(kind)])?;
        Ok(())
    });
}

pub fn to_background() {
    call_void("toBackground");
}

pub fn request_notifications() {
    call_void("requestNotifications");
}

fn call_ctx(method: &str) {
    let m = method.to_string();
    with_bridge(move |env, act, cls| {
        env.call_static_method(cls, m.as_str(), "(Landroid/content/Context;)V", &[JValue::Object(act)])?;
        Ok(())
    });
}

pub fn refresh_tiles() {
    call_ctx("refreshTiles");
}

pub fn refresh_widgets() {
    call_ctx("refreshWidgets");
}

pub fn add_tile(index: i32) {
    with_bridge(move |env, act, cls| {
        env.call_static_method(cls, "addTile", "(Landroid/app/Activity;I)V", &[JValue::Object(act), JValue::Int(index)])?;
        Ok(())
    });
}

pub fn pin_widget() {
    call_void("pinWidget");
}

/// Licht of donker systeemvenster (statusbalk-iconen).
pub fn set_dark(dark: bool) {
    with_bridge(move |env, act, cls| {
        env.call_static_method(cls, "setDark", "(Landroid/app/Activity;Z)V", &[JValue::Object(act), JValue::Bool(dark as u8)])?;
        Ok(())
    });
}

pub fn set_push(on: bool) {
    with_bridge(move |env, act, cls| {
        env.call_static_method(cls, "setPush", "(Landroid/app/Activity;Z)V", &[JValue::Object(act), JValue::Bool(on as u8)])?;
        Ok(())
    });
}

fn get_long(method: &str) -> i64 {
    let mut v = 0;
    let m = method.to_string();
    with_bridge(|env, act, cls| {
        v = env.call_static_method(cls, m.as_str(), "(Landroid/content/Context;)J", &[JValue::Object(act)])?.j()?;
        Ok(())
    });
    v
}

pub fn version_code() -> i64 {
    get_long("versionCode")
}

fn get_string(method: &str) -> String {
    let mut out = String::new();
    let m = method.to_string();
    with_bridge(|env, act, cls| {
        let o = env.call_static_method(cls, m.as_str(), "(Landroid/content/Context;)Ljava/lang/String;", &[JValue::Object(act)])?.l()?;
        out = env.get_string(&JString::from(o))?.into();
        Ok(())
    });
    out
}

/// JSON met telefoongegevens (model, merk, OS, batterij, ...), zie Bridge.deviceInfo.
pub fn device_info() -> Value {
    if !is_android() {
        return serde_json::json!({ "manufacturer": "Apple", "model": "Mac", "os_version": "desktop", "device_name": "Mac" });
    }
    serde_json::from_str(&get_string("deviceInfo")).unwrap_or(Value::Null)
}

/// Pending intent vanuit een melding/widget: welke entiteit openen?
pub fn take_open_request() -> String {
    if !is_android() {
        return String::new();
    }
    get_string("takeOpen")
}

// ───────────── Java → Rust ─────────────

fn jstr(env: &mut JNIEnv, s: &JString) -> String {
    env.get_string(s).map(|s| s.into()).unwrap_or_default()
}

fn str_array(env: &mut JNIEnv, v: &[String]) -> jobjectArray {
    let build = |env: &mut JNIEnv| -> jni::errors::Result<jobjectArray> {
        let arr = env.new_object_array(v.len() as i32, "java/lang/String", JObject::null())?;
        for (i, s) in v.iter().enumerate() {
            let js = env.new_string(s)?;
            env.set_object_array_element(&arr, i as i32, js)?;
        }
        Ok(arr.into_raw())
    };
    build(env).unwrap_or(std::ptr::null_mut())
}

fn int_array(env: &mut JNIEnv, v: &[i32]) -> jintArray {
    let Ok(arr) = env.new_int_array(v.len() as i32) else { return std::ptr::null_mut() };
    let _ = env.set_int_array_region(&arr, 0, v);
    arr.into_raw()
}

fn guard<T>(f: impl FnOnce() -> T, fallback: T) -> T {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or(fallback)
}

/// Gegevens van één entiteit voor een tegel/widget: [id, naam, toestand, aan(1/0), beschikbaar(1/0), icoonpad, kleur].
fn entity_row(store: &Store, id: &str) -> Vec<String> {
    match crate::rest::state(store, id) {
        Ok(v) => crate::view::row_from_rest(&v),
        Err(e) => vec![id.to_string(), id.to_string(), e, "0".into(), "0".into(), crate::icons::get("cloud-off-outline"), "0".into()],
    }
}

#[no_mangle]
pub extern "system" fn Java_nl_tim_homecontrol_Native_tileEntity<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, dir: JString<'l>, index: jint) -> jstring {
    let dir = jstr(&mut env, &dir);
    let id = guard(|| Store::open(Path::new(&dir)).get().tiles.get(index as usize).cloned().unwrap_or_default(), String::new());
    env.new_string(id).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_nl_tim_homecontrol_Native_entity<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, dir: JString<'l>, id: JString<'l>) -> jobjectArray {
    let (dir, id) = (jstr(&mut env, &dir), jstr(&mut env, &id));
    let row = guard(|| entity_row(&Store::open(Path::new(&dir)), &id), vec![]);
    str_array(&mut env, &row)
}

/// Meerdere entiteiten in één keer (widgets): rijen van 7 velden achter elkaar.
#[no_mangle]
pub extern "system" fn Java_nl_tim_homecontrol_Native_entities<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, dir: JString<'l>, ids: JObjectArray<'l>) -> jobjectArray {
    let dir = jstr(&mut env, &dir);
    let n = env.get_array_length(&ids).unwrap_or(0);
    let mut list = vec![];
    for i in 0..n {
        if let Ok(o) = env.get_object_array_element(&ids, i) {
            let s = JString::from(o);
            list.push(jstr(&mut env, &s));
        }
    }
    let rows = guard(
        || {
            let store = Store::open(Path::new(&dir));
            match crate::rest::get_json(&store, "/api/states") {
                Ok(Value::Array(all)) => list
                    .iter()
                    .flat_map(|id| match all.iter().find(|v| v["entity_id"] == id.as_str()) {
                        Some(v) => crate::view::row_from_rest(v),
                        None => vec![id.clone(), id.clone(), "Niet gevonden".into(), "0".into(), "0".into(), crate::icons::get("help-circle-outline"), "0".into()],
                    })
                    .collect(),
                _ => list.iter().flat_map(|id| entity_row(&store, id)).collect(),
            }
        },
        vec![],
    );
    str_array(&mut env, &rows)
}

#[no_mangle]
pub extern "system" fn Java_nl_tim_homecontrol_Native_tap<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, dir: JString<'l>, id: JString<'l>) -> jstring {
    let (dir, id) = (jstr(&mut env, &dir), jstr(&mut env, &id));
    let r = guard(|| crate::rest::tap(&Store::open(Path::new(&dir)), &id).err().unwrap_or_default(), "Fout".into());
    env.new_string(r).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

/// Helderheid (0–100) of doeltemperatuur zetten vanuit een widget.
#[no_mangle]
pub extern "system" fn Java_nl_tim_homecontrol_Native_adjust<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, dir: JString<'l>, id: JString<'l>, delta: jint) -> jstring {
    let (dir, id) = (jstr(&mut env, &dir), jstr(&mut env, &id));
    let r = guard(
        || {
            let store = Store::open(Path::new(&dir));
            let res = if id.starts_with("climate.") {
                crate::rest::state(&store, &id).and_then(|v| {
                    let t = v["attributes"]["temperature"].as_f64().unwrap_or(20.0);
                    let step = v["attributes"]["target_temp_step"].as_f64().unwrap_or(0.5);
                    crate::rest::service(&store, "climate", "set_temperature", serde_json::json!({ "entity_id": id, "temperature": t + step * delta as f64 }))
                })
            } else {
                crate::rest::service(&store, "light", "turn_on", serde_json::json!({ "entity_id": id, "brightness_step_pct": delta * 10 }))
            };
            res.err().unwrap_or_default()
        },
        "Fout".into(),
    );
    env.new_string(r).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_nl_tim_homecontrol_Native_icon<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, path: JString<'l>, size: jint, argb: jint) -> jintArray {
    let p = jstr(&mut env, &path);
    let px = guard(|| crate::raster::icon(&p, size as u32, argb as u32), vec![]);
    int_array(&mut env, &px)
}

/// Lijst voor de kiezer (widget-instellingen): [id, naam, ruimte/domein]*
#[no_mangle]
pub extern "system" fn Java_nl_tim_homecontrol_Native_pickList<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, dir: JString<'l>) -> jobjectArray {
    let dir = jstr(&mut env, &dir);
    let v = guard(
        || {
            let store = Store::open(Path::new(&dir));
            let mut rows: Vec<(String, String, String)> = match crate::rest::get_json(&store, "/api/states") {
                Ok(Value::Array(all)) => all
                    .iter()
                    .filter_map(|v| {
                        let id = v["entity_id"].as_str()?;
                        let d = id.split('.').next()?;
                        if !crate::fmt::toggleable(d) && !crate::fmt::runnable(d) && d != "sensor" && d != "binary_sensor" {
                            return None;
                        }
                        let name = v["attributes"]["friendly_name"].as_str().unwrap_or(id).to_string();
                        Some((id.to_string(), name, crate::view::domain_title(d).to_string()))
                    })
                    .collect(),
                _ => vec![],
            };
            let order = |d: &str| ["light", "climate", "switch", "fan", "cover", "media_player", "lock", "scene", "script"].iter().position(|x| *x == d).unwrap_or(99);
            rows.sort_by(|a, b| (order(a.0.split('.').next().unwrap_or("")), a.1.to_lowercase()).cmp(&(order(b.0.split('.').next().unwrap_or("")), b.1.to_lowercase())));
            rows.into_iter().flat_map(|(a, b, c)| [a, b, c]).collect::<Vec<_>>()
        },
        vec![],
    );
    str_array(&mut env, &v)
}

#[no_mangle]
pub extern "system" fn Java_nl_tim_homecontrol_Native_widgetGet<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, dir: JString<'l>, wid: jint) -> jobjectArray {
    let dir = jstr(&mut env, &dir);
    let v = guard(|| Store::open(Path::new(&dir)).get().widgets.iter().find(|w| w.0 == wid).map(|w| w.1.clone()).unwrap_or_default(), vec![]);
    str_array(&mut env, &v)
}

#[no_mangle]
pub extern "system" fn Java_nl_tim_homecontrol_Native_widgetSet<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, dir: JString<'l>, wid: jint, ids: JObjectArray<'l>) {
    let dir = jstr(&mut env, &dir);
    let n = env.get_array_length(&ids).unwrap_or(0);
    let mut list = vec![];
    for i in 0..n {
        if let Ok(o) = env.get_object_array_element(&ids, i) {
            let s = JString::from(o);
            list.push(jstr(&mut env, &s));
        }
    }
    guard(
        || {
            Store::open(Path::new(&dir)).update(|s| {
                s.widgets.retain(|w| w.0 != wid);
                if !list.is_empty() {
                    s.widgets.push((wid, list));
                }
            })
        },
        (),
    );
}

#[no_mangle]
pub extern "system" fn Java_nl_tim_homecontrol_Native_lifecycle<'l>(_env: JNIEnv<'l>, _c: JClass<'l>, resumed: jni::sys::jboolean) {
    crate::lifecycle(resumed != 0);
}

#[no_mangle]
pub extern "system" fn Java_nl_tim_homecontrol_Native_back<'l>(_env: JNIEnv<'l>, _c: JClass<'l>) {
    let _ = slint::invoke_from_event_loop(|| {
        if !crate::back() {
            to_background();
        }
    });
}

#[no_mangle]
pub extern "system" fn Java_nl_tim_homecontrol_Native_push<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, dir: JString<'l>, service: JObject<'l>) {
    let dir = jstr(&mut env, &dir);
    set_context(&mut env, &service);
    let Ok(vm) = env.get_java_vm() else { return };
    let Ok(svc) = env.new_global_ref(service) else { return };
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::mobile::push_loop(Path::new(&dir), vm, svc)));
}

#[no_mangle]
pub extern "system" fn Java_nl_tim_homecontrol_Native_pushStop<'l>(_env: JNIEnv<'l>, _c: JClass<'l>) {
    crate::mobile::PUSH_STOP.store(true, std::sync::atomic::Ordering::SeqCst);
}

#[no_mangle]
pub extern "system" fn Java_nl_tim_homecontrol_Native_fireAction<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, dir: JString<'l>, action: JString<'l>) -> jstring {
    let (dir, action) = (jstr(&mut env, &dir), jstr(&mut env, &action));
    let r = guard(|| crate::mobile::fire_action(&Store::open(Path::new(&dir)), &action, None).err().unwrap_or_default(), "Fout".into());
    env.new_string(r).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}
