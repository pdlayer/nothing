//! Privacy signals: Global Privacy Control and Do Not Track.
//!
//! When the setting is on, every HTTP request carries `Sec-GPC: 1` and
//! `DNT: 1` (added by the web process extension in web_extension.c), and page
//! scripts see `navigator.globalPrivacyControl === true` and
//! `navigator.doNotTrack === "1"`. Sites decide whether to honour them.

use gtk::{gio, glib, prelude::*};
use webkit6::{UserContentManager, UserScript, WebView, prelude::*};

const EXTENSION: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/libnothing-web-extension.so"));
const MESSAGE: &str = "nothing.privacy-signals";
const SCRIPT: &str = r#"(() => {
  const expose = (name, value) => {
    try {
      Object.defineProperty(Navigator.prototype, name, {
        get() { return value; },
        configurable: true,
        enumerable: true,
      });
    } catch (_) {}
  };
  expose("globalPrivacyControl", true);
  expose("doNotTrack", "1");
})();"#;

/// Installs the web process extension. Call before the first page is
/// created, since only web processes started afterwards load it.
pub fn install(enabled: bool) {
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
    set_default(enabled);
}

/// The state web processes start with.
fn set_default(enabled: bool) {
    if let Some(context) = webkit6::WebContext::default() {
        context.set_web_process_extensions_initialization_user_data(&enabled.to_variant());
    }
}

/// Adds the script that exposes the signals to pages.
pub fn attach(manager: &UserContentManager, enabled: bool) {
    if enabled {
        manager.add_script(&UserScript::new(
            SCRIPT,
            webkit6::UserContentInjectedFrames::AllFrames,
            webkit6::UserScriptInjectionTime::Start,
            &[],
            &[],
        ));
    }
}

/// Switches the headers on or off for running pages and new web processes.
pub fn update(views: &[WebView], enabled: bool) {
    set_default(enabled);
    for view in views {
        let message = webkit6::UserMessage::new(MESSAGE, Some(&enabled.to_variant()));
        view.send_message_to_page(&message, None::<&gio::Cancellable>, |_| ());
    }
}
