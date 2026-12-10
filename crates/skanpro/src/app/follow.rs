//! Following another browser, the window's side (D-113): once it is
//! switched on (in settings or on the import page; SKANPro never asks by
//! itself), the looks at that browser's profile (a few seconds after each
//! start, when the window comes back to the front after a while, every
//! half hour), and what each look brings in: sign-ins into the vault,
//! pages into the history, the bookmarks bar into the pins.
//!
//! A look reads nothing when the profile's files are as they were (their
//! sizes and times), and runs on a thread of its own. Nothing leaves the
//! computer, and the trace gets counts only.

use super::passwords::PwNews;
use super::*;
use skanpro_core::import::{self, follow::State, Taken, What};

/// The first look after the start: late enough not to slow it.
const FIRST_LOOK: Duration = Duration::from_secs(3);
/// Looks while SKANPro runs.
const EVERY: Duration = Duration::from_secs(30 * 60);
/// Coming back to the window looks again when the last look is older
/// (what was just saved in the other browser is here by then).
const ON_FOCUS: Duration = Duration::from_secs(2 * 60);
/// A sign-in gone there is taken out here at the second look without it:
/// that look comes this soon, and reads the files even if they look the
/// same (the other browser may have finished writing them by then).
const SETTLE: Duration = Duration::from_secs(10);

/// What the threads bring back. Its `Debug` names the kind only.
pub enum FollowNews {
    /// The profile's files are as at the last look.
    Same,
    /// A look's harvest: the profile's id, its files' mark, what came out.
    Took(String, u64, Box<Taken>),
    /// The profile followed is not on this computer (any more).
    Gone,
}

impl std::fmt::Debug for FollowNews {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            FollowNews::Same => "Same",
            FollowNews::Took(..) => "Took",
            FollowNews::Gone => "Gone",
        })
    }
}

#[derive(Default)]
pub(super) struct Following {
    /// What was brought, read from its file the first time it is wanted.
    state: Option<State>,
    /// When to look next.
    at: Option<Instant>,
    looking: bool,
    /// When the last look ended.
    last: Option<Instant>,
    /// What the last look brought, for the passwords page.
    report: Option<Value>,
    /// The next look reads everything, whatever the files' stamp says.
    settle: bool,
}

impl App {
    /// The window is up: the first look, when following, comes in a moment.
    pub(super) fn follow_start(&mut self) {
        if !self.incognito && self.settings.passwords.follow {
            self.passwords.follow.at = Some(Instant::now() + FIRST_LOOK);
        }
    }

    pub(super) fn follow_deadline(&self) -> Option<Instant> {
        self.passwords.follow.at
    }

    /// The time for a look has come.
    pub(super) fn follow_due(&mut self) {
        self.passwords.follow.at = None;
        if !self.incognito && !self.passwords.follow.looking && self.settings.passwords.follow {
            self.follow_look();
        }
    }

    /// The window came back to the front.
    pub(super) fn follow_focus(&mut self) {
        let f = &mut self.passwords.follow;
        if self.incognito || !self.settings.passwords.follow || f.looking || f.last.is_some_and(|t| t.elapsed() < ON_FOCUS) || f.last.is_none() {
            return;
        }
        let soon = Instant::now() + Duration::from_secs(1);
        f.at = Some(f.at.map_or(soon, |at| at.min(soon)));
    }

    fn follow_state(&mut self) -> &mut State {
        let path = self.dirs.follow();
        self.passwords.follow.state.get_or_insert_with(|| State::load(&path))
    }

    fn keep_follow_state(&mut self) {
        if self.incognito {
            return;
        }
        let path = self.dirs.follow();
        let bytes = self.follow_state().to_bytes();
        self.writer.write(path, bytes);
    }

    /// Follow this profile (`""`: none) from now on: asked for on the
    /// import page.
    pub(super) fn follow_set(&mut self, id: &str) {
        let before = self.settings.clone();
        self.settings.passwords.follow = !id.is_empty();
        self.settings.passwords.follow_from = id.to_string();
        self.settings_changed(&before);
        // (`apply_settings` looks, or forgets, from here.)
        self.boot_passwords_pages();
    }

    /// The settings changed (on the settings page, or here).
    pub(super) fn follow_settings_changed(&mut self, before: &Settings) {
        let (was, now) = (&before.passwords, &self.settings.passwords);
        if was.follow == now.follow && was.follow_from == now.follow_from {
            return;
        }
        // Only the profile a look chose written down: that look brings it.
        if was.follow && now.follow && was.follow_from.is_empty() && self.passwords.follow.looking {
            return;
        }
        if now.follow {
            // A look now: everything there the first time.
            if was.follow_from != now.follow_from || !was.follow {
                self.passwords.follow.report = None;
            }
            if self.passwords.follow.looking {
                self.passwords.follow.at = Some(Instant::now() + Duration::from_secs(1));
            } else {
                self.follow_look();
            }
        } else {
            trace::note("follow-off");
            if let Some(v) = self.vault() {
                v.unfollow();
            }
            self.keep_vault();
            self.follow_state().set_source("");
            self.keep_follow_state();
            self.passwords.follow.report = None;
            self.passwords.follow.at = None;
        }
    }

    // ----- a look -----

