//! YouTube ad blocking. YouTube serves ads from its own servers inside the
//! same player data as the video, so the network filters cannot remove them
//! without breaking playback. A page script (youtube.js) strips the ad
//! fields from the player data before the player reads them and skips any
//! ad that still starts; a style sheet (youtube.css) hides the ad slots in
//! the page and the feeds. Both follow the ad blocker switch and its site
//! exceptions.

use webkit6::{
    UserContentInjectedFrames, UserContentManager, UserScript, UserScriptInjectionTime,
    UserStyleLevel, UserStyleSheet,
};

const SITES: [&str; 2] = ["https://*.youtube.com/*", "https://youtube.com/*"];

/// Hosts whose exception in the ad blocker turns this off.
pub const HOSTS: [&str; 3] = ["youtube.com", "www.youtube.com", "m.youtube.com"];

pub fn attach(manager: &UserContentManager) {
    manager.add_script(&UserScript::new(
        include_str!("youtube.js"),
        UserContentInjectedFrames::TopFrame,
        UserScriptInjectionTime::Start,
        &SITES,
        &[],
    ));
    manager.add_style_sheet(&UserStyleSheet::new(
        include_str!("youtube.css"),
        UserContentInjectedFrames::TopFrame,
        UserStyleLevel::User,
        &SITES,
        &[],
    ));
}
