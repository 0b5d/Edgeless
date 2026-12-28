//! Finding a newer Edgeless among the releases on GitHub.
use serde::Deserialize;

/// Where the newest release is described.
pub const LATEST: &str = "https://api.github.com/repos/0b5d/Edgeless/releases/latest";
/// An installer is only ever taken from this project's own releases.
const DOWNLOADS: &str = "https://github.com/0b5d/Edgeless/releases/download/";
const INSTALLER: &str = "Edgeless-Setup.exe";

#[derive(Debug, Clone, PartialEq)]
pub struct Update {
    pub version: String,
    pub url: String,
    /// Of the installer, as GitHub counted it.
    pub sha256: String,
    pub size: u64,
}

/// The only places the update check and download may go, redirects included.
pub fn allowed(url: &str) -> bool {
    let Some(host) = url.strip_prefix("https://").and_then(|r| r.split(['/', '?', '#']).next()) else { return false };
    ["api.github.com", "github.com", "release-assets.githubusercontent.com", "objects.githubusercontent.com"].contains(&host)
}

fn numbers(v: &str) -> Option<[u32; 3]> {
    let mut it = v.strip_prefix('v').unwrap_or(v).split('.');
    let mut n = [0; 3];
    for (i, slot) in n.iter_mut().enumerate() {
        match it.next() {
            Some(x) => *slot = x.parse().ok()?,
            None if i > 0 => break,
            None => return None,
        }
    }
    it.next().is_none().then_some(n)
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
    #[serde(default)]
    size: u64,
}

/// What GitHub said about the newest release. None: there's nothing newer than `current`.
pub fn read(json: &str, current: &str) -> Result<Option<Update>, String> {
    let r: Release = serde_json::from_str(json).map_err(|_| "GitHub’s answer couldn’t be read")?;
    let (Some(new), Some(now)) = (numbers(&r.tag_name), numbers(current)) else { return Err("That release has no version number".into()) };
    if r.draft || r.prerelease || new <= now { return Ok(None); }
    let a = r.assets.into_iter().find(|a| a.name == INSTALLER).ok_or("The new release has no installer yet")?;
    if !a.browser_download_url.starts_with(DOWNLOADS) { return Err("The new release points somewhere unexpected".into()); }
    let sha256 = a.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()));
    let sha256 = sha256.ok_or("The new release can’t be checked, so it wasn’t downloaded")?.to_ascii_lowercase();
    Ok(Some(Update { version: new.map(|x| x.to_string()).join("."), url: a.browser_download_url, sha256, size: a.size }))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn release(tag: &str, url: &str, digest: &str, more: &str) -> String {
        format!(r#"{{"tag_name":"{tag}",{more}"assets":[{{"name":"Edgeless-Setup.exe","browser_download_url":"{url}","digest":"{digest}","size":9}}]}}"#)
    }
    #[test]
    fn only_a_newer_checkable_release_from_this_project_counts() {
        let url = format!("{DOWNLOADS}v1.10.0/{INSTALLER}");
        let d = format!("sha256:{}", "A".repeat(64));
        let u = read(&release("v1.10.0", &url, &d, ""), "1.4.0").unwrap().unwrap();
        assert_eq!((u.version.as_str(), u.size, u.sha256), ("1.10.0", 9, "a".repeat(64)));
        assert_eq!(read(&release("v1.4.0", &url, &d, ""), "1.4.0"), Ok(None));
        assert_eq!(read(&release("v1.3", &url, &d, ""), "1.4.0"), Ok(None));
        assert_eq!(read(&release("v2.0.0", &url, &d, r#""prerelease":true,"#), "1.4.0"), Ok(None));
        assert!(read(&release("v2.0.0", "https://github.com/else/Edgeless/releases/download/x", &d, ""), "1.4.0").is_err());
        assert!(read(&release("v2.0.0", &url, "", ""), "1.4.0").is_err());
        assert!(read(&release("latest", &url, &d, ""), "1.4.0").is_err());
        assert!(read("<html>", "1.4.0").is_err());
    }
    #[test]
    fn goes_to_github_only() {
        assert!(allowed(LATEST) && allowed("https://release-assets.githubusercontent.com/x?y=1"));
        for bad in ["http://github.com/x", "https://github.com.evil.test/x", "https://user@github.com/x", "https://raw.githubusercontent.com/x"] { assert!(!allowed(bad), "{bad}"); }
    }
}
