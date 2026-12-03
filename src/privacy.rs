//! Privacy signals: Global Privacy Control and Do Not Track.
//!
//! The two are separate settings. GPC (`Sec-GPC: 1`,
//! `navigator.globalPrivacyControl`) is the current standard and is legally
//! meaningful in some places. DNT (`DNT: 1`, `navigator.doNotTrack`) is
//! deprecated; few browsers still send it, so it mostly makes a browser
//! easier to fingerprint, and it is off unless the user turns it on.
//! Headers are added by the web process extension in web_extension.c.

use gtk::{gio, glib, prelude::*};
use serde::{Deserialize, Serialize};
use webkit6::{UserContentManager, UserScript, WebView, prelude::*};

const EXTENSION: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/libnothing-web-extension.so"));
const MESSAGE: &str = "nothing.privacy-signals";

/// How cookies and cross-site tracking are handled.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
pub enum CookiePolicy {
    /// Accept all cookies and turn off tracking prevention.
    AllowAll,
    /// Block third-party cookies and turn on WebKit's Intelligent Tracking
    /// Prevention, which also limits first-party storage of known trackers.
    #[default]
    BlockTrackers,
    /// Accept no cookies at all. Most sign-ins stop working.
    BlockAll,
}

impl CookiePolicy {
    pub const ALL: [Self; 3] = [Self::AllowAll, Self::BlockTrackers, Self::BlockAll];

    pub fn label(self) -> &'static str {
        match self {
            Self::AllowAll => "Allow all",
            Self::BlockTrackers => "Block trackers",
            Self::BlockAll => "Block all",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::AllowAll => {
                "Sites and the services they embed can set cookies and follow you across sites."
            }
            Self::BlockTrackers => {
                "Blocks third-party cookies and turns on Intelligent Tracking Prevention, which also limits the data known trackers keep in your browser."
            }
            Self::BlockAll => {
                "Sites cannot keep any cookies, so most sign-ins and saved settings stop working."
            }
        }
    }

    pub fn apply(self, session: &webkit6::NetworkSession) {
        session.set_itp_enabled(self != Self::AllowAll);
        if let Some(cookies) = session.cookie_manager() {
            cookies.set_accept_policy(match self {
                Self::AllowAll => webkit6::CookieAcceptPolicy::Always,
                Self::BlockTrackers => webkit6::CookieAcceptPolicy::NoThirdParty,
                Self::BlockAll => webkit6::CookieAcceptPolicy::Never,
            });
        }
    }
}

/// Which signals to send.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Signals {
    pub gpc: bool,
    pub dnt: bool,
}

impl Signals {
    fn to_variant(self) -> glib::Variant {
        (self.gpc, self.dnt).to_variant()
    }

    fn script(self) -> Option<String> {
        let mut exposed = Vec::new();
        if self.gpc {
            exposed.push(r#"expose("globalPrivacyControl", true);"#);
        }
        if self.dnt {
            exposed.push(r#"expose("doNotTrack", "1");"#);
        }
        if exposed.is_empty() {
            return None;
        }
        Some(format!(
            r#"(() => {{
  const expose = (name, value) => {{
    try {{
      Object.defineProperty(Navigator.prototype, name, {{
        get() {{ return value; }},
        configurable: true,
        enumerable: true,
      }});
    }} catch (_) {{}}
  }};
  {}
}})();"#,
            exposed.join("\n  ")
        ))
    }
}

/// Installs the web process extension. Call before the first page is
/// created, since only web processes started afterwards load it.
pub fn install(signals: Signals) {
    let Some(context) = webkit6::WebContext::default() else {
        return;
    };
    let mut hash = glib::Checksum::new(glib::ChecksumType::Sha256).expect("SHA-256");
    hash.update(EXTENSION);
    let directory = glib::user_cache_dir()
        .join("nothing-browser/web-extension")
        .join(&hash.string().expect("digest")[..16]);
    let library = directory.join("libnothing-web-extension.so");
    if !library.exists() {
        let written = std::fs::create_dir_all(&directory).and_then(|()| {
            let file = tempfile::NamedTempFile::new_in(&directory)?;
            std::fs::write(file.path(), EXTENSION)?;
            file.persist(&library)
                .map(|_| ())
                .map_err(|error| error.error)
        });
        if let Err(error) = written {
            eprintln!("Privacy signals unavailable: {error}");
            return;
        }
    }
    if let Some(directory) = directory.to_str() {
        context.set_web_process_extensions_directory(directory);
    }
    set_default(signals);
}

/// The state web processes start with.
fn set_default(signals: Signals) {
    if let Some(context) = webkit6::WebContext::default() {
        context.set_web_process_extensions_initialization_user_data(&signals.to_variant());
    }
}

/// Adds the script that exposes the enabled signals to pages.
pub fn attach(manager: &UserContentManager, signals: Signals) {
    if let Some(script) = signals.script() {
        manager.add_script(&UserScript::new(
            &script,
            webkit6::UserContentInjectedFrames::AllFrames,
            webkit6::UserScriptInjectionTime::Start,
            &[],
            &[],
        ));
    }
}

/// Applies a change to running pages and to new web processes.
pub fn update(views: &[WebView], signals: Signals) {
    set_default(signals);
    for view in views {
        let message = webkit6::UserMessage::new(MESSAGE, Some(&signals.to_variant()));
        view.send_message_to_page(&message, None::<&gio::Cancellable>, |_| ());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_expose_only_enabled_signals() {
        assert!(Signals::default().script().is_none());
        let gpc = Signals {
            gpc: true,
            dnt: false,
        }
        .script()
        .unwrap();
        assert!(gpc.contains("globalPrivacyControl"));
        assert!(!gpc.contains("doNotTrack"));
        let dnt = Signals {
            gpc: false,
            dnt: true,
        }
        .script()
        .unwrap();
        assert!(dnt.contains("doNotTrack"));
        assert!(!dnt.contains("globalPrivacyControl"));
    }
}
