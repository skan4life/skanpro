//! Shield inside the browser.
//!
//! The filter engine is built, and kept fresh, on a thread of its own
//! (`Worker`). The web engine's callbacks need their answers on the spot,
//! on the main thread: may this request go out, what does this site get
//! inside its pages (`Runtime`). What one view has registered and counted
//! lives with the view (`ViewShield`).
//!
//! The filtering itself is `skanpro-shield`; nothing here knows what a
//! filter looks like.

use serde_json::{json, Value};
use skanpro_core::omnibox;
use skanpro_core::settings::ShieldSettings;
use skanpro_shield::catalog::{self, List};
use skanpro_shield::diag::Diagnostics;
use skanpro_shield::store::{Stats, Store};
use skanpro_shield::update::{self, Fetch, Http};
use skanpro_shield::{hide_script, host_of, is_youtube, Kind, Shield, Target, Verdict};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The first look for newer lists waits this long after the start, so that
/// it does not compete with the pages being restored.
const FIRST_CHECK_SECS: u64 = 30;
/// Never look more often than this, whatever the bookkeeping says.
const MIN_SLEEP_SECS: u64 = 60;
const MAX_SLEEP_SECS: u64 = 6 * 3600;
/// An advertisement that got through makes the quick fixes worth fetching
/// out of turn, but not over and over.
const QUICK_FIXES_GAP_SECS: u64 = 600;
const QUICK_FIXES: &str = "ublock-quick-fixes";
/// The very first page waits for the first engine, but not longer than
/// this after the browser started.
const FIRST_WAIT: Duration = Duration::from_millis(2000);
/// Scripts registered with one view at a time. The web engine runs each of
/// them in every document of the view (each ends at once where it does not
/// belong), so the list is kept short: the page and the frames used last.
const MAX_SCRIPTS: usize = 8;
/// Notes a minute that pages can cause in the diagnostics log.
const PAGE_NOTES_PER_MINUTE: u32 = 20;
/// Entries of the diagnostics log shown on the settings page.
const LOG_SHOWN: usize = 40;
/// A worker's request may be shown to more than one view, the web engine's
/// makers say (WebView2 158 has only been seen to show it to one): within
/// this time the same address is the same request and counts once.
const SAME_REQUEST: Duration = Duration::from_millis(250);

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// The host of a web page. The browser's own pages are none, although on
/// Windows their addresses look like any other.
fn web_host(url: &str) -> Option<String> {
    if omnibox::is_internal(url) {
        return None;
    }
    host_of(url)
}

/// Shield's data pack (`tools/shield-pack`): beside the program when
/// installed, in the build folder during development.
pub fn find_pack() -> Option<PathBuf> {
    let has = |dir: &PathBuf| dir.join("resources.json").is_file();
    if let Some(dir) = std::env::var_os("SKANPRO_SHIELD_PACK") {
        return Some(PathBuf::from(dir)).filter(has);
    }
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    [dir.join("shield"), dir.join("../Resources/shield"), dir.join("../shield-pack"), dir.join("../../shield-pack")].into_iter().find(has)
}

fn fingerprint(text: &str) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// A host as the list of paused sites keeps it.
pub fn site_of(host: &str) -> String {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    host.strip_prefix("www.").map(str::to_string).unwrap_or(host)
}

// ----- the worker -----

/// What the main thread asks of the worker.
enum Order {
    /// The settings changed: is Shield on, and which groups of lists.
    Use { on: bool, lists: BTreeMap<String, bool> },
    /// Look for newer copies of every list now.
    Refresh,
    /// An advertisement got through on YouTube.
    QuickFixes,
    /// An engine nobody uses any more. Taking one apart takes a moment
    /// that the main thread does not have.
    Discard(Box<Shield>),
    Stop,
}

/// What the worker tells the main thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum News {
    /// A new engine is waiting to be picked up.
    Engine,
    /// The lists were looked after: so many arrived new, so many could
    /// not be fetched. The settings page may have news to show.
    Checked { changed: usize, failed: usize },
}

/// An engine and what building it took.
struct Built {
    shield: Shield,
    millis: f64,
    /// Lists it was built from (the person's own filters count as one).
    lists: usize,
    /// Lists in use that are not on this computer yet.
    missing: usize,
}

/// What `Runtime::adopt` tells about a new engine, for the trace.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Adopted {
    pub millis: f64,
    pub lists: usize,
    pub missing: usize,
}

struct Worker {
    store: Store,
    log: Diagnostics,
    /// Without one the worker never goes to the network (`--no-updates`).
    fetch: Option<Box<dyn Fetch>>,
    on: bool,
    lists: BTreeMap<String, bool>,
    /// The engine handed over last matches the settings and what is on disk.
    built: bool,
    /// Unix seconds before which no list is looked for; set at the first
    /// build.
    first_check: Option<u64>,
    /// Unix seconds when the quick fixes were last fetched out of turn.
    quick_fixes: u64,
    engines: Sender<Built>,
    wake: Box<dyn Fn(News)>,
}

