//! The window's side of the new tab page's picture (D-081, D-082): the
//! setting says which picture, this finds it (on other threads) and tells
//! our pages where it is served.

use super::*;
use crate::wallpaper::{self, Credit, Daily, Kind, News};
use skanpro_core::settings::Wallpaper;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Wallpapers {
    /// The worker that keeps the day's picture, while that is the choice.
    daily: Option<Daily>,
    /// What our pages are told.
    shown: Option<Shown>,
    /// A store theme's picture is being kept: the file is not read
    /// meanwhile (it would be the theme before's).
    keeping_theme: bool,
}

struct Shown {
    kind: Kind,
    /// Where it is served (`/wallpaper/<token>`).
    path: String,
    credit: Option<Credit>,
}

impl App {
    fn wallpaper_dir(&self) -> PathBuf {
        self.dirs.root.join("wallpaper")
    }

    /// Find the picture the setting names (at the start, and when it
    /// changes). An incognito window shows none: its page says what it is.
    pub(super) fn apply_wallpaper(&mut self) {
        let want = if self.incognito { Wallpaper::Off } else { self.settings.wallpaper };
        let kind = match want {
            Wallpaper::Daily => Some(Kind::Daily),
            Wallpaper::Own => Some(Kind::Own),
            Wallpaper::Theme => Some(Kind::Theme),
            Wallpaper::Off => None,
        };
        if self.wallpapers.shown.as_ref().is_some_and(|s| Some(s.kind) != kind) {
            self.wallpapers.shown = None;
            wallpaper::serve(None);
        }
        if kind != Some(Kind::Daily) {
            self.wallpapers.daily = None;
        }
        let proxy = self.proxy.clone();
        let tell = move |news| {
            let _ = proxy.send_event(UserEvent::Wallpaper(news));
        };
        match kind {
            Some(Kind::Daily) if self.wallpapers.daily.is_none() => {
                // A screen bigger than 1920 × 1080 gets Bing's UHD picture.
                let wide = self.ui.as_ref().and_then(|ui| ui.window.current_monitor()).is_some_and(|m| m.size().width > 1920 || m.size().height > 1080);
                let feed = self.args.wallpaper_feed.clone().filter(|f| crate::update::is_loopback(f)).unwrap_or_else(|| wallpaper::feed_for(&self.settings.language));
                trace::note(&format!("wallpaper-on\tdaily\t{}", if wide { "uhd" } else { "1080" }));
                self.wallpapers.daily = Some(Daily::start(self.wallpaper_dir(), feed, wide, tell));
            }
            Some(Kind::Own) if self.wallpapers.shown.is_none() => wallpaper::read_own(self.wallpaper_dir(), tell),
            Some(Kind::Theme) if self.wallpapers.shown.is_none() && !self.wallpapers.keeping_theme => wallpaper::read_theme(self.wallpaper_dir(), tell),
            _ => {}
        }
    }

    /// A store theme was chosen (D-082): its picture (`from`, in its
    /// unpacked package; None if it has none) is kept in the profile, then
    /// shown; the package's folder goes.
    pub(super) fn keep_theme_picture(&mut self, from: Option<PathBuf>, package: PathBuf) {
        self.wallpapers.keeping_theme = true;
        if self.wallpapers.shown.as_ref().is_some_and(|s| s.kind == Kind::Theme) {
            self.wallpapers.shown = None;
            wallpaper::serve(None);
        }
        let proxy = self.proxy.clone();
        wallpaper::keep_theme(self.wallpaper_dir(), from, package, move |news| {
            let _ = proxy.send_event(UserEvent::Wallpaper(news));
        });
    }

    /// The store theme is no longer used: its picture goes too.
    pub(super) fn drop_theme_picture(&mut self) {
        if self.wallpapers.shown.as_ref().is_some_and(|s| s.kind == Kind::Theme) {
            self.wallpapers.shown = None;
            wallpaper::serve(None);
        }
        wallpaper::drop_theme(self.wallpaper_dir());
    }

    pub(super) fn on_wallpaper(&mut self, news: News) {
        match news {
            News::Picture(kind, bytes, credit) => {
                if kind == Kind::Theme {
                    self.wallpapers.keeping_theme = false;
                }
                let wanted = match self.settings.wallpaper {
                    Wallpaper::Daily => kind == Kind::Daily,
                    Wallpaper::Own => kind == Kind::Own,
                    Wallpaper::Theme => kind == Kind::Theme,
                    Wallpaper::Off => false,
                };
                if !wanted || self.incognito {
                    return;
                }
                trace::note(&format!("wallpaper-shown\t{}\t{}", kind.name(), bytes.len()));
                self.show_wallpaper(kind, bytes, credit);
            }
            News::None(kind) => {
                if kind == Kind::Theme {
                    self.wallpapers.keeping_theme = false;
                }
                trace::note(&format!("wallpaper-none\t{}", kind.name()));
            }
            // The picture kept from before stays; the worker tries again.
            News::Failed(_) => {}
        }
    }

    fn show_wallpaper(&mut self, kind: Kind, bytes: Arc<[u8]>, credit: Option<Credit>) {
        let path = wallpaper::serve(Some(bytes)).unwrap_or_default();
        self.wallpapers.shown = Some(Shown { kind, path, credit });
        self.boot_pages();
    }

    /// The settings page made a picture of the file the person chose (a
    /// JPEG as big as the screen at most): it becomes the new tab page's.
    pub(super) fn take_own_wallpaper(&mut self, data: &str) {
        // (The settings page of an incognito window has no such choice.)
        if self.incognito {
            return;
        }
        let bytes: Arc<[u8]> = match wallpaper::from_data_address(data) {
            Ok(bytes) => bytes.into(),
            Err(why) => {
                trace::note(&format!("wallpaper-refused\t{why}"));
                self.boot_pages();
                return;
            }
        };
        trace::note(&format!("wallpaper-chosen\t{}", bytes.len()));
        wallpaper::keep_own(self.wallpaper_dir(), bytes.clone());
        // Shown before the setting changes, so that nothing goes to read
        // the file being written.
        let path = wallpaper::serve(Some(bytes)).unwrap_or_default();
        self.wallpapers.shown = Some(Shown { kind: Kind::Own, path, credit: None });
        let before = self.settings.clone();
        self.settings.wallpaper = Wallpaper::Own;
        self.settings_changed(&before);
        self.boot_pages();
    }

    /// The person chose a picture before (the settings page then offers it
    /// again without asking for a file).
    pub(super) fn has_own_wallpaper(&self) -> bool {
        !self.incognito && wallpaper::own_file(&self.wallpaper_dir()).is_file()
    }

    /// What our pages are told of the picture: where it is, for the day's
    /// its credit, for a store theme's where it goes (as Chrome places it).
    pub(super) fn wallpaper_view(&self) -> Value {
        match &self.wallpapers.shown {
            Some(shown) => {
                let place = if shown.kind == Kind::Theme { self.settings.store_theme.as_ref().and_then(|t| t.picture.as_ref()) } else { None };
                json!({ "kind": shown.kind.name(), "url": shown.path, "credit": shown.credit, "place": place })
            }
            None => Value::Null,
        }
    }
}
