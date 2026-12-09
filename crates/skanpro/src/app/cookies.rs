//! Pages a server turns away because the cookies sent with them grew too
//! big (D-145): trimmed and loaded again, as little as it takes, once per
//! site per hour.

use super::*;
use skanpro_core::cookie_fix::{Step, Trimmed};

/// A second refusal this soon after the first trim takes the second step.
const AGAIN_WITHIN: Duration = Duration::from_secs(60);
/// After the second step a site is left alone this long: what still fails
/// is not its cookies.
const REST: Duration = Duration::from_secs(3600);

/// What a trim was for.
#[derive(Debug)]
pub struct Asked {
    pub url: String,
    pub step: Step,
}


impl App {
    /// The server answered a tab's page with 400 or 431.
    pub(super) fn refused(&mut self, id: TabId, url: String, status: u16, said: bool) {
        trace::note(&format!("refused\t{status}\t{}", if said { "says why" } else { "says nothing" }));
        if !self.settings.fix_big_cookies || !is_web(&url) {
            return;
        }
        let Some(host) = skanpro_shield::host_of(&url) else { return };
        let now = Instant::now();
        let step = match self.cookie_fixes.get(&host) {
            Some((Step::Light, at)) if now.duration_since(*at) < AGAIN_WITHIN => Step::All,
            Some((_, at)) if now.duration_since(*at) < REST => {
                trace::note("cookie-fix\tleft alone");
                return;
            }
            _ => Step::Light,
        };
        self.cookie_fixes.insert(host, (step, now));
        let Some(ui) = &self.ui else { return };
        let proxy = self.proxy.clone();
        let asked = Asked { url: url.clone(), step };
        ui.host.trim_cookies(id, &url, step, said, Box::new(move |account| {
            let _ = proxy.send_event(UserEvent::CookiesTrimmed(id, asked, account));
        }));
    }

    /// The engine has dropped what it was asked to: the page is loaded
    /// again if the tab still shows it.
    pub(super) fn cookies_trimmed(&mut self, id: TabId, asked: Asked, account: Option<Trimmed>) {
        let step = if asked.step == Step::Light { 1 } else { 2 };
        let Some(account) = account else {
            trace::note(&format!("cookie-fix\t{step}\tunknown"));
            return;
        };
        trace::note(&format!("cookie-fix\t{step}\t{}\t{}\t{}\t{}", account.before, account.after, account.dropped, account.server_only));
        if account.dropped == 0 {
            // Not the cookies: whatever the server disliked, it stays the
            // page's to say.
            return;
        }
        eprintln!(
            "skanpro: a site refused its page for its cookies ({} bytes); {} of them dropped ({} the server's own), {} bytes left",
            account.before, account.dropped, account.server_only, account.after
        );
        let Some(ui) = &self.ui else { return };
        if ui.host.url(id).as_deref() == Some(asked.url.as_str()) {
            ui.host.reload(id);
        }
    }
}
