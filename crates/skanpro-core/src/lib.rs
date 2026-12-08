//! Platform-independent logic for SKANPro: settings, text catalogs, the
//! address bar's parsing rules, the tab strip, what a click asks for, dock
//! layout, spring physics, history and session files. Nothing here touches a window or a webview,
//! so everything is unit-tested.

pub mod clicks;
pub mod dock;
pub mod history;
pub mod i18n;
pub mod omnibox;
pub mod paths;
pub mod session;
pub mod settings;
pub mod spring;
pub mod tabs;

pub use tabs::TabId;
