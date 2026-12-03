//! HTTPS-only mode.
//!
//! A WebKit content rule list upgrades every plain HTTP request, including
//! frames and subresources, to HTTPS. Local addresses are left alone, and
//! sites the user has allowed for this session get an exception rule.

use anyhow::{Context, Result};
use gtk::glib;
use serde_json::json;
use std::{collections::BTreeSet, net::IpAddr};
use webkit6::{UserContentFilter, UserContentFilterStore};

/// What may follow a host in a normalised URL: an optional port, then the
/// path, which always starts with `/`. Requiring it stops a rule for
/// `10.` or `example.com` from matching `10.attacker.com` or
/// `example.com:x@evil.com`, where the real host is something else.
const HOST_END: &str = r"(:[0-9]+)?/";

/// Plain HTTP hosts that are never upgraded, as patterns for a complete host.
const LOCAL: [&str; 13] = [
    r"localhost",
    r"[a-z0-9.-]*\.localhost",
    r"[a-z0-9.-]*\.local",
    r"127\.[0-9]+\.[0-9]+\.[0-9]+",
    r"10\.[0-9]+\.[0-9]+\.[0-9]+",
    r"192\.168\.[0-9]+\.[0-9]+",
    r"169\.254\.[0-9]+\.[0-9]+",
    r"172\.1[6-9]\.[0-9]+\.[0-9]+",
    r"172\.2[0-9]\.[0-9]+\.[0-9]+",
    r"172\.3[01]\.[0-9]+\.[0-9]+",
    r"\[::1\]",
    r"\[f[cd][0-9a-f]*:[0-9a-f:]*\]",
    r"\[fe[89ab][0-9a-f]*:[0-9a-f:]*\]",
];

/// Escapes a host for use in a content rule pattern.
fn escaped(host: &str) -> String {
    let mut pattern = String::with_capacity(host.len());
    for character in host.chars() {
        if !character.is_ascii_alphanumeric() && !matches!(character, '-' | ':') {
            pattern.push('\\');
        }
        pattern.push(character);
    }
    pattern
}

/// A pattern matching plain HTTP URLs whose host is exactly `host`: no
/// user name or password before it, and only a port or the path after it.
fn host_filter(host: &str) -> String {
    format!("^http://{host}{HOST_END}")
}

pub fn rules(exceptions: &BTreeSet<String>) -> String {
    let mut rules = vec![json!({
        "trigger": {"url-filter": "^http://"},
        "action": {"type": "make-https"}
    })];
    let allowed = exceptions.iter().map(|host| host_filter(&escaped(host)));
    for filter in LOCAL.iter().map(|host| host_filter(host)).chain(allowed) {
        rules.push(json!({
            "trigger": {"url-filter": filter},
            "action": {"type": "ignore-previous-rules"}
        }));
    }
    serde_json::Value::Array(rules).to_string()
}

fn is_local(host: &url::Host<&str>) -> bool {
    match host {
        url::Host::Domain(name) => {
            *name == "localhost" || name.ends_with(".localhost") || name.ends_with(".local")
        }
        url::Host::Ipv4(ip) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        url::Host::Ipv6(ip) => {
            let ip = IpAddr::V6(*ip);
            ip.is_loopback()
                || matches!(ip, IpAddr::V6(v6) if (v6.segments()[0] & 0xfe00) == 0xfc00 || (v6.segments()[0] & 0xffc0) == 0xfe80)
        }
    }
}

/// Returns the address when HTTPS-only mode would upgrade it.
pub fn upgradable(uri: &str) -> Option<url::Url> {
    let url = url::Url::parse(uri).ok()?;
    (url.scheme() == "http" && url.host().is_some_and(|host| !is_local(&host))).then_some(url)
}

pub async fn filter(exceptions: &BTreeSet<String>) -> Result<UserContentFilter> {
    let directory = glib::user_cache_dir().join("nothing-browser/content-filters");
    std::fs::create_dir_all(&directory)?;
    let store =
        UserContentFilterStore::new(directory.to_str().context("Invalid filter cache path")?);
    let source = rules(exceptions);
    let mut hash = glib::Checksum::new(glib::ChecksumType::Sha256).expect("SHA-256");
    hash.update(source.as_bytes());
    let key = format!("https-only-v1-{}", hash.string().expect("digest"));
    if let Ok(filter) = store.load_future(&key).await {
        return Ok(filter);
    }
    store
        .save_future(&key, &glib::Bytes::from_owned(source.into_bytes()))
        .await
        .context("WebKit could not compile the HTTPS-only rules")
}

fn html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// The page shown when a site has no working HTTPS version.
pub fn fallback_page(insecure: &url::Url, reason: &str) -> String {
    let host = html(insecure.host_str().unwrap_or_default());
    let link = html(insecure.as_str());
    let reason = html(reason);
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><meta name="color-scheme" content="dark">
<title>Secure connection unavailable</title>
<style>
body {{ margin: 0; min-height: 100vh; display: grid; place-items: center; background: #000000; color: #ffffff; font: 15px/1.5 "Geist", system-ui, sans-serif; }}
main {{ max-width: 34rem; padding: 2rem; }}
h1 {{ font-size: 1.4rem; font-weight: 600; margin: 0 0 .75rem; color: #ffc700; }}
p {{ color: #b1b3b3; margin: 0 0 1rem; }}
code {{ color: #ffffff; }}
a {{ display: inline-block; margin-top: .5rem; padding: .45rem .9rem; border-radius: 8px; background: #1f1f1f; color: #ffffff; text-decoration: none; }}
a:hover {{ background: #2b2b2b; }}
</style></head>
<body><main>
<h1>Secure connection unavailable</h1>
<p><code>{host}</code> could not be opened over HTTPS. HTTPS-only mode is on, so Nothing did not fall back to an unencrypted connection.</p>
<p>Error: {reason}</p>
<p>Anyone on your network could read or change the page if you continue.</p>
<a href="{link}">Continue to {host} over HTTP</a>
</main></body></html>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrades_only_public_http() {
        assert!(upgradable("http://example.org/").is_some());
        assert!(upgradable("https://example.org/").is_none());
        assert!(upgradable("http://localhost:8080/").is_none());
        assert!(upgradable("http://printer.local/").is_none());
        assert!(upgradable("http://192.168.1.1/").is_none());
        assert!(upgradable("http://[::1]/").is_none());
        assert!(upgradable("http://8.8.8.8/").is_some());
    }

    #[test]
    fn rules_include_exceptions() {
        let rules: serde_json::Value =
            serde_json::from_str(&rules(&BTreeSet::from(["neverssl.com".to_owned()]))).unwrap();
        let rules = rules.as_array().unwrap();
        assert_eq!(rules[0]["action"]["type"], "make-https");
        assert_eq!(
            rules.last().unwrap()["trigger"]["url-filter"],
            r"^http://neverssl\.com(:[0-9]+)?/"
        );
    }

    #[test]
    fn fallback_page_escapes() {
        let url = url::Url::parse("http://example.org/?q=<script>").unwrap();
        let page = fallback_page(&url, "<b>");
        assert!(!page.contains("<script>"));
        assert!(page.contains("&lt;b&gt;"));
    }
}