impl Worker {
    fn in_use(&self) -> Vec<&'static List> {
        catalog::enabled(&self.lists)
    }

    fn build(&mut self, now: u64) {
        let began = Instant::now();
        let (sources, missing) = self.store.sources(&catalog::in_use(&self.lists));
        let lists = sources.len();
        let resources = self.store.resources();
        let mut shield = Shield::build(sources, resources.as_deref(), Target::current());
        for problem in &shield.problems {
            self.log.note("build", "", problem);
        }
        // What answers cookie boxes travels with the engine (D-143).
        match self.store.consent().map(|(engine, rules)| skanpro_shield::consent::Consent::load(engine, &rules)) {
            Some(Ok(consent)) => {
                if !consent.code_mismatch.is_empty() {
                    self.log.note("build", "", &format!("the cookie-box engine's own rules changed: {}", consent.code_mismatch.join(" ")));
                }
                shield.consent = Some(consent);
            }
            Some(Err(e)) => self.log.note("build", "", &e),
            None => self.log.note("build", "", "no cookie-box engine in the data pack: cookie boxes are not answered"),
        }
        if self.first_check.is_none() {
            // Lists that are not here at all cannot wait.
            self.first_check = Some(if missing.is_empty() { now + FIRST_CHECK_SECS } else { now });
        }
        self.built = true;
        let built = Built { shield, millis: began.elapsed().as_secs_f64() * 1000.0, lists, missing: missing.len() };
        if self.engines.send(built).is_ok() {
            (self.wake)(News::Engine);
        }
    }

    /// Look for newer lists (`only`: just that one; `all`: also those not
    /// due yet). What changed goes into the next engine.
    fn check(&mut self, now: u64, only: Option<&'static str>, all: bool) {
        let Some(fetch) = &self.fetch else {
            // Whoever asked still gets an answer.
            (self.wake)(News::Checked { changed: 0, failed: 0 });
            return;
        };
        let mut lists = self.in_use();
        if let Some(id) = only {
            lists.retain(|list| list.id == id);
        }
        let outcome = update::refresh(&self.store, fetch.as_ref(), &lists, now, all);
        for (id, error) in &outcome.failed {
            self.log.note("fetch-failed", "", &format!("{id}: {error}"));
        }
        if !outcome.changed.is_empty() {
            self.built = false;
        }
        (self.wake)(News::Checked { changed: outcome.changed.len(), failed: outcome.failed.len() });
    }

    /// How long until there is something to do without being asked.
    /// `None`: never.
    fn wait(&self, now: u64) -> Option<Duration> {
        if !self.on || self.fetch.is_none() {
            return None;
        }
        let first = self.first_check.unwrap_or(now);
        if now < first {
            return Some(Duration::from_secs(first - now));
        }
        let due = update::next_due(&self.store, &self.in_use(), now);
        // Right after the start a list may be due at once; later a list
        // that is always due means something is wrong with the bookkeeping.
        let floor = if now < first + MIN_SLEEP_SECS { 0 } else { MIN_SLEEP_SECS };
        Some(Duration::from_secs(due.clamp(floor, MAX_SLEEP_SECS)))
    }

    /// `false`: time to stop.
    fn handle(&mut self, order: Order, now: u64) -> bool {
        match order {
            Order::Use { on, lists } => {
                if (on && !self.on) || lists != self.lists {
                    self.built = false;
                }
                self.on = on;
                self.lists = lists;
            }
            Order::Refresh => self.check(now, None, true),
            Order::QuickFixes => {
                if now.saturating_sub(self.quick_fixes) >= QUICK_FIXES_GAP_SECS {
                    self.quick_fixes = now;
                    self.check(now, Some(QUICK_FIXES), true);
                }
            }
            Order::Discard(shield) => drop(shield),
            Order::Stop => return false,
        }
        true
    }

    fn run(mut self, orders: Receiver<Order>) {
        loop {
            if self.on && !self.built {
                self.build(now_secs());
            }
            let order = match self.wait(now_secs()) {
                Some(wait) => orders.recv_timeout(wait),
                None => orders.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match order {
                Ok(order) => {
                    if !self.handle(order, now_secs()) {
                        return;
                    }
                }
                Err(RecvTimeoutError::Timeout) => self.check(now_secs(), None, false),
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

// ----- one view -----

/// The page a view shows, as far as Shield cares.
#[derive(Default)]
struct Document {
    url: String,
    /// Empty when it is not a web page.
    host: String,
}

struct Entry<Id> {
    host: String,
    id: Id,
    /// Tells one script for a site from another (`Page::stamp`).
    stamp: u64,
    /// Classes and ids the general rules must leave alone on this site.
    exceptions: HashSet<String>,
    generic: bool,
    used: u64,
}

/// What Shield keeps for one view. `Id` is what the web engine hands back
/// for a registered script.
pub struct ViewShield<Id> {
    document: RefCell<Document>,
    blocked: Cell<u32>,
    /// The app has been told that the count moved and has not looked yet.
    told: Cell<bool>,
    scripts: RefCell<Vec<Entry<Id>>>,
    /// The runtime's generation when `scripts` was last brought up to date.
    generation: Cell<u64>,
    clock: Cell<u64>,
    /// The document shown was looked at for cookie boxes of one site
    /// (`Some(false)`), or got the engine that answers them (`Some(true)`).
    consent: Cell<Option<bool>>,
    /// The document shown before this one and what was kept out of it,
    /// until the app takes it (D-096): a page the engine kept whole (in
    /// WebKit's back/forward cache) comes back without a request, so its
    /// count must come back from here.
    left: RefCell<Option<(String, u32)>>,
}

impl<Id> Default for ViewShield<Id> {
    fn default() -> Self {
        Self {
            document: RefCell::default(),
            blocked: Cell::new(0),
            told: Cell::new(false),
            scripts: RefCell::new(Vec::new()),
            generation: Cell::new(0),
            clock: Cell::new(0),
            consent: Cell::new(None),
            left: RefCell::new(None),
        }
    }
}

impl<Id> ViewShield<Id> {
    /// The view shows a new document.
    pub fn committed(&self, url: &str) {
        let before = std::mem::replace(&mut *self.document.borrow_mut(), Document { url: url.to_string(), host: web_host(url).unwrap_or_default() });
        *self.left.borrow_mut() = Some((before.url, self.blocked.replace(0)));
        self.consent.set(None);
    }

    /// The document shown before the one now, and how many requests were
    /// kept out of it; once.
    pub fn left(&self) -> Option<(String, u32)> {
        self.left.borrow_mut().take()
    }

    /// The document shown came back whole from the engine's back/forward
    /// cache (D-096): `count` were kept out of it before it was left. The
    /// count now, with anything kept out since it came back.
    pub fn kept(&self, count: u32) -> u32 {
        let now = self.blocked.get().saturating_add(count);
        self.blocked.set(now);
        now
    }

    /// Something was just blocked: should the app be told? Once per look
    /// is enough, however many requests a page fires.
    pub fn tell(&self) -> bool {
        !self.told.replace(true)
    }

    /// Requests blocked for the document shown. The app looks here when it
    /// was told.
    pub fn blocked(&self) -> u32 {
        self.told.set(false);
        self.blocked.get()
    }

    /// Hosts with a script registered.
    #[cfg(test)]
    fn hosts(&self) -> Vec<String> {
        self.scripts.borrow().iter().map(|entry| entry.host.clone()).collect()
    }
}

// ----- the main thread's side -----

pub struct Runtime {
    store: Store,
    log: Diagnostics,
    orders: Sender<Order>,
    incoming: Receiver<Built>,
    engine: RefCell<Option<Rc<Shield>>>,
    /// What the newest engine took to build, until `adopt` reports it.
    news: Cell<Option<Adopted>>,
    on: Cell<bool>,
    guard: Cell<bool>,
    /// Cookie boxes are answered (D-143).
    accept_cookies: Cell<bool>,
    paused: RefCell<Vec<String>>,
    /// Goes up whenever what pages get may have changed: another engine,
    /// other settings. What a view registered under an older number is
    /// stale.
    generation: Cell<u64>,
    /// Until when the first page may be held back for the first engine.
    patience: Cell<Option<Instant>>,
    /// How long a page was in fact held back, until the app asks.
    waited: Cell<Option<Duration>>,
    stats: Cell<Stats>,
    unsaved: Cell<bool>,
    /// `(minute, notes in it)` that pages have caused.
    page_notes: Cell<(u64, u32)>,
    /// The worker request counted last: its address (hashed) and when.
    counted: Cell<Option<(u64, Instant)>>,
    /// When the lists in use were checked (`checked`), until news or other
    /// settings: SKANFkinAD's panel asks for it often, and it is a file.
    checked: Cell<Option<u64>>,
}

impl Runtime {
    /// Start Shield: the worker begins building the engine at once.
    /// `dir` is Shield's folder in the profile, `pack` the data pack,
    /// `updates` whether the lists may be fetched, `wake` how the main
    /// thread hears that there is news (called on the worker's thread).
    pub fn start(dir: PathBuf, pack: Option<PathBuf>, settings: &ShieldSettings, updates: bool, wake: impl Fn(News) + Send + 'static) -> Rc<Self> {
        let store = Store::new(dir, pack);
        let log = Diagnostics::new(store.log_path(), settings.diagnostics);
        let (orders, inbox) = channel();
        let (engines, incoming) = channel();
        let worker = (store.clone(), log.clone(), settings.enabled, settings.lists.clone());
        let spawned = std::thread::Builder::new().name("shield".into()).spawn(move || {
            let (store, log, on, lists) = worker;
            let fetch = updates.then(|| Box::new(Http::new()) as Box<dyn Fetch>);
            Worker { store, log, fetch, on, lists, built: false, first_check: None, quick_fixes: 0, engines, wake: Box::new(wake) }.run(inbox);
        });
        if let Err(e) = spawned {
            eprintln!("skanpro: Shield could not start: {e}");
        }
        let runtime = Self::assemble(store, log, orders, incoming, settings);
        if settings.enabled {
            runtime.patience.set(Some(Instant::now() + FIRST_WAIT));
        }
        Rc::new(runtime)
    }

    fn assemble(store: Store, log: Diagnostics, orders: Sender<Order>, incoming: Receiver<Built>, settings: &ShieldSettings) -> Self {
        let stats = store.stats();
        Self {
            store,
            log,
            orders,
            incoming,
            engine: RefCell::new(None),
            news: Cell::new(None),
            on: Cell::new(settings.enabled),
            guard: Cell::new(settings.youtube_guard),
            accept_cookies: Cell::new(settings.accept_cookies),
            paused: RefCell::new(settings.allowlist.iter().map(|host| site_of(host)).filter(|host| !host.is_empty()).collect()),
            generation: Cell::new(1),
            patience: Cell::new(None),
            waited: Cell::new(None),
            stats: Cell::new(stats),
            unsaved: Cell::new(false),
            page_notes: Cell::new((0, 0)),
            counted: Cell::new(None),
            checked: Cell::new(None),
        }
    }

    fn bump(&self) {
        self.generation.set(self.generation.get() + 1);
    }

    /// Hand an engine nobody else holds to the worker to take apart.
    fn discard(&self, engine: Option<Rc<Shield>>) {
        if let Some(shield) = engine.and_then(Rc::into_inner) {
            let _ = self.orders.send(Order::Discard(Box::new(shield)));
        }
    }

    /// The engine to ask, if Shield is on and has one. Picks up a newer
    /// one when the worker has finished it.
    fn engine(&self) -> Option<Rc<Shield>> {
        if !self.on.get() {
            return None;
        }
        let mut newest = None;
        while let Ok(built) = self.incoming.try_recv() {
            newest = Some(built);
        }
        if newest.is_none() && self.engine.borrow().is_none() {
            // The browser has only just started and a page is already
            // asking. The engine is a moment away: better to hold the page
            // for that moment than to show it with its advertisements.
            if let Some(until) = self.patience.take() {
                let began = Instant::now();
                let left = until.saturating_duration_since(began);
                if !left.is_zero() {
                    newest = self.incoming.recv_timeout(left).ok();
                    self.waited.set(Some(began.elapsed()));
                }
            }
        }
        if let Some(built) = newest {
            self.patience.set(None);
            self.news.set(Some(Adopted { millis: built.millis, lists: built.lists, missing: built.missing }));
            let old = self.engine.borrow_mut().replace(Rc::new(built.shield));
            self.discard(old);
            self.bump();
        }
        self.engine.borrow().clone()
    }

    /// The worker said an engine is ready: take it. Tells what it took to
    /// build, once per engine.
    pub fn adopt(&self) -> Option<Adopted> {
        self.engine();
        self.news.take()
    }

    /// How long the first page was held back for the first engine, if it
    /// was (asked once, for the trace).
    pub fn waited(&self) -> Option<Duration> {
        self.waited.take()
    }

    /// The settings as they are now.
    pub fn apply(&self, settings: &ShieldSettings) {
        let paused: Vec<String> = settings.allowlist.iter().map(|host| site_of(host)).filter(|host| !host.is_empty()).collect();
        let changed = self.on.get() != settings.enabled || self.guard.get() != settings.youtube_guard || *self.paused.borrow() != paused;
        self.on.set(settings.enabled);
        self.guard.set(settings.youtube_guard);
        self.accept_cookies.set(settings.accept_cookies);
        *self.paused.borrow_mut() = paused;
        self.log.set_on(settings.diagnostics);
        self.checked.set(None);
        if !settings.enabled {
            // Its memory goes back; turning Shield on builds it again.
            while self.incoming.try_recv().is_ok() {}
            let old = self.engine.borrow_mut().take();
            self.discard(old);
        }
        if changed {
            self.bump();
        }
        let _ = self.orders.send(Order::Use { on: settings.enabled, lists: settings.lists.clone() });
    }

    #[cfg(test)]
    fn generation(&self) -> u64 {
        self.generation.get()
    }

    fn paused(&self, host: &str) -> bool {
        self.paused.borrow().iter().any(|site| host.strip_suffix(site.as_str()).is_some_and(|rest| rest.is_empty() || rest.ends_with('.')))
    }

    /// What the shield in the top bar shows for the page at `url`: Shield is
    /// on and the page's site is not paused. (The browser's own pages have
    /// nothing to block; there it says whether Shield is on at all.)
    pub fn active_on(&self, url: &str) -> bool {
        self.on.get() && !web_host(url).is_some_and(|host| self.paused(&host))
    }

    /// May the page in `view` ask for `url`?
    pub fn request<Id>(&self, view: &ViewShield<Id>, url: &str, kind: Kind) -> Verdict {
        let Some(engine) = self.engine() else { return Verdict::Allow };
        let verdict = {
            let document = view.document.borrow();
            if document.host.is_empty() || self.paused(&document.host) {
                return Verdict::Allow;
            }
            engine.check(url, &document.url, kind)
        };
        if verdict != Verdict::Allow {
            view.blocked.set(view.blocked.get().saturating_add(1));
            self.count();
        }
        verdict
    }

    /// One more for the total.
    fn count(&self) {
        let mut stats = self.stats.get();
        if stats.since == 0 {
            stats.since = now_secs();
        }
        stats.blocked += 1;
        self.stats.set(stats);
        self.unsaved.set(true);
    }

    /// May a worker (a script a site keeps running behind its pages) ask
    /// for `url`? `site` is the address the request says it comes from. A
    /// worker belongs to no tab, so nothing is added to any page's count.
    /// Should the web engine ask this more than once for one request (once
    /// per view that it tells), the request still counts once.
    pub fn worker_request(&self, url: &str, site: &str, kind: Kind) -> Verdict {
        let Some(engine) = self.engine() else { return Verdict::Allow };
        // Without a sender the request is taken as the site talking to
        // itself: rules against a whole host still apply.
        let from = if web_host(site).is_some() { site } else { url };
        if web_host(from).is_none_or(|host| self.paused(&host)) {
            return Verdict::Allow;
        }
        let verdict = engine.check(url, from, kind);
        if verdict != Verdict::Allow {
            let stamp = fingerprint(url);
            let now = Instant::now();
            if !self.counted.get().is_some_and(|(last, at)| last == stamp && now.duration_since(at) < SAME_REQUEST) {
                self.count();
            }
            self.counted.set(Some((stamp, now)));
        }
        verdict
    }

    /// Take back what `view` registered under settings or an engine that
    /// are no longer the current ones.
    pub fn sweep<Id>(&self, view: &ViewShield<Id>, remove: &dyn Fn(Id)) {
        if view.generation.replace(self.generation.get()) == self.generation.get() {
            return;
        }
        let stale = std::mem::take(&mut *view.scripts.borrow_mut());
        for entry in stale {
            remove(entry.id);
        }
    }

    /// `view` is setting off for `url`: see that the site's script is
    /// registered before the document arrives. `top`: is it the tab itself
    /// that moves, or a frame inside its page (`None` where the engine
    /// does not say). `add` registers a script with the web engine to run
    /// at the start of every document (it is told the site the script is
    /// for, then the script); `remove` takes one back.
    pub fn navigating<Id>(&self, view: &ViewShield<Id>, url: &str, top: Option<bool>, add: &dyn Fn(&str, &str) -> Option<Id>, remove: &dyn Fn(Id)) {
        let engine = self.engine();
        self.sweep(view, remove);
        let (Some(engine), Some(host)) = (engine, web_host(url)) else { return };
        match top {
            // A paused site: nothing for it, nothing for its frames.
            Some(true) if self.paused(&host) => {
                let all = std::mem::take(&mut *view.scripts.borrow_mut());
                for entry in all {
                    remove(entry.id);
                }
                return;
            }
            Some(false) => {
                let document = view.document.borrow();
                if !document.host.is_empty() && (self.paused(&document.host) || engine.check(url, &document.url, Kind::Subdocument) != Verdict::Allow) {
                    // The page is paused, or the frame will not load anyway.
                    return;
                }
            }
            None if self.paused(&host) => return,
            _ => {}
        }
        let Some(page) = engine.page(url, self.guard.get()) else { return };
        let stamp = page.stamp;
        let now = view.clock.get() + 1;
        view.clock.set(now);
        // No borrow is held while the web engine is called.
        let replaced = {
            let mut scripts = view.scripts.borrow_mut();
            match scripts.iter().position(|entry| entry.host == page.host) {
                Some(at) if scripts[at].stamp == stamp => {
                    scripts[at].used = now;
                    return;
                }
                // The same site, but this page of it gets something else.
                Some(at) => Some(scripts.swap_remove(at)),
                None => None,
            }
        };
        if let Some(entry) = replaced {
            remove(entry.id);
        }
        let Some(id) = add(&page.host, &page.script) else {
            self.log.note("script", &page.host, "the web engine did not take the script");
            return;
        };
        let dropped = {
            let mut scripts = view.scripts.borrow_mut();
            scripts.push(Entry { host: page.host, id, stamp, exceptions: page.exceptions, generic: page.generic, used: now });
            let mut dropped = Vec::new();
            while scripts.len() > MAX_SCRIPTS {
                let Some(oldest) = scripts.iter().enumerate().min_by_key(|(_, entry)| entry.used).map(|(at, _)| at) else { break };
                dropped.push(scripts.swap_remove(oldest));
            }
            dropped
        };
        for entry in dropped {
            remove(entry.id);
        }
    }

    /// The host of the page in `view`, if `source` (where a message came
    /// from) is that page and Shield is at work on it.
    fn reporter<Id>(&self, view: &ViewShield<Id>, source: &str) -> Option<String> {
        let document = view.document.borrow();
        let known = !document.host.is_empty() && host_of(source).is_some_and(|host| host == document.host);
        (known && self.on.get() && !self.paused(&document.host)).then(|| document.host.clone())
    }

    /// The page in `view` says which classes and ids it uses. The answer
    /// is script that hides what the lists' general rules name among them.
    pub fn seen<Id>(&self, view: &ViewShield<Id>, source: &str, classes: &[String], ids: &[String]) -> Option<String> {
        let host = self.reporter(view, source)?;
        let engine = self.engine()?;
        let scripts = view.scripts.borrow();
        let entry = scripts.iter().find(|entry| entry.host == host && entry.generic)?;
        hide_script(&engine.generic(classes, ids, &entry.exceptions))
    }

    /// The page in `view` said which classes and ids it uses (as for
    /// `seen`): if they are the marks of a cookie box that the consent
    /// engine knows, or the site has rules of its own, the answer is script
    /// that runs the engine with those rules (D-143). Once per document.
    pub fn consent<Id>(&self, view: &ViewShield<Id>, source: &str, classes: &[String], ids: &[String]) -> Option<(String, usize)> {
        if !self.accept_cookies.get() || view.consent.get() == Some(true) {
            return None;
        }
        self.reporter(view, source)?;
        let engine = self.engine()?;
        let consent = engine.consent.as_ref()?;
        let mut found = consent.found(ids, classes);
        if view.consent.replace(Some(false)).is_none() {
            found.extend(consent.for_site(&view.document.borrow().url));
        }
        if found.is_empty() {
            return None;
        }
        view.consent.set(Some(true));
        Some((consent.script(&found), found.len()))
    }

    /// A frame inside the page in `view` has the document at `url`: if it
    /// is a cookie box that lives in a frame of its own (Sourcepoint's),
    /// the answer is script that answers it there (D-148). The frame's
    /// address is all there is to go by: such a box shows no marks in the
    /// page.
    pub fn frame_consent<Id>(&self, view: &ViewShield<Id>, url: &str) -> Option<String> {
        if !self.accept_cookies.get() || !self.on.get() || !skanpro_shield::consent::is_message_frame(url) {
            return None;
        }
        {
            let document = view.document.borrow();
            if document.host.is_empty() || self.paused(&document.host) {
                return None;
            }
        }
        let engine = self.engine()?;
        Some(engine.consent.as_ref()?.frame_script().to_string())
    }

    /// The consent engine in the page in `view` says that it saw a box
    /// (`done` false) or answered one (`done` true, `ok` whether that
    /// worked). Words from a page: they go into the log only.
    pub fn consent_said<Id>(&self, view: &ViewShield<Id>, source: &str, cmp: &str, done: bool, ok: bool) {
        let Some(host) = self.reporter(view, source) else { return };
        if done && self.page_may_note() {
            let cmp: String = cmp.chars().filter(|c| !c.is_control()).take(100).collect();
            self.log.note("consent", &host, &format!("{cmp}: {}", if ok { "accepted" } else { "could not be answered" }));
        }
    }

    /// May a page cause another note in the log?
    fn page_may_note(&self) -> bool {
        let minute = now_secs() / 60;
        let (at, count) = self.page_notes.get();
        let count = if at == minute { count } else { 0 };
        self.page_notes.set((minute, count + 1));
        count < PAGE_NOTES_PER_MINUTE
    }

    /// The page in `view` says an advertisement got through, or (`what` is
    /// "youtube-wait") that a video stayed held back at its start. Believed
    /// of YouTube only, where our own watch reports it. Either way newer
    /// lists may know better.
    pub fn slip<Id>(&self, view: &ViewShield<Id>, source: &str, what: &str) {
        let Some(host) = self.reporter(view, source).filter(|host| is_youtube(host)) else { return };
        if self.page_may_note() {
            match what {
                "youtube-wait" => self.log.note("wait", &host, "a video stayed held back at its start"),
                _ => self.log.note("slip", &host, "an advertisement started in the player"),
            }
        }
        let _ = self.orders.send(Order::QuickFixes);
    }

    /// Our script in the page in `view` says it failed.
    pub fn page_error<Id>(&self, view: &ViewShield<Id>, source: &str, what: &str) {
        let Some(host) = self.reporter(view, source) else { return };
        if self.page_may_note() {
            self.log.note("page-error", &host, what);
        }
    }

    /// The web engine's own fault (`crate::workers`): a service worker
    /// hung while starting, for this long, and had to be stopped.
    pub fn worker_stopped(&self, script: &str, waited: Duration) {
        if !self.page_may_note() {
            return;
        }
        let script = script.split(['?', '#']).next().unwrap_or_default();
        let detail = format!("{script} was still starting after {:.1} s and was stopped", waited.as_secs_f64());
        self.log.note("worker", &host_of(script).unwrap_or_default(), &detail);
    }

    /// Look for newer lists now.
    pub fn refresh(&self) {
        let _ = self.orders.send(Order::Refresh);
    }

    pub fn clear_log(&self) {
        self.log.clear();
    }

    /// The newest lines of the log, newest first.
    pub fn recent_log(&self, most: usize) -> Vec<skanpro_shield::diag::Entry> {
        self.log.recent(most)
    }

    /// When the lists in use were last checked (Unix seconds; 0: never).
    /// "Checked" means all of them: the list checked longest ago counts.
    pub fn checked(&self, settings: &ShieldSettings) -> u64 {
        if let Some(at) = self.checked.get() {
            return at;
        }
        let state = self.store.state();
        let at = catalog::enabled(&settings.lists).iter().map(|list| state.lists.get(list.id).map_or(0, |s| s.checked)).min().unwrap_or(0);
        self.checked.set(Some(at));
        at
    }

    /// Lists were checked again: what `checked` said is old.
    pub fn forget_checked(&self) {
        self.checked.set(None);
    }

    /// Requests blocked since counting began.
    pub fn total(&self) -> u64 {
        self.stats.get().blocked
    }

    #[cfg(test)]
    fn unsaved(&self) -> bool {
        self.unsaved.get()
    }

    /// The count's file and content if it changed since it was last saved,
    /// for the writer thread (D-142).
    pub fn to_save(&self) -> Option<(std::path::PathBuf, Vec<u8>)> {
        self.unsaved.replace(false).then(|| self.store.stats_file(&self.stats.get()))
    }

    pub fn save(&self) {
        if self.unsaved.replace(false) {
            if let Err(e) = self.store.save_stats(&self.stats.get()) {
                eprintln!("skanpro: could not save Shield's count: {e}");
            }
        }
    }

    /// What the settings page shows about Shield.
    pub fn status(&self, settings: &ShieldSettings) -> Value {
        let checked = self.checked(settings);
        let groups: Vec<Value> = catalog::GROUPS
            .iter()
            .map(|group| json!({ "id": group.id, "on": catalog::group_on(group.id, &settings.lists), "lists": catalog::LISTS.iter().filter(|list| list.group == group.id).count() }))
            .collect();
        json!({
            "groups": groups,
            "checked": checked,
            "ready": self.engine.borrow().is_some(),
            "paused": *self.paused.borrow(),
            "since": self.stats.get().since,
            "log": self.log.recent(LOG_SHOWN),
        })
    }

    pub fn stop(&self) {
        self.save();
        let _ = self.orders.send(Order::Stop);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skanpro_shield::catalog::Format;
    use skanpro_shield::update::Fetched;
    use skanpro_shield::Source;
    use std::sync::atomic::{AtomicU32, Ordering};

    const RULES: &str = "||ads.example^\n||frames.example^$subdocument\nnews.example##.sponsored\n##.ad-banner\nnews.example#@#.ad-banner\n##.promo-box\n";

    fn folder(name: &str) -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("skanpro-app-shield-{}-{name}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// A runtime without a worker, holding an engine made of `RULES`. The
    /// second value is where its orders arrive.
    fn runtime(name: &str, settings: &ShieldSettings) -> (Runtime, Receiver<Order>) {
        let store = Store::new(folder(name), None);
        let log = Diagnostics::new(store.log_path(), true);
        let (orders, inbox) = channel();
        let (engines, incoming) = channel();
        let shield = Shield::build(vec![Source { text: RULES.to_string(), trusted: true, format: Format::Adblock, only: None }], None, Target::Chromium);
        engines.send(Built { shield, millis: 1.0, lists: 1, missing: 0 }).unwrap();
        (Runtime::assemble(store, log, orders, incoming, settings), inbox)
    }

    /// Stands in for the web engine: remembers what is registered.
    #[derive(Default)]
    struct Scripts {
        next: Cell<u32>,
        live: RefCell<Vec<(u32, String)>>,
        refuse: Cell<bool>,
    }

    impl Scripts {
        fn add(&self, site: &str, source: &str) -> Option<u32> {
            if self.refuse.get() {
                return None;
            }
            let id = self.next.get();
            self.next.set(id + 1);
            // The host the script is for is the first thing filled in, and
            // the engine is told the same one (what waits for a script
            // waits for it by that name).
            let host = source.split_once("})(\"").or(source.split_once("(\"")).map_or("?", |(_, rest)| rest.split('"').next().unwrap_or("?"));
            assert_eq!(site, host);
            self.live.borrow_mut().push((id, host.to_string()));
            Some(id)
        }
        fn remove(&self, id: u32) {
            self.live.borrow_mut().retain(|(live, _)| *live != id);
        }
        fn hosts(&self) -> Vec<String> {
            let mut hosts: Vec<String> = self.live.borrow().iter().map(|(_, host)| host.clone()).collect();
            hosts.sort();
            hosts
        }
    }

    fn go(runtime: &Runtime, view: &ViewShield<u32>, scripts: &Scripts, url: &str, top: Option<bool>) {
        runtime.navigating(view, url, top, &|site, source| scripts.add(site, source), &|id| scripts.remove(id));
        if top != Some(false) {
            view.committed(url);
        }
    }

    #[test]
    fn requests_are_judged_for_the_page_in_the_tab() {
        let (runtime, _orders) = runtime("requests", &ShieldSettings::default());
        let view = ViewShield::<u32>::default();
        // Nothing committed yet: the view's first document is on its way.
        assert_eq!(runtime.request(&view, "https://ads.example/a.js", Kind::Script), Verdict::Allow);
        view.committed("https://news.example/story");
        assert_eq!(runtime.request(&view, "https://ads.example/a.js", Kind::Script), Verdict::Block);
        assert_eq!(runtime.request(&view, "https://cdn.example/app.js", Kind::Script), Verdict::Allow);
        assert_eq!(runtime.request(&view, "https://frames.example/x", Kind::Subdocument), Verdict::Block);
        assert_eq!(runtime.request(&view, "https://frames.example/x.png", Kind::Image), Verdict::Allow);
        assert_eq!((view.blocked(), runtime.total()), (2, 2));
        assert!(runtime.unsaved());
        // The app is told once, until it has looked.
        assert!(view.tell());
        assert!(!view.tell());
        view.blocked();
        assert!(view.tell());
        // A new document starts its own count; the total goes on.
        view.committed("https://news.example/other");
        assert_eq!(view.blocked(), 0);
        assert_eq!(runtime.total(), 2);
        // The one left behind is remembered with its count, once (D-096).
        assert_eq!(view.left(), Some(("https://news.example/story".to_string(), 2)));
        assert_eq!(view.left(), None);
        // Back whole from the engine's cache, it has its count again, with
        // what was kept out since it came back; the total does not move.
        assert_eq!(runtime.request(&view, "https://ads.example/a.js", Kind::Script), Verdict::Block);
        assert_eq!(view.kept(2), 3);
        assert_eq!((view.blocked(), runtime.total()), (3, 3));
        // The browser's own pages are left alone.
        view.committed("skanpro://localhost/settings");
        assert_eq!(runtime.request(&view, "https://ads.example/a.js", Kind::Script), Verdict::Allow);
    }

    #[test]
    fn workers_are_judged_by_their_site_and_counted_once() {
        let mut settings = ShieldSettings::default();
        let (runtime, _orders) = runtime("workers", &settings);
        let ad = "https://ads.example/a.js";
        // Three views are told about the one request.
        for _ in 0..3 {
            assert_eq!(runtime.worker_request(ad, "https://news.example/sw.js", Kind::Xhr), Verdict::Block);
        }
        assert_eq!(runtime.total(), 1);
        assert_eq!(runtime.worker_request("https://ads.example/b.js", "", Kind::Xhr), Verdict::Block);
        assert_eq!(runtime.total(), 2);
        assert_eq!(runtime.worker_request("https://cdn.example/app.js", "https://news.example/sw.js", Kind::Script), Verdict::Allow);
        // The same request again, later, is another request.
        runtime.counted.set(runtime.counted.get().map(|(stamp, at)| (stamp, at - SAME_REQUEST)));
        assert_eq!(runtime.worker_request("https://ads.example/b.js", "", Kind::Xhr), Verdict::Block);
        assert_eq!(runtime.total(), 3);
        // A paused site's workers are left alone too.
        settings.allowlist = vec!["news.example".to_string()];
        runtime.apply(&settings);
        assert_eq!(runtime.worker_request(ad, "https://www.news.example/sw.js", Kind::Xhr), Verdict::Allow);
        assert_eq!(runtime.worker_request(ad, "https://blog.example/sw.js", Kind::Xhr), Verdict::Block);
    }

    #[test]
    fn the_count_is_kept_between_runs() {
        let (runtime, _orders) = runtime("count", &ShieldSettings::default());
        let view = ViewShield::<u32>::default();
        view.committed("https://news.example/");
        runtime.request(&view, "https://ads.example/a.js", Kind::Script);
        runtime.save();
        assert!(!runtime.unsaved());
        let stats = runtime.store.stats();
        assert_eq!(stats.blocked, 1);
        assert!(stats.since > 0);
    }

    #[test]
    fn off_and_paused_sites() {
        let mut settings = ShieldSettings::default();
        let (runtime, orders) = runtime("paused", &settings);
        let view = ViewShield::<u32>::default();
        let scripts = Scripts::default();
        go(&runtime, &view, &scripts, "https://www.news.example/", Some(true));
        assert!(runtime.active_on("https://www.news.example/"));
        assert_eq!(runtime.request(&view, "https://ads.example/a.js", Kind::Script), Verdict::Block);
        assert_eq!(scripts.hosts(), ["www.news.example"]);

        // Paused "on this site" means the site, whatever its subdomain.
        settings.allowlist = vec![site_of("WWW.News.Example")];
        assert_eq!(settings.allowlist, ["news.example"]);
        let before = runtime.generation();
        runtime.apply(&settings);
        assert!(runtime.generation() > before);
        assert!(!runtime.active_on("https://www.news.example/"));
        assert!(!runtime.active_on("https://m.news.example/x"));
        assert!(runtime.active_on("https://othernews.example/"));
        // The browser's own pages have nothing to block: there the shield
        // says whether Shield is on at all.
        assert!(runtime.active_on("skanpro://localhost/newtab"));
        assert_eq!(runtime.request(&view, "https://ads.example/a.js", Kind::Script), Verdict::Allow);
        // The tab is loaded again: nothing for the page, nothing for its frames.
        go(&runtime, &view, &scripts, "https://www.news.example/", Some(true));
        go(&runtime, &view, &scripts, "https://video.example/embed", Some(false));
        assert!(scripts.hosts().is_empty(), "{:?}", scripts.hosts());
        // The same frame in a page that is not paused does get its script.
        go(&runtime, &view, &scripts, "https://blog.example/", Some(true));
        go(&runtime, &view, &scripts, "https://www.news.example/embed", Some(false));
        assert_eq!(scripts.hosts(), ["blog.example", "www.news.example"]);

        settings.allowlist.clear();
        settings.enabled = false;
        runtime.apply(&settings);
        assert!(!runtime.active_on("https://blog.example/"));
        assert!(!runtime.active_on("skanpro://localhost/newtab"));
        assert_eq!(runtime.request(&view, "https://ads.example/a.js", Kind::Script), Verdict::Allow);
        // What was registered goes at the next chance.
        runtime.sweep(&view, &|id| scripts.remove(id));
        assert!(scripts.hosts().is_empty());
        // The engine went back to the worker to be taken apart, and the
        // worker heard about each change.
        let seen: Vec<Order> = orders.try_iter().collect();
        assert!(seen.iter().any(|order| matches!(order, Order::Discard(_))));
        assert_eq!(seen.iter().filter(|order| matches!(order, Order::Use { .. })).count(), 2);
        assert!(matches!(seen.last(), Some(Order::Use { on: false, .. })));
    }

    #[test]
    fn a_site_gets_its_script_once() {
        let (runtime, _orders) = runtime("scripts", &ShieldSettings::default());
        let view = ViewShield::<u32>::default();
        let scripts = Scripts::default();
        go(&runtime, &view, &scripts, "https://news.example/a", Some(true));
        go(&runtime, &view, &scripts, "https://news.example/b", Some(true));
        assert_eq!(scripts.next.get(), 1, "the second visit registered nothing new");
        // A frame that will be blocked is not worth a script; others are.
        go(&runtime, &view, &scripts, "https://frames.example/ad", Some(false));
        go(&runtime, &view, &scripts, "https://video.example/embed", Some(false));
        assert_eq!(scripts.hosts(), ["news.example", "video.example"]);
        // Addresses that are no web pages get nothing.
        go(&runtime, &view, &scripts, "about:blank", Some(false));
        go(&runtime, &view, &scripts, "skanpro://localhost/newtab", Some(true));
        assert_eq!(scripts.hosts(), ["news.example", "video.example"]);
        assert_eq!(view.hosts().len(), 2);

        // Only so many at a time: the ones used longest ago go.
        go(&runtime, &view, &scripts, "https://news.example/c", Some(true));
        for n in 0..MAX_SCRIPTS {
            go(&runtime, &view, &scripts, &format!("https://site{n}.example/"), Some(true));
        }
        let hosts = scripts.hosts();
        assert_eq!(hosts.len(), MAX_SCRIPTS);
        assert!(!hosts.contains(&"video.example".to_string()) && !hosts.contains(&"news.example".to_string()), "{hosts:?}");
        assert!(hosts.contains(&format!("site{}.example", MAX_SCRIPTS - 1)));

        // Other settings: everything registered before is stale.
        runtime.apply(&ShieldSettings { youtube_guard: false, ..Default::default() });
        go(&runtime, &view, &scripts, "https://news.example/", Some(true));
        assert_eq!(scripts.hosts(), ["news.example"]);

        // A web engine that refuses is noted, not fatal.
        scripts.refuse.set(true);
        go(&runtime, &view, &scripts, "https://refused.example/", Some(true));
        assert_eq!(scripts.hosts(), ["news.example"]);
        assert!(runtime.log.recent(5).iter().any(|entry| entry.kind == "script" && entry.host == "refused.example"));
    }

    #[test]
    fn general_rules_answer_what_the_page_reports() {
        let (runtime, _orders) = runtime("seen", &ShieldSettings::default());
        let view = ViewShield::<u32>::default();
        let scripts = Scripts::default();
        let words = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        go(&runtime, &view, &scripts, "https://blog.example/", Some(true));
        let answer = runtime.seen(&view, "https://blog.example/post", &words(&["ad-banner", "title", "promo-box"]), &[]).expect("something to hide");
        assert!(answer.contains(".ad-banner") && answer.contains(".promo-box") && !answer.contains("title"), "{answer}");
        assert!(runtime.seen(&view, "https://blog.example/post", &words(&["title"]), &words(&["main"])).is_none());
        // A frame, or anyone else, cannot speak for the page.
        assert!(runtime.seen(&view, "https://evil.example/", &words(&["ad-banner"]), &[]).is_none());
        // The site's own exception holds.
        go(&runtime, &view, &scripts, "https://news.example/", Some(true));
        let answer = runtime.seen(&view, "https://news.example/", &words(&["ad-banner", "promo-box"]), &[]).expect("something to hide");
        assert!(!answer.contains(".ad-banner") && answer.contains(".promo-box"), "{answer}");
    }

    #[test]
    fn a_video_that_stays_held_back_is_noted_apart_from_an_advertisement() {
        let (runtime, orders) = runtime("held", &ShieldSettings::default());
        let view = ViewShield::<u32>::default();
        view.committed("https://www.youtube.com/watch?v=x");
        runtime.slip(&view, "https://www.youtube.com/watch?v=x", "youtube-wait");
        // Newer lists may hold a rule that undoes it.
        assert!(matches!(orders.try_recv(), Ok(Order::QuickFixes)));
        let log = runtime.log.recent(10);
        assert_eq!(log.iter().filter(|entry| entry.kind == "wait" && entry.host == "www.youtube.com").count(), 1, "{log:?}");
        assert_eq!(log.iter().filter(|entry| entry.kind == "slip").count(), 0, "{log:?}");
    }

    #[test]
    fn what_pages_report_goes_to_the_log_within_limits() {
        let (runtime, orders) = runtime("reports", &ShieldSettings::default());
        let view = ViewShield::<u32>::default();
        view.committed("https://news.example/");
        // Only YouTube's player is watched; anyone else saying so is ignored.
        runtime.slip(&view, "https://news.example/", "youtube-ad");
        assert!(orders.try_recv().is_err());
        view.committed("https://www.youtube.com/watch?v=x");
        runtime.slip(&view, "https://evil.example/", "youtube-ad");
        assert!(orders.try_recv().is_err());
        runtime.slip(&view, "https://www.youtube.com/watch?v=x", "youtube-ad");
        assert!(matches!(orders.try_recv(), Ok(Order::QuickFixes)));
        for n in 0..(PAGE_NOTES_PER_MINUTE * 2) {
            runtime.page_error(&view, "https://www.youtube.com/watch?v=x", &format!("failure {n}"));
        }
        let log = runtime.log.recent(1000);
        assert_eq!(log.iter().filter(|entry| entry.kind == "slip" && entry.host == "www.youtube.com").count(), 1);
        let errors = log.iter().filter(|entry| entry.kind == "page-error").count() as u32;
        // Around a minute's turn the limit can count twice.
        assert!((1..=PAGE_NOTES_PER_MINUTE * 2 - 1).contains(&errors) && errors >= PAGE_NOTES_PER_MINUTE - 1, "{errors}");
    }

    #[test]
    fn a_worker_that_had_to_be_stopped_goes_to_the_log() {
        let (runtime, _orders) = runtime("workers", &ShieldSettings::default());
        runtime.worker_stopped("https://mail.example/app/sw.js?v=3", Duration::from_millis(3020));
        let log = runtime.log.recent(5);
        let entry = log.iter().find(|entry| entry.kind == "worker").expect("a note");
        assert_eq!(entry.host, "mail.example");
        // Which script and for how long; what follows the `?` is nobody's business.
        assert!(entry.detail.contains("https://mail.example/app/sw.js ") && entry.detail.contains("3.0 s") && !entry.detail.contains("v=3"), "{}", entry.detail);
        // A site cannot fill the log with workers that hang.
        for _ in 0..(PAGE_NOTES_PER_MINUTE * 3) {
            runtime.worker_stopped("https://mail.example/app/sw.js", Duration::from_secs(3));
        }
        let notes = runtime.log.recent(1000).iter().filter(|entry| entry.kind == "worker").count() as u32;
        assert!(notes <= PAGE_NOTES_PER_MINUTE * 2, "{notes}");
    }

    #[test]
    fn what_the_settings_page_is_told() {
        let mut settings = ShieldSettings::default();
        settings.lists.insert("cookies".to_string(), true);
        settings.allowlist = vec!["news.example".to_string()];
        let (runtime, _orders) = runtime("status", &settings);
        let status = runtime.status(&settings);
        let groups = status["groups"].as_array().unwrap();
        assert_eq!(groups.len(), catalog::GROUPS.len());
        let on = |id: &str| groups.iter().find(|g| g["id"] == id).unwrap()["on"].clone();
        assert_eq!((on("ads"), on("cookies"), on("annoyances")), (json!(true), json!(true), json!(false)));
        assert_eq!(status["paused"], json!(["news.example"]));
        assert_eq!(status["checked"], 0);
        assert_eq!(status["ready"], false);
        runtime.adopt();
        assert_eq!(runtime.status(&settings)["ready"], true);
    }

    /// A list server for the worker: counts the visits, and answers with
    /// `text` (or fails while it is `None`).
    struct Server {
        text: Rc<RefCell<Option<String>>>,
        asked: Rc<Cell<u32>>,
    }

    impl Fetch for Server {
        fn get(&self, _url: &str, _etag: Option<&str>) -> Result<Fetched, String> {
            self.asked.set(self.asked.get() + 1);
            match &*self.text.borrow() {
                Some(text) => Ok(Fetched::New { text: text.clone(), etag: None }),
                None => Err("no network".to_string()),
            }
        }
    }

    struct Bench {
        worker: Worker,
        engines: Receiver<Built>,
        news: Rc<RefCell<Vec<News>>>,
        text: Rc<RefCell<Option<String>>>,
        asked: Rc<Cell<u32>>,
    }

    fn bench(name: &str, network: bool) -> Bench {
        let store = Store::new(folder(name), None);
        let log = Diagnostics::new(store.log_path(), true);
        let (engines, incoming) = channel();
        let news = Rc::new(RefCell::new(Vec::new()));
        let (text, asked) = (Rc::new(RefCell::new(None)), Rc::new(Cell::new(0)));
        let fetch = network.then(|| Box::new(Server { text: text.clone(), asked: asked.clone() }) as Box<dyn Fetch>);
        let heard = news.clone();
        // One small group keeps the test readable.
        let lists: BTreeMap<String, bool> = catalog::GROUPS.iter().map(|group| (group.id.to_string(), group.id == "vietnamese")).collect();
        let worker = Worker {
            store,
            log,
            fetch,
            on: true,
            lists,
            built: false,
            first_check: None,
            quick_fixes: 0,
            engines,
            wake: Box::new(move |n| heard.borrow_mut().push(n)),
        };
        Bench { worker, engines: incoming, news, text, asked }
    }

    fn list_text(rule: &str) -> String {
        format!("! Title: a list long enough to be believed, with a comment line that says so\n{rule}\n")
    }

    #[test]
    fn the_worker_builds_then_keeps_the_lists_fresh() {
        let mut bench = bench("worker", true);
        let t0 = 1_800_000_000;
        // Nothing on disk yet: an engine all the same, and no waiting
        // before the first look for lists.
        bench.worker.build(t0);
        let first = bench.engines.try_recv().expect("an engine");
        assert_eq!((first.lists, first.missing), (0, 1));
        assert_eq!(*bench.news.borrow(), [News::Engine]);
        assert_eq!(bench.worker.wait(t0), Some(Duration::ZERO));
        // The network is down: noted, and tried again later, not at once.
        bench.worker.check(t0, None, false);
        assert!(bench.worker.built);
        assert!(bench.worker.log.recent(5).iter().any(|entry| entry.kind == "fetch-failed" && entry.detail.starts_with("abpvn: ")));
        assert_eq!(bench.worker.wait(t0 + 5), Some(Duration::from_secs(3600 - 5)));
        // It is back: the list arrives and the next engine has it.
        *bench.text.borrow_mut() = Some(list_text("||ads.example^"));
        bench.worker.check(t0 + 3600, None, false);
        assert!(!bench.worker.built);
        bench.worker.build(t0 + 3600);
        let second = bench.engines.try_recv().expect("another engine");
        assert_eq!((second.lists, second.missing), (1, 0));
        assert_eq!(second.shield.check("https://ads.example/a.js", "https://news.example/", Kind::Script), Verdict::Block);
        let (down, back) = (News::Checked { changed: 0, failed: 1 }, News::Checked { changed: 1, failed: 0 });
        assert_eq!(*bench.news.borrow(), [News::Engine, down, back, News::Engine]);
        // Fresh now: nothing to do for a day (capped at the longest sleep).
        assert_eq!(bench.worker.wait(t0 + 3600 + 120), Some(Duration::from_secs(MAX_SLEEP_SECS)));
        let asked = bench.asked.get();
        bench.worker.check(t0 + 3600 + 120, None, false);
        assert_eq!(bench.asked.get(), asked, "a list that is not due is not asked for");
    }

    #[test]
    fn the_worker_follows_orders() {
        let mut bench = bench("orders", true);
        let t0 = 1_800_000_000;
        *bench.text.borrow_mut() = Some(list_text("||ads.example^"));
        bench.worker.build(t0);
        bench.worker.check(t0, None, false);
        bench.worker.build(t0);
        assert!(bench.worker.built);
        // "Update now" asks even for what is not due.
        let asked = bench.asked.get();
        assert!(bench.worker.handle(Order::Refresh, t0 + 10));
        assert_eq!(bench.asked.get(), asked + 1);
        assert!(!bench.worker.built, "what arrived is new, so the engine is built again");
        bench.worker.build(t0 + 10);
        // An advertisement got through: the quick fixes are fetched (they
        // belong to the group against advertising), but not again within
        // minutes.
        let asked = bench.asked.get();
        assert!(bench.worker.handle(Order::QuickFixes, t0 + 15));
        assert_eq!(bench.asked.get(), asked, "not a list in use");
        let mut with_ads = bench.worker.lists.clone();
        with_ads.insert("ads".to_string(), true);
        assert!(bench.worker.handle(Order::Use { on: true, lists: with_ads }, t0 + 15));
        bench.worker.quick_fixes = 0;
        assert!(bench.worker.handle(Order::QuickFixes, t0 + 20));
        assert!(bench.worker.handle(Order::QuickFixes, t0 + 30));
        assert_eq!(bench.asked.get(), asked + 1);
        assert!(bench.worker.store.fetched(QUICK_FIXES));
        assert!(bench.worker.handle(Order::QuickFixes, t0 + 20 + QUICK_FIXES_GAP_SECS));
        assert_eq!(bench.asked.get(), asked + 2);
        // Other groups of lists, or Shield turned back on: a new engine.
        bench.worker.build(t0 + 700);
        let lists = bench.worker.lists.clone();
        assert!(bench.worker.handle(Order::Use { on: true, lists: lists.clone() }, t0 + 700));
        assert!(bench.worker.built, "nothing changed");
        assert!(bench.worker.handle(Order::Use { on: false, lists: lists.clone() }, t0 + 700));
        assert!(bench.worker.built && bench.worker.wait(t0 + 700).is_none(), "off: nothing to do");
        assert!(bench.worker.handle(Order::Use { on: true, lists: lists.clone() }, t0 + 700));
        assert!(!bench.worker.built);
        bench.worker.build(t0 + 700);
        let mut other = lists;
        other.insert("privacy".to_string(), true);
        assert!(bench.worker.handle(Order::Use { on: true, lists: other }, t0 + 700));
        assert!(!bench.worker.built);
        assert!(!bench.worker.handle(Order::Stop, t0 + 700));
    }

    #[test]
    fn without_updates_the_worker_never_goes_out() {
        let mut bench = bench("offline", false);
        bench.worker.build(1_800_000_000);
        assert!(bench.worker.wait(1_800_000_000).is_none());
        assert!(bench.worker.handle(Order::Refresh, 1_800_000_000));
        assert!(bench.worker.handle(Order::QuickFixes, 1_800_000_000));
        assert_eq!(bench.asked.get(), 0);
        // "Update now" is answered all the same, so that the page that
        // asked stops waiting.
        let nothing = News::Checked { changed: 0, failed: 0 };
        assert_eq!(*bench.news.borrow(), [News::Engine, nothing, nothing]);
    }

    #[test]
    fn a_new_engine_is_picked_up_and_the_old_one_handed_back() {
        let (runtime, orders) = runtime("adopt", &ShieldSettings::default());
        let before = runtime.generation();
        assert_eq!(runtime.adopt(), Some(Adopted { millis: 1.0, lists: 1, missing: 0 }));
        assert!(runtime.generation() > before);
        assert_eq!(runtime.adopt(), None, "told once");
        // Nothing was waited for: the engine was there.
        assert_eq!(runtime.waited(), None);
        assert!(orders.try_recv().is_err());
    }

    #[test]
    fn paused_sites_are_kept_by_site() {
        assert_eq!(site_of(" WWW.Example.COM. "), "example.com");
        assert_eq!(site_of("m.example.com"), "m.example.com");
        assert_eq!(site_of(""), "");
    }
}
