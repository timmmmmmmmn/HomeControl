//! Zelf-update via GitHub Releases (tag v1.0.<versionCode>, asset HomeControl.apk).

use serde_json::Value;
use std::io::Write;
use std::path::Path;

pub const REPO: &str = "timmmmmmmmn/HomeControl";

pub struct Release {
    pub code: i64,
    pub name: String,
    pub url: String,
}

pub fn latest(a: &ureq::Agent) -> Result<Option<Release>, String> {
    let body = a
        .get(&format!("https://api.github.com/repos/{REPO}/releases/latest"))
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?
        .into_string()
        .map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    let tag = v["tag_name"].as_str().unwrap_or("");
    let Some(code) = tag.rsplit('.').next().and_then(|n| n.parse::<i64>().ok()) else { return Ok(None) };
    let url = v["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|x| x["name"].as_str().map_or(false, |n| n.ends_with(".apk")))
        .and_then(|x| x["browser_download_url"].as_str())
        .unwrap_or("")
        .to_string();
    if url.is_empty() {
        return Ok(None);
    }
    Ok(Some(Release { code, name: tag.trim_start_matches('v').to_string(), url }))
}

pub fn download(url: &str, dest: &Path) -> Result<(), String> {
    let a = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(10))
        .user_agent("HomeControl")
        .build();
    let r = a.get(url).call().map_err(|e| e.to_string())?;
    let tmp = dest.with_extension("part");
    let mut f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
    std::io::copy(&mut r.into_reader(), &mut f).map_err(|e| e.to_string())?;
    f.flush().map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, dest).map_err(|e| e.to_string())
}
