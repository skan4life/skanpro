//! Platform-independent logic for SKANPro: settings, text catalogs, the
//! address bar's parsing rules, the tab strip, what a click asks for, when a
//! video goes into the mini player, when tabs out of sight nap or sleep, dock layout, spring physics, history, site icons,
//! downloads and session files, the thread that writes them, how much of a site's cookies to drop when a server refuses them, and how big pages are shown. Nothing here touches a window or a webview,
//! so everything is unit-tested.

pub mod clicks;
pub mod clock;
pub mod cookie_fix;
pub mod csv;
pub mod dock;
pub mod downloads;
pub mod history;
pub mod i18n;
pub mod import;
pub mod mascot;
pub mod mini;
pub mod naps;
pub mod omnibox;
pub mod paths;
pub mod pins;
pub mod session;
pub mod settings;
pub mod site_icons;
pub mod spring;
pub mod sqlite;
pub mod suggest;
pub mod tabs;
pub mod vault;
pub mod writer;
pub mod zoom;

pub use tabs::TabId;
