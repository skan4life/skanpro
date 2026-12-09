//! Shield: SKANPro's blocker for advertisements and trackers.
//!
//! Nothing here touches a window or a webview. The app asks three
//! questions (`engine::Shield`), keeps the lists fresh (`update`), and
//! writes down what went wrong (`diag`). `consent` answers cookie boxes.

pub mod catalog;
pub mod consent;
pub mod diag;
pub mod engine;
pub mod page;
pub mod preprocess;
pub mod store;
pub mod update;

pub use engine::{host_of, Kind, Shield, Source, Verdict};
pub use page::{hide_script, is_youtube, Page};
pub use preprocess::Target;