    fn follow_look(&mut self) {
        let want = self.settings.passwords.follow_from.clone();
        let state = self.follow_state().clone();
        // Another profile than the one remembered: everything, afresh.
        let (since, mark) = if state.source == want && !want.is_empty() { (state.since, state.stamp) } else { (0, 0) };
        let mark = if std::mem::take(&mut self.passwords.follow.settle) { 0 } else { mark };
        self.passwords.follow.looking = true;
        self.boot_passwords_pages();
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let env = import::Env::from_system();
            let source = if want.is_empty() { import::pick(&import::find(&env)).cloned() } else { import::find_one(&env, &want) };
            let news = match source {
                None => FollowNews::Gone,
                Some(source) => {
                    let stamp = import::stamp(&source);
                    if stamp == mark && source.id == want {
                        FollowNews::Same
                    } else {
                        let what = What { passwords: true, history: true, bookmarks: true, since };
                        let taken = import::take(&source, what, &platform::SystemKeys, skanpro_core::history::CAP);
                        FollowNews::Took(source.id, stamp, Box::new(taken))
                    }
                }
            };
            let _ = proxy.send_event(UserEvent::Passwords(PwNews::Follow(news)));
        });
    }

    pub(super) fn on_follow_news(&mut self, news: FollowNews) {
        let now = Instant::now();
        match news {
            FollowNews::Same => {
                trace::note("follow-look\tsame");
                self.follow_looked(now);
            }
            FollowNews::Gone => {
                trace::note("follow-look\tgone");
                self.passwords.follow.report = Some(json!({ "gone": true }));
                self.follow_looked(now);
                self.boot_passwords_pages();
            }
            FollowNews::Took(id, stamp, taken) => {
                // Turned off, or another chosen, while it looked.
                let wanted = &self.settings.passwords.follow_from;
                if !self.settings.passwords.follow || (!wanted.is_empty() && *wanted != id) {
                    self.passwords.follow.looking = false;
                    return;
                }
                if wanted.is_empty() {
                    let before = self.settings.clone();
                    self.settings.passwords.follow_from = id.clone();
                    self.settings_changed(&before);
                }
                let waiting = self.follow_took(&id, stamp, *taken);
                self.follow_looked(now);
                if waiting > 0 {
                    let f = &mut self.passwords.follow;
                    f.settle = true;
                    let soon = now + SETTLE;
                    f.at = Some(f.at.map_or(soon, |at| at.min(soon)));
                }
            }
        }
    }

    fn follow_looked(&mut self, now: Instant) {
        let f = &mut self.passwords.follow;
        f.looking = false;
        f.last = Some(now);
        let next = now + EVERY;
        f.at = Some(f.at.map_or(next, |at| at.min(next)));
        self.boot_passwords_pages();
    }

    /// What a look brought, put where it belongs. Gives how many sign-ins
    /// wait for a second look to be taken out.
    fn follow_took(&mut self, id: &str, stamp: u64, taken: Taken) -> usize {
        let now = now_secs();
        let browser = id.split('/').next().unwrap_or("").to_string();
        self.follow_state().set_source(id);
        let (locked, failed) = (taken.locked, taken.failed);
        let followed = match self.vault() {
            Some(v) => {
                let done = v.follow(id, taken.logins, taken.whole, now);
                for origin in &taken.never {
                    v.set_never(origin, true);
                }
                done
            }
            None => Default::default(),
        };
        self.keep_vault();
        self.follow_state().saw_visits(&taken.visits);
        let visits = if taken.visits.is_empty() { 0 } else { self.history.import(taken.visits) };
        if visits > 0 {
            self.touch();
            self.boot_pages_named("history");
        }
        let bar = match &taken.bar {
            Some(bar) => {
                let mut state = std::mem::take(self.follow_state());
                let done = import::follow::bring_bar(&mut state, &mut self.pins, bar);
                *self.follow_state() = state;
                if done.pinned + done.unpinned > 0 {
                    self.pins_changed();
                    // Kept now, not a second later as a pin pressed by hand:
                    // `follow.json` (written next) says these are pinned,
                    // and a pin it knows of that is missing counts as one
                    // the person took away, never brought back.
                    self.save_pins();
                }
                done
            }
            None => Default::default(),
        };
        self.follow_state().stamp = stamp;
        self.keep_follow_state();
        trace::note(&format!(
            "follow-look\t{browser}\tadded {}\tupdated {}\tremoved {}\twaiting {}\tlocked {locked}\tfailed {failed}\twhole {}\tvisits {visits}\tpinned {}\tunpinned {}",
            followed.merged.added, followed.merged.updated, followed.removed, followed.waiting, taken.whole, bar.pinned, bar.unpinned
        ));
        self.passwords.follow.report = Some(json!({
            "at": now,
            "passwords": followed.merged.added + followed.merged.updated,
            "removed": followed.removed,
            "locked": locked,
            "visits": visits,
            "pinned": bar.pinned,
        }));
        followed.waiting
    }

    /// For the passwords page: what is followed, and how the last look went.
    pub(super) fn follow_view(&self) -> Value {
        let s = &self.settings.passwords;
        json!({
            "on": s.follow,
            "from": s.follow_from,
            "looking": self.passwords.follow.looking,
            "report": self.passwords.follow.report,
        })
    }
}
