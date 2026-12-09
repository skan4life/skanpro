//! The window's side of updates (D-078): what the updater says reaches the
//! top bar's button and the settings page, and the button (or the page's)
//! puts the new version in place and starts it.

use super::*;
use crate::update::{self, News, Updater};

/// The updater, if this copy keeps itself up to date: one the installer
/// put in place (the `portable` marker beside it says so), or any copy told
/// of a feed. Never an incognito window: the browser it came from looks.
pub(super) fn start(args: &Args, incognito: bool, proxy: EventLoopProxy<UserEvent>) -> Option<Updater> {
    if incognito {
        return None;
    }
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    if args.update_feed.is_none() && (args.no_updates || !dir.join("portable").is_file()) {
        return None;
    }
    let source = match update::Source::new(args.update_feed.clone(), args.update_key.clone()) {
        Ok(source) => source,
        Err(why) => {
            eprintln!("skanpro: {why}");
            trace::note(&format!("updates-off\t{why}"));
            return None;
        }
    };
    trace::note("updates-on");
    Some(Updater::start(dir, source, move |news| {
        let _ = proxy.send_event(UserEvent::Update(news));
    }))
}

impl App {
    pub(super) fn on_update(&mut self, news: News) {
        let button = match &news {
            News::Ready(_) => Some(Some(self.i18n.t("update.button"))),
            // The feed went back to this version: what was ready is gone.
            News::Latest => Some(None),
            _ => None,
        };
        if let (Some(label), Some(ui)) = (button, &mut self.ui) {
            ui.shell.set_update(label.as_deref());
            self.paint(false);
        }
        // A look that came to nothing does not hide an update that is
        // ready: it was checked when it came, and it is still there.
        let keep = matches!(self.update_news, Some(News::Ready(_))) && matches!(news, News::Looking | News::Failed(_));
        if !keep {
            self.update_news = Some(news);
        }
        self.tell_settings_pages();
    }

    /// What the settings page shows of updates.
    pub(super) fn update_view(&self) -> Value {
        let (state, version, pct) = match &self.update_news {
            None => ("idle", "", 0),
            Some(News::Looking) => ("looking", "", 0),
            Some(News::Latest) => ("latest", "", 0),
            Some(News::Fetching { version, done, size }) => ("fetching", version.as_str(), (done * 100).checked_div(*size).unwrap_or(0)),
            Some(News::Ready(version)) => ("ready", version.as_str(), 100),
            Some(News::Failed(_)) => ("failed", "", 0),
        };
        json!({ "on": self.updater.is_some(), "state": state, "version": version, "pct": pct, "current": update::VERSION })
    }

    /// Every tab showing the settings page hears the news.
    fn tell_settings_pages(&self) {
        let Some(ui) = &self.ui else { return };
        let data = self.update_view();
        for tab in self.tabs.tabs().iter().filter(|t| omnibox::internal_page(&t.url) == Some("settings")) {
            ui.host.eval(tab.id, &format!("if (location.protocol === 'skanpro:' || location.origin === 'https://skanpro.localhost') window.__skanproUpdate && window.__skanproUpdate({data});"));
        }
    }

    /// The settings page's button: look now.
    pub(super) fn look_for_update(&mut self) {
        if let Some(updater) = &self.updater {
            updater.look();
        }
    }

    /// The update button: the new version takes this one's place, and this
    /// one closes as it always does, writing down the tabs the new one
    /// opens again. Should anything fail, everything stays as it was.
    pub(super) fn apply_update(&mut self, el: &ActiveEventLoop) {
        if self.updater.is_none() {
            return;
        }
        let applied = std::env::current_exe().map_err(|e| e.to_string()).and_then(|exe| update::apply(&exe, &update::relaunch_args(&self.args.kept)));
        match applied {
            Ok(applied) => {
                trace::note(&format!("update-applied\t{}\t{}", applied.version, if applied.shield_later { "shield-later" } else { "shield-swapped" }));
                self.quit(el);
            }
            Err(why) => {
                trace::note(&format!("update-not-applied\t{why}"));
                eprintln!("skanpro: the update could not be put in place: {why}");
                self.update_news = Some(News::Failed(why));
                if let Some(ui) = &mut self.ui {
                    ui.shell.set_update(None);
                }
                self.tell_settings_pages();
                self.paint(false);
            }
        }
    }
}
