//! Inloggen bij Home Assistant: dezelfde OAuth-flow als de officiële app (gebruikersnaam/wachtwoord,
//! eventueel 2FA), maar zonder browser via de login_flow-API. Ook een langlevend token kan.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const CLIENT_ID: &str = "https://homecontrol.timvanbergen.nl/";
const REDIRECT: &str = "https://homecontrol.timvanbergen.nl/auth";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Creds {
    pub url: String,
    pub access: String,
    #[serde(default)]
    pub refresh: String,
    /// unix-seconden; 0 = verloopt niet (langlevend token)
    #[serde(default)]
    pub expires: i64,
}

impl Creds {
    pub fn long_lived(&self) -> bool {
        self.refresh.is_empty()
    }
}

#[derive(Clone, Debug)]
pub struct Field {
    pub name: String,
    pub kind: String,
}

#[derive(Clone, Debug)]
pub enum Step {
    Form { flow: String, step: String, fields: Vec<Field>, error: String },
    Done(Creds),
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// "ha.example.nl" → "https://ha.example.nl", zonder slash aan het eind.
pub fn normalize(url: &str) -> String {
    let mut u = url.trim().trim_end_matches('/').to_string();
    if !u.starts_with("http://") && !u.starts_with("https://") {
        let local = u.starts_with("192.168.") || u.starts_with("10.") || u.ends_with(".local") || u.contains(":8123");
        u = format!("{}://{u}", if local { "http" } else { "https" });
    }
    if let Some(i) = u.find("/lovelace").or_else(|| u.find("/dashboard")) {
        u.truncate(i);
    }
    u
}

fn err_text(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, r) => {
            let body = r.into_string().unwrap_or_default();
            let msg = serde_json::from_str::<Value>(&body)
                .ok()
                .and_then(|v| v["message"].as_str().or(v["error_description"].as_str()).map(str::to_string))
                .unwrap_or(body);
            format!("{code}: {msg}")
        }
        ureq::Error::Transport(t) => match t.kind() {
            ureq::ErrorKind::Dns => "Server niet gevonden".into(),
            ureq::ErrorKind::ConnectionFailed => "Kan geen verbinding maken".into(),
            _ => t.to_string(),
        },
    }
}

fn form(v: &Value, url: &str) -> Result<Step, String> {
    match v["type"].as_str() {
        Some("form") => {
            let fields = v["data_schema"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|f| Field { name: f["name"].as_str().unwrap_or("").into(), kind: f["type"].as_str().unwrap_or("string").into() })
                .collect();
            let error = v["errors"]
                .as_object()
                .and_then(|o| o.values().next())
                .and_then(|e| e.as_str())
                .map(|e| match e {
                    "invalid_auth" => "Gebruikersnaam of wachtwoord klopt niet".to_string(),
                    "invalid_code" => "Code klopt niet".to_string(),
                    other => other.to_string(),
                })
                .unwrap_or_default();
            Ok(Step::Form {
                flow: v["flow_id"].as_str().unwrap_or("").into(),
                step: v["step_id"].as_str().unwrap_or("").into(),
                fields,
                error,
            })
        }
        Some("create_entry") => {
            let code = v["result"].as_str().ok_or("Geen code ontvangen")?;
            exchange(url, code).map(Step::Done)
        }
        Some("abort") => Err(match v["reason"].as_str() {
            Some("login_expired") => "Inloggen verlopen, probeer opnieuw".into(),
            Some(r) => r.to_string(),
            None => "Afgebroken".into(),
        }),
        _ => Err(format!("Onverwacht antwoord: {v}")),
    }
}

pub fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(8))
        .timeout(std::time::Duration::from_secs(20))
        .user_agent("HomeControl/1.0")
        .build()
}

/// Controleert of er echt een Home Assistant draait op `url`.
pub fn probe(url: &str) -> Result<(), String> {
    let r = agent().get(&format!("{url}/auth/providers")).call().map_err(err_text)?;
    let v: Value = r.into_json().map_err(|e| e.to_string())?;
    let providers = v.get("providers").and_then(|p| p.as_array()).or(v.as_array());
    if providers.map_or(false, |p| p.iter().any(|x| x["type"] == "homeassistant")) {
        Ok(())
    } else {
        Err("Dit lijkt geen Home Assistant met gebruikersnamen".into())
    }
}

pub fn start(url: &str) -> Result<Step, String> {
    let v: Value = agent()
        .post(&format!("{url}/auth/login_flow"))
        .send_json(json!({ "client_id": CLIENT_ID, "handler": ["homeassistant", null], "redirect_uri": REDIRECT }))
        .map_err(err_text)?
        .into_json()
        .map_err(|e| e.to_string())?;
    form(&v, url)
}

pub fn submit(url: &str, flow: &str, mut data: Value) -> Result<Step, String> {
    data["client_id"] = json!(CLIENT_ID);
    let v: Value = agent()
        .post(&format!("{url}/auth/login_flow/{flow}"))
        .send_json(data)
        .map_err(err_text)?
        .into_json()
        .map_err(|e| e.to_string())?;
    form(&v, url)
}

fn token_response(url: &str, v: Value, old_refresh: &str) -> Result<Creds, String> {
    let access = v["access_token"].as_str().ok_or("Geen token ontvangen")?.to_string();
    Ok(Creds {
        url: url.to_string(),
        access,
        refresh: v["refresh_token"].as_str().unwrap_or(old_refresh).to_string(),
        expires: now() + v["expires_in"].as_i64().unwrap_or(1800),
    })
}

fn exchange(url: &str, code: &str) -> Result<Creds, String> {
    let v: Value = agent()
        .post(&format!("{url}/auth/token"))
        .send_form(&[("grant_type", "authorization_code"), ("code", code), ("client_id", CLIENT_ID)])
        .map_err(err_text)?
        .into_json()
        .map_err(|e| e.to_string())?;
    token_response(url, v, "")
}

#[derive(Debug)]
pub enum RefreshError {
    /// Het refresh-token is ingetrokken: opnieuw inloggen.
    Revoked,
    Network(String),
}

pub fn refresh(c: &Creds) -> Result<Creds, RefreshError> {
    let r = agent()
        .post(&format!("{}/auth/token", c.url))
        .send_form(&[("grant_type", "refresh_token"), ("refresh_token", &c.refresh), ("client_id", CLIENT_ID)]);
    match r {
        Ok(r) => {
            let v: Value = r.into_json().map_err(|e| RefreshError::Network(e.to_string()))?;
            token_response(&c.url, v, &c.refresh).map_err(RefreshError::Network)
        }
        Err(ureq::Error::Status(400, _)) | Err(ureq::Error::Status(403, _)) => Err(RefreshError::Revoked),
        Err(e) => Err(RefreshError::Network(err_text(e))),
    }
}

/// Uitloggen: refresh-token intrekken (best effort).
pub fn revoke(c: &Creds) {
    if !c.refresh.is_empty() {
        let _ = agent().post(&format!("{}/auth/revoke", c.url)).send_form(&[("token", &c.refresh)]);
    }
}

/// Geeft een geldig access-token, ververst als het (bijna) verlopen is.
pub fn fresh(c: &Creds) -> Result<Option<Creds>, RefreshError> {
    if c.long_lived() || c.expires - now() > 120 {
        return Ok(None);
    }
    refresh(c).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn urls() {
        assert_eq!(normalize("ha.timvanbergen.nl/"), "https://ha.timvanbergen.nl");
        assert_eq!(normalize("192.168.1.5:8123"), "http://192.168.1.5:8123");
        assert_eq!(normalize("https://x.nl/lovelace/0"), "https://x.nl");
    }
}
