//! Saved passwords, the window's side (D-110, D-111, D-112): the vault
//! kept sealed on disk, the list of accounts under a page's sign-in field
//! and the bubble that offers to save one (both drawn by the shell, over
//! the page), what pages report about sign-ins (`keys.js`, untrusted), the
//! passwords page (`skanpro://passwords`), bringing passwords and history
//! in from other browsers and files, and Windows Hello before a password is
//! shown, copied or written out.
//!
//! A password never goes to the trace, and to a page only when the person
//! picked its account in the browser's own list, for that page's origin.

use super::*;
use skanpro_core::import::{self, Source, Taken, What};
use skanpro_core::vault::{self, Login, Offer, Vault};
use skanpro_ui::{KeyPart, KeyRow, KeyView, RectF};
use std::path::PathBuf;

/// How long Windows Hello's yes lasts on the passwords page.
const UNLOCKED_FOR: Duration = Duration::from_secs(120);
/// A sign-in sent longer ago than this is no longer offered.
const OFFER_WAITS: Duration = Duration::from_secs(120);
/// A name sent alone (the first step of a two-step sign-in) is kept this
/// long for the step that asks for the password.
const USER_WAITS: Duration = Duration::from_secs(600);
/// A password file read by the page, at most.
pub(super) const MAX_CSV: usize = 8 * 1024 * 1024;

/// What the threads and the system's dialogs bring back. Its `Debug` says
/// what kind of news it is and nothing of what it carries.
pub enum PwNews {
    /// Windows Hello's answer to the ask of this number.
    Verified(u64, platform::Verified),
    /// The browser profiles on this computer with something to bring in.
    Found(Vec<Source>),
    /// What came out of one of them (its id).
    Taken(String, Box<Taken>),
    /// Where the person said the passwords go (`None`: nowhere).
    ExportTo(Option<PathBuf>),
    /// About following another browser (D-113).
    Follow(super::follow::FollowNews),
}

impl std::fmt::Debug for PwNews {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            PwNews::Verified(..) => "Verified",
            PwNews::Found(..) => "Found",
            PwNews::Taken(..) => "Taken",
            PwNews::ExportTo(..) => "ExportTo",
            PwNews::Follow(..) => "Follow",
        })
    }
}

/// What waits for Windows Hello.
#[derive(Clone, Debug)]
enum Gated {
    Reveal(TabId, u64),
    Copy(u64),
    Export,
    RemovePasskey(String),
}

/// The sign-in field the list hangs from.
struct Field {
    tab: TabId,
    /// The page's origin, from the engine's own word for the page.
    origin: String,
    /// The field, in the window's logical pixels.
    rect: RectF,
}

/// A sign-in a page sent: kept until it is clear whether it worked.
struct Sent {
    tab: TabId,
    origin: String,
    user: String,
    pass: String,
    offer: Offer,
    at: Instant,
}

#[derive(Default)]
pub(super) struct Passwords {
    vault: Option<Vault>,
    key: Option<[u8; 32]>,
    /// The vault's file is there and cannot be opened on this account (a
    /// profile copied from another computer): it is left as it is.
    unreadable: bool,
    field: Option<Field>,
    sent: HashMap<TabId, Sent>,
    /// Names sent alone, by tab: (origin, name, when).
    users: HashMap<TabId, (String, String, Instant)>,
    /// The site each tab's page was told SKANPro keeps sign-ins for.
    known: HashMap<TabId, String>,
    /// What the bubble offers to keep.
    offer: Option<Sent>,
    unlocked_until: Option<Instant>,
    asks: HashMap<u64, Gated>,
    next_ask: u64,
    /// The other browsers' profiles, once looked for.
    sources: Option<Vec<Source>>,
    looking: bool,
    /// The profile being brought in.
    taking: Option<String>,
    /// What the last import did, for the page.
    result: Option<Value>,
    /// The sign-in removed last, for Undo.
    removed: Option<Login>,
    /// Following another browser (D-113).
    pub(super) follow: super::follow::Following,
}

/// The dots that stand for a password: as many as it has characters, up
/// to twelve (how long it is, roughly, is no secret worth keeping).
fn dots(password: &str) -> String {
    "•".repeat(password.chars().count().clamp(6, 12))
}

fn first_letter(text: &str) -> String {
    text.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "•".into())
}

/// A field's place as a page reports it (CSS pixels of its view, and the
/// view's device pixels per CSS pixel), in the window's logical pixels.
/// None for nonsense.
pub(super) fn field_rect(message: &Value, scale: f64, top: f32) -> Option<RectF> {
    let n = |k: &str| message.get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
    let (x, y, w, h) = (n("x")?, n("y")?, n("w")?, n("h")?);
    let dpr = n("dpr").filter(|d| (0.25..=10.0).contains(d)).unwrap_or(scale);
    if !(0.0..=20_000.0).contains(&w) || !(0.0..=4_000.0).contains(&h) || x.abs() > 40_000.0 || y.abs() > 40_000.0 {
        return None;
    }
    let k = dpr / scale.max(0.1);
    Some(RectF::new((x * k) as f32, (y * k) as f32 + top, (w * k) as f32, (h * k) as f32))
}

/// The script that fills an account into the page, if the page is still at
/// `origin`. Strings go in as JSON, which is also JavaScript.
pub(super) fn fill_script(origin: &str, user: &str, pass: &str) -> String {
    let q = |s: &str| Value::String(s.to_string()).to_string();
    format!("window.__skanproKeys && window.__skanproKeys.fill({}, {}, {});", q(origin), q(user), q(pass))
}

/// Tells the page SKANPro keeps sign-ins for its site (`keys.js`: its name
/// fields stop offering what was typed there before).
pub(super) fn known_script(origin: &str) -> String {
    format!("window.__skanproKeys && window.__skanproKeys.known && window.__skanproKeys.known({});", Value::String(origin.to_string()))
}

impl App {
    // ----- the vault -----

    /// Where the person's vault is: an incognito window reads the one of
    /// the profile it came from (it fills in, never saves).
    fn vault_dirs(&self) -> DataDirs {
        if self.incognito { DataDirs::resolve(self.args.data_dir.clone()) } else { self.dirs.clone() }
    }

    /// The vault, opened the first time it is wanted.
    pub(super) fn vault(&mut self) -> Option<&mut Vault> {
        if self.passwords.vault.is_none() && !self.passwords.unreadable {
            let dirs = self.vault_dirs();
            let pw = &mut self.passwords;
            match std::fs::read(dirs.passwords()) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => pw.vault = Some(Vault::default()),
                Err(e) => {
                    eprintln!("skanpro: saved passwords cannot be read: {e}");
                    pw.unreadable = true;
                }
                Ok(sealed) => {
                    let opened = platform::load_vault_key(&dirs.passwords_key()).and_then(|key| Some((key, vault::open(&key, &sealed)?))).and_then(|(key, plain)| Some((key, Vault::from_bytes(&plain)?)));
                    match opened {
                        Some((key, v)) => {
                            trace::note(&format!("pw-vault\t{}", v.len()));
                            pw.key = Some(key);
                            pw.vault = Some(v);
                        }
                        None => {
                            trace::note("pw-vault\tunreadable");
                            pw.unreadable = true;
                        }
                    }
                }
            }
        }
        self.passwords.vault.as_mut()
    }

    /// Open the vault before a page that shows it is booted (booting reads
    /// only).
    pub(super) fn open_vault(&mut self) {
        let _ = self.vault();
    }

    /// Write the vault, sealed, if it changed. Never from an incognito window.
    pub(super) fn keep_vault(&mut self) {
        if self.incognito {
            return;
        }
        let dirs = self.dirs.clone();
        let pw = &mut self.passwords;
        let Some(v) = &mut pw.vault else { return };
        if !v.take_dirty() {
            return;
        }
        let key = match pw.key {
            Some(key) => Some(key),
            None => platform::load_vault_key(&dirs.passwords_key()).or_else(|| {
                let key = vault::new_key()?;
                match platform::store_vault_key(&dirs.passwords_key(), &key) {
                    Ok(()) => Some(key),
                    Err(e) => {
                        eprintln!("skanpro: the key for saved passwords cannot be kept: {e}");
                        None
                    }
                }
            }),
        };
        let Some(key) = key else {
            trace::note("pw-kept\tno-key");
            return;
        };
        pw.key = Some(key);
        let written = vault::seal(&key, &v.to_bytes()).ok_or_else(|| "not sealed".to_string()).and_then(|sealed| skanpro_core::paths::write_atomic(&dirs.passwords(), &sealed).map_err(|e| e.to_string()));
        match written {
            Ok(()) => trace::note(&format!("pw-kept\t{}", v.len())),
            Err(e) => {
                eprintln!("skanpro: saved passwords could not be written: {e}");
                trace::note("pw-kept\tfailed");
            }
        }
    }

    // ----- what pages say (untrusted) -----

    /// A message of `keys.js` from tab `id`, whose page the engine says is
    /// at `source`.
    pub(super) fn on_password_message(&mut self, id: TabId, source: &str, message: &Value) {
        let Some(origin) = vault::origin_of(source) else { return };
        let text = |name: &str, most: usize| message.get(name).and_then(Value::as_str).filter(|s| s.chars().count() <= most).map(str::to_string);
        match message.get("t").and_then(Value::as_str).unwrap_or("") {
            "pw.here" => self.tell_known(id, &origin),
            "pw.field" | "pw.move" => {
                if self.tabs.active() != Some(id) || !self.settings.passwords.fill {
                    return;
                }
                let Some(ui) = &self.ui else { return };
                let Some(rect) = field_rect(message, ui.window.scale_factor(), ui.shell.top_height()) else { return };
                if message.get("t").and_then(Value::as_str) == Some("pw.move") {
                    if let (Some(field), Some(ui)) = (&mut self.passwords.field, &mut self.ui) {
                        if field.tab == id {
                            field.rect = rect;
                            ui.shell.move_keys(rect);
                            self.paint(false);
                        }
                    }
                    return;
                }
                self.show_accounts(id, origin, rect);
            }
            "pw.away" => {
                let pressed = self.ui.as_ref().is_some_and(|ui| ui.shell.keys_pressed());
                if self.passwords.field.as_ref().is_some_and(|f| f.tab == id) && !pressed {
                    self.hide_accounts();
                }
            }
            "pw.user" => {
                if let Some(user) = text("user", 512).filter(|u| !u.trim().is_empty()) {
                    self.passwords.users.insert(id, (origin, user, Instant::now()));
                }
            }
            "pw.sent" => {
                let (Some(pass), Some(user)) = (text("pass", 1024), text("user", 512)) else { return };
                self.sign_in_sent(id, origin, user, pass);
            }
            // Whether the page asks for a password. Asked again after a
            // sign-in: it did not work. Not asked: it did.
            "pw.form" => {
                // (A form a page made after it was read.)
                self.tell_known(id, &origin);
                let asks = message.get("pass").and_then(Value::as_bool).unwrap_or(true);
                let Some(sent) = self.passwords.sent.get(&id) else { return };
                if sent.at.elapsed() < Duration::from_millis(400) {
                    return;
                }
                let sent = self.passwords.sent.remove(&id).expect("just seen");
                if asks {
                    trace::note("pw-sent\tasked-again");
                } else {
                    self.offer_to_keep(sent);
                }
            }
            _ => {}
        }
    }

    /// Where SKANPro keeps sign-ins for the page's site, the page is told
    /// once, so that the engine's own list of what was typed into a name
    /// field before does not stand over SKANPro's (D-110).
    fn tell_known(&mut self, id: TabId, origin: &str) {
        if !self.settings.passwords.fill || self.passwords.known.get(&id).is_some_and(|o| o == origin) {
            return;
        }
        if !self.vault().is_some_and(|v| !v.for_page(origin).is_empty()) {
            return;
        }
        self.passwords.known.insert(id, origin.to_string());
        trace::note("pw-known");
        if let Some(ui) = &self.ui {
            ui.host.eval(id, &known_script(origin));
        }
    }

    /// The accounts saved for the page, under its field.
    fn show_accounts(&mut self, id: TabId, origin: String, rect: RectF) {
        let words = (self.i18n.t("pw.no_user").to_string(), self.i18n.t("pw.manage").to_string());
        let Some(v) = self.vault() else { return };
        let rows: Vec<KeyRow> = v
            .for_page(&origin)
            .into_iter()
            .map(|login| {
                let host = vault::host_of(&login.origin);
                let other = login.origin != origin;
                KeyRow {
                    id: login.id,
                    user: if login.username.is_empty() { words.0.clone() } else { login.username.clone() },
                    detail: if other { host.to_string() } else { dots(&login.password) },
                    letter: first_letter(if login.username.is_empty() { host } else { &login.username }),
                    tint: vault::site_of(&login.origin),
                }
            })
            .collect();
        if rows.is_empty() {
            self.hide_accounts();
            return;
        }
        // The bubble that offers to save stays where it is: one at a time.
        // Where the system has no window over the page for it (only Windows
        // has so far), there is no list.
        if self.passwords.offer.is_some() || !self.can_draw_keys() {
            return;
        }
        trace::note(&format!("pw-list\t{}", rows.len()));
        self.follow_offer_gone();
        self.tell_known(id, &origin);
        self.passwords.field = Some(Field { tab: id, origin, rect });
        if let Some(ui) = &mut self.ui {
            ui.shell.show_keys(KeyView::Pick { rows, manage: words.1 }, rect);
        }
        self.trace_keys();
        self.paint(false);
    }

    /// For the trace: where the box's parts are (window coordinates,
    /// logical pixels), so that a test can press them. Places only, never
    /// a name or a password.
    pub(super) fn trace_keys(&self) {
        if !trace::on() {
            return;
        }
        let Some(ui) = &self.ui else { return };
        let parts: serde_json::Map<String, Value> =
            ui.shell.keys_parts().into_iter().map(|(name, r)| (name, json!([r.x, r.y, r.w, r.h]))).collect();
        trace::note(&format!("pw-box\t{}", json!({ "parts": parts })));
    }

    fn hide_accounts(&mut self) {
        if self.passwords.field.take().is_some() {
            if let Some(ui) = &mut self.ui {
                if matches!(ui.shell.keys_view(), Some(KeyView::Pick { .. })) {
                    ui.shell.hide_keys();
                }
            }
            self.paint(false);
        }
    }

    fn sign_in_sent(&mut self, id: TabId, origin: String, user: String, pass: String) {
        // Incognito keeps nothing (D-074); a page with nothing to save
        // (or an empty password) asks nothing.
        if self.incognito || !self.settings.passwords.offer || pass.is_empty() {
            return;
        }
        // The name from the step before, on the same site.
        let user = if user.trim().is_empty() {
            match self.passwords.users.get(&id) {
                Some((o, u, at)) if at.elapsed() < USER_WAITS && vault::site_of(o) == vault::site_of(&origin) => u.clone(),
                _ => user,
            }
        } else {
            user
        };
        let Some(v) = self.vault() else { return };
        let offer = v.offer(&origin, user.trim(), &pass);
        trace::note(&format!("pw-sent\t{}", match offer {
            Offer::Nothing => "known",
            Offer::Save => "new",
            Offer::Update(_) => "changed",
        }));
        if offer == Offer::Nothing {
            return;
        }
        self.passwords.sent.insert(id, Sent { tab: id, origin, user: user.trim().to_string(), pass, offer, at: Instant::now() });
    }

    fn can_draw_keys(&self) -> bool {
        self.ui.as_ref().is_some_and(|ui| ui.keys_overlay.is_some())
    }

    /// The sign-in worked: ask whether to keep it.
    fn offer_to_keep(&mut self, sent: Sent) {
        if sent.at.elapsed() > OFFER_WAITS || self.tabs.active() != Some(sent.tab) || !self.can_draw_keys() {
            return;
        }
        let site = vault::host_of(&sent.origin).trim_start_matches("www.").to_string();
        let update = matches!(sent.offer, Offer::Update(_));
        let view = KeyView::Save {
            icon: skanpro_ui::icons::Icon::Key,
            title: self.i18n.tf(if update { "pw.update.title" } else { "pw.save.title" }, &[("site", &site)]),
            user: if sent.user.is_empty() { self.i18n.t("pw.no_user").to_string() } else { sent.user.clone() },
            dots: dots(&sent.pass),
            save: self.i18n.t(if update { "pw.update" } else { "pw.save" }).to_string(),
            later: self.i18n.t("pw.later").to_string(),
            never: self.i18n.t("pw.never").to_string(),
        };
        trace::note(&format!("pw-offer\t{}", if update { "update" } else { "save" }));
        self.follow_offer_gone();
        self.passwords.field = None;
        self.passwords.offer = Some(sent);
        if let Some(ui) = &mut self.ui {
            ui.shell.show_keys(view, RectF::new(0.0, 0.0, 0.0, 0.0));
        }
        self.trace_keys();
        self.paint(false);
    }

    fn close_offer(&mut self) {
        if self.passwords.offer.take().is_some() {
            if let Some(ui) = &mut self.ui {
                ui.shell.hide_keys();
            }
            self.paint(false);
        }
    }

    /// The person pressed in the shell's list or bubble.
    pub(super) fn on_keys(&mut self, part: KeyPart) {
        match part {
            KeyPart::Row(login) => {
                let Some(field) = self.passwords.field.take() else { return };
                if let Some(ui) = &mut self.ui {
                    ui.shell.hide_keys();
                }
                let now = now_secs();
                let incognito = self.incognito;
                let Some(v) = self.vault() else { return };
                let Some(found) = v.get(login).filter(|l| v.for_page(&field.origin).iter().any(|m| m.id == l.id)).cloned() else { return };
                if !incognito {
                    v.used(login, now);
                }
                if let Some(ui) = &self.ui {
                    if self.tabs.active() == Some(field.tab) {
                        ui.host.eval(field.tab, &fill_script(&field.origin, &found.username, &found.password));
                    }
                }
                trace::note("pw-filled");
                self.keep_vault();
                self.give_keyboard();
                self.paint(false);
            }
            KeyPart::Manage => {
                self.hide_accounts();
                self.open_internal("passwords");
            }
            KeyPart::Save | KeyPart::Later | KeyPart::Never if self.passwords.follow.offer.is_some() => self.follow_answer(part),
            KeyPart::Save | KeyPart::Later | KeyPart::Never => {
                let Some(sent) = self.passwords.offer.take() else { return };
                if let Some(ui) = &mut self.ui {
                    ui.shell.hide_keys();
                }
                let now = now_secs();
                if let Some(v) = self.vault() {
                    match (part, sent.offer) {
                        (KeyPart::Save, Offer::Update(id)) => {
                            let note = v.get(id).map(|l| l.note.clone()).unwrap_or_default();
                            v.edit(id, &sent.user, &sent.pass, &note, now);
                        }
                        (KeyPart::Save, _) => {
                            v.save(&sent.origin, &sent.user, &sent.pass, now);
                        }
                        (KeyPart::Never, _) => v.set_never(&sent.origin, true),
                        _ => {}
                    }
                }
                trace::note(&format!("pw-answer\t{}", match part {
                    KeyPart::Save => "save",
                    KeyPart::Never => "never",
                    _ => "later",
                }));
                self.keep_vault();
                self.boot_passwords_pages();
                self.paint(false);
            }
        }
    }

    /// The tab in front changed or went: what hung from its page goes.
    pub(super) fn passwords_tab_left(&mut self) {
        self.hide_accounts();
        self.close_offer();
    }

    /// A tab is gone.
    pub(super) fn passwords_tab_gone(&mut self, id: TabId) {
        self.passwords.sent.remove(&id);
        self.passwords.users.remove(&id);
        self.passwords.known.remove(&id);
        if self.passwords.field.as_ref().is_some_and(|f| f.tab == id) || self.passwords.offer.as_ref().is_some_and(|s| s.tab == id) {
            self.passwords_tab_left();
        }
    }

    /// A tab's page is moving on.
    pub(super) fn passwords_navigating(&mut self, id: TabId) {
        self.passwords.known.remove(&id);
        if self.passwords.field.as_ref().is_some_and(|f| f.tab == id) {
            self.hide_accounts();
        }
    }

    /// The person pressed in the page: the bubble goes, as "not now".
    pub(super) fn passwords_page_pressed(&mut self, id: TabId) {
        if self.passwords.offer.as_ref().is_some_and(|s| s.tab == id) {
            trace::note("pw-answer\taway");
            self.close_offer();
        }
        if self.passwords.follow.offer.is_some() {
            self.follow_offer_gone();
            if let Some(ui) = &mut self.ui {
                ui.shell.hide_keys();
            }
            self.paint(false);
        }
    }

    // ----- the passwords page -----

    pub(super) fn boot_passwords_pages(&self) {
        let Some(ui) = &self.ui else { return };
        for id in ui.host.ids() {
            if ui.host.url(id).is_some_and(|u| omnibox::internal_page(&u) == Some("passwords")) {
                self.boot_page(id);
            }
        }
    }

    fn tell_passwords_page(&self, id: TabId, what: Value) {
        if let Some(ui) = &self.ui {
            ui.host.eval(id, &format!("if (location.protocol === 'skanpro:') window.__skanproPw && window.__skanproPw({what});"));
        }
    }

    /// What the passwords page shows: everything but the passwords.
    pub(super) fn passwords_view(&self, theme: &Theme) -> Value {
        if self.incognito {
            return json!({ "state": "incognito" });
        }
        let unlocked = self.passwords.unlocked_until.is_some_and(|t| Instant::now() < t);
        let pw = &self.passwords;
        let state = if pw.unreadable { "unreadable" } else { "ready" };
        let mut items: Vec<Value> = Vec::new();
        let mut never: Vec<String> = Vec::new();
        if let Some(v) = &pw.vault {
            let mut logins: Vec<&Login> = v.logins().iter().collect();
            logins.sort_by(|a, b| vault::site_of(&a.origin).cmp(&vault::site_of(&b.origin)).then_with(|| a.origin.cmp(&b.origin)).then_with(|| a.username.cmp(&b.username)));
            items = logins
                .into_iter()
                .map(|l| {
                    let host = vault::host_of(&l.origin).to_string();
                    let site = vault::site_of(&l.origin);
                    json!({
                        "id": l.id,
                        "origin": l.origin,
                        "host": host,
                        "site": site,
                        "user": l.username,
                        "note": l.note,
                        "length": l.password.chars().count().clamp(6, 12),
                        "created": l.created,
                        "used": l.used,
                        "changed": l.changed,
                        "letter": first_letter(host.trim_start_matches("www.")),
                        "tint": css(theme.tint_for(&site)),
                        "icon": self.site_icons.data_url(&site),
                    })
                })
                .collect();
            never = v.never().to_vec();
        }
        json!({
            "state": state,
            "items": items,
            "never": never,
            "unlocked": unlocked,
            // Windows asks the person before a password is shown (D-112).
            "hello": cfg!(windows),
            "passkeys": platform::passkeys(),
            "sources": pw.sources,
            "looking": pw.looking,
            "taking": pw.taking,
            "result": pw.result,
            "undo": pw.removed.as_ref().map(|l| vault::host_of(&l.origin).to_string()),
            "can_import_files": true,
            "follow": self.follow_view(),
        })
    }

    /// A message from the passwords page (ours: the caller checked).
    pub(super) fn passwords_page(&mut self, id: TabId, kind: &str, message: &Value) {
        if self.incognito {
            return;
        }
        let text = |name: &str| message.get(name).and_then(Value::as_str);
        let number = |name: &str| message.get(name).and_then(Value::as_u64);
        let now = now_secs();
        match kind {
            "passwords.reveal" => {
                if let Some(login) = number("id") {
                    self.gated(Gated::Reveal(id, login));
                }
            }
            "passwords.copy" => {
                let Some(login) = number("id") else { return };
                if text("what") == Some("user") {
                    let user = self.vault().and_then(|v| v.get(login)).map(|l| l.username.clone());
                    if let Some(user) = user {
                        skanpro_ui::Clipboard::set(&mut self.clipboard, &user);
                        self.tell_passwords_page(id, json!({ "kind": "copied", "what": "user" }));
                    }
                } else {
                    self.gated(Gated::Copy(login));
                    self.tell_passwords_page(id, json!({ "kind": "asking" }));
                }
            }
            // Added by hand, or changed. A password left out is not changed.
            "passwords.save" => {
                let (user, note) = (text("user").unwrap_or(""), text("note").unwrap_or(""));
                let pass = text("pass");
                let outcome = match (number("id"), self.vault()) {
                    (Some(login), Some(v)) => {
                        let pass = pass.map(str::to_string).or_else(|| v.get(login).map(|l| l.password.clone())).unwrap_or_default();
                        v.edit(login, user, &pass, note, now).then_some(login)
                    }
                    (None, Some(v)) => v.add(text("url").unwrap_or(""), user, pass.unwrap_or(""), note, now),
                    _ => None,
                };
                trace::note(&format!("pw-page\tsave\t{}", outcome.is_some()));
                self.keep_vault();
                self.tell_passwords_page(id, json!({ "kind": if outcome.is_some() { "saved" } else { "not-saved" } }));
                self.boot_passwords_pages();
            }
            "passwords.remove" => {
                let Some(login) = number("id") else { return };
                let removed = self.vault().and_then(|v| {
                    let l = v.get(login).cloned()?;
                    v.remove(login).then_some(l)
                });
                if removed.is_some() {
                    self.passwords.removed = removed;
                    trace::note("pw-page\tremove");
                    self.keep_vault();
                }
                self.boot_passwords_pages();
            }
            "passwords.undo" => {
                if let Some(l) = self.passwords.removed.take() {
                    if let Some(v) = self.vault() {
                        let back = v.add(&l.origin, &l.username, &l.password, &l.note, l.created.max(1));
                        if let Some(back) = back {
                            v.edit(back, &l.username, &l.password, &l.note, l.changed.max(l.created));
                        }
                    }
                    self.keep_vault();
                }
                self.boot_passwords_pages();
            }
            "passwords.never" => {
                if let (Some(origin), Some(v)) = (text("origin").map(str::to_string), self.vault()) {
                    v.set_never(&origin, false);
                }
                self.keep_vault();
                self.boot_passwords_pages();
            }
            // The person gives up on a vault this account cannot open: it
            // is put aside (never deleted) and a new one starts.
            "passwords.fresh" => {
                if self.passwords.unreadable {
                    let file = self.dirs.passwords();
                    let aside = file.with_extension(format!("vault.unreadable-{now}"));
                    if std::fs::rename(&file, &aside).is_ok() {
                        let _ = std::fs::rename(self.dirs.passwords_key(), aside.with_extension("key"));
                        let follow = std::mem::take(&mut self.passwords.follow);
                        self.passwords = Passwords { follow, ..Passwords::default() };
                        trace::note("pw-page\tfresh");
                    }
                }
                self.boot_passwords_pages();
            }
            "passwords.export" => {
                self.gated(Gated::Export);
                self.tell_passwords_page(id, json!({ "kind": "asking" }));
            }
            "passwords.scan" => self.look_for_browsers(),
            // Bring things in from this profile on every start (D-113), or
            // from none (`""`). Only a profile found on this computer.
            "passwords.follow" => {
                let Some(source) = text("id") else { return };
                let known = source.is_empty() || self.passwords.sources.as_ref().is_some_and(|s| s.iter().any(|s| s.id == source));
                if known {
                    trace::note(&format!("follow-page\t{}", source.split('/').next().unwrap_or("")));
                    self.follow_set(source);
                }
            }
            "passwords.take" => {
                let flag = |name: &str| message.get(name).and_then(Value::as_bool).unwrap_or(false);
                let what = What { passwords: flag("passwords"), history: flag("history"), bookmarks: flag("bookmarks"), since: 0 };
                if let Some(source) = text("id") {
                    self.take_from_browser(source.to_string(), what);
                }
            }
            "passwords.csv" => {
                let Some(file) = text("text").filter(|t| t.len() <= MAX_CSV) else { return };
                let result = match vault::from_csv(file) {
                    Ok(incoming) => {
                        let merged = self.vault().map(|v| v.merge(incoming, now)).unwrap_or_default();
                        trace::note(&format!("pw-import\tcsv\t{}\t{}\t{}\t{}", merged.added, merged.updated, merged.same + merged.kept, merged.skipped));
                        self.keep_vault();
                        json!({ "from": "csv", "merged": merged })
                    }
                    Err(_) => {
                        trace::note("pw-import\tcsv\tnot-passwords");
                        json!({ "from": "csv", "problem": "not-passwords" })
                    }
                };
                self.passwords.result = Some(result);
                self.boot_passwords_pages();
            }
            "passwords.result.clear" => {
                self.passwords.result = None;
                self.boot_passwords_pages();
            }
            "passwords.passkey.remove" => {
                if let Some(key) = text("id").filter(|k| k.len() <= 1024 && k.bytes().all(|b| b.is_ascii_hexdigit())) {
                    self.gated(Gated::RemovePasskey(key.to_string()));
                }
            }
            "passwords.hello" => platform::open_hello_settings(),
            _ => {}
        }
    }

    // ----- Windows Hello (D-112) -----

    /// Do `what` once the person has shown it is them (within the last two
    /// minutes, that is already so).
    fn gated(&mut self, what: Gated) {
        if self.passwords.unlocked_until.is_some_and(|t| Instant::now() < t) {
            self.ungated(what);
            return;
        }
        let Some(ui) = &self.ui else { return };
        let ask = self.passwords.next_ask;
        self.passwords.next_ask += 1;
        self.passwords.asks.insert(ask, what);
        let proxy = self.proxy.clone();
        trace::note("pw-hello\tasked");
        platform::verify(
            &ui.window,
            self.i18n.t("pw.hello.message"),
            Box::new(move |answer| {
                let _ = proxy.send_event(UserEvent::Passwords(PwNews::Verified(ask, answer)));
            }),
        );
    }

    fn ungated(&mut self, what: Gated) {
        match what {
            Gated::Reveal(tab, login) => {
                let pass = self.vault().and_then(|v| v.get(login)).map(|l| l.password.clone());
                if let Some(pass) = pass {
                    self.tell_passwords_page(tab, json!({ "kind": "shown", "id": login, "pass": pass }));
                }
            }
            Gated::Copy(login) => {
                let pass = self.vault().and_then(|v| v.get(login)).map(|l| l.password.clone());
                if let Some(pass) = pass {
                    skanpro_ui::Clipboard::set(&mut self.clipboard, &pass);
                    trace::note("pw-page\tcopied");
                    self.tell_all_passwords_pages(json!({ "kind": "copied", "what": "pass" }));
                }
            }
            Gated::Export => self.ask_where_to_export(),
            Gated::RemovePasskey(key) => {
                let gone = platform::delete_passkey(&key);
                trace::note(&format!("pw-passkey-removed\t{gone}"));
                self.boot_passwords_pages();
            }
        }
    }

    fn tell_all_passwords_pages(&self, what: Value) {
        let Some(ui) = &self.ui else { return };
        for id in ui.host.ids() {
            if ui.host.url(id).is_some_and(|u| omnibox::internal_page(&u) == Some("passwords")) {
                self.tell_passwords_page(id, what.clone());
            }
        }
    }

    pub(super) fn on_passwords_news(&mut self, news: PwNews) {
        match news {
            PwNews::Verified(ask, answer) => {
                let Some(what) = self.passwords.asks.remove(&ask) else { return };
                // Where Windows Hello is not set up, a password is not shown:
                // the page says how to set it up. Elsewhere SKANPro does not
                // ask the system yet (D-112).
                let yes = match answer {
                    platform::Verified::Yes => true,
                    platform::Verified::Unavailable => !cfg!(windows),
                    platform::Verified::No => false,
                };
                trace::note(&format!("pw-hello\t{}", match answer {
                    platform::Verified::Yes => "yes",
                    platform::Verified::No => "no",
                    platform::Verified::Unavailable => "unavailable",
                }));
                if yes {
                    self.passwords.unlocked_until = Some(Instant::now() + UNLOCKED_FOR);
                    self.ungated(what);
                    self.boot_passwords_pages();
                } else {
                    let why = if matches!(answer, platform::Verified::Unavailable) { "no-hello" } else { "refused" };
                    self.tell_all_passwords_pages(json!({ "kind": "locked", "why": why }));
                }
            }
            PwNews::Found(sources) => {
                trace::note(&format!("pw-browsers\t{}", sources.len()));
                self.passwords.looking = false;
                self.passwords.sources = Some(sources);
                self.boot_passwords_pages();
            }
            PwNews::Taken(source, taken) => self.took_from_browser(&source, *taken),
            PwNews::ExportTo(path) => {
                if let Some(path) = path {
                    self.export_to(&path);
                }
            }
            PwNews::Follow(news) => self.on_follow_news(news),
        }
    }

    // ----- other browsers, files (D-111) -----

    fn look_for_browsers(&mut self) {
        if self.passwords.looking {
            return;
        }
        self.passwords.looking = true;
        self.boot_passwords_pages();
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let found = import::find(&import::Env::from_system());
            let _ = proxy.send_event(UserEvent::Passwords(PwNews::Found(found)));
        });
    }

    fn take_from_browser(&mut self, id: String, what: What) {
        if self.passwords.taking.is_some() || !(what.passwords || what.history || what.bookmarks) {
            return;
        }
        let Some(source) = self.passwords.sources.as_ref().and_then(|s| s.iter().find(|s| s.id == id)).cloned() else { return };
        self.passwords.taking = Some(id.clone());
        self.passwords.result = None;
        self.boot_passwords_pages();
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let taken = import::take(&source, what, &platform::SystemKeys, skanpro_core::history::CAP);
            let _ = proxy.send_event(UserEvent::Passwords(PwNews::Taken(id, Box::new(taken))));
        });
    }

    fn took_from_browser(&mut self, source: &str, taken: Taken) {
        self.passwords.taking = None;
        let now = now_secs();
        let (logins, locked, failed) = (taken.logins.len(), taken.locked, taken.failed);
        let merged = match self.vault() {
            Some(v) => {
                let merged = v.merge(taken.logins, now);
                for origin in &taken.never {
                    v.set_never(origin, true);
                }
                merged
            }
            None => Default::default(),
        };
        let visits = if taken.visits.is_empty() { 0 } else { self.history.import(taken.visits) };
        if visits > 0 {
            self.touch();
        }
        // The bookmarks bar's links become pins (D-113), after the person's
        // own; ones pinned already are not doubled.
        let pinned = match &taken.bar {
            Some(bar) => {
                let done = import::follow::bring_bar(&mut import::follow::State::default(), &mut self.pins, bar);
                if done.pinned > 0 {
                    self.pins_changed();
                }
                done.pinned
            }
            None => 0,
        };
        trace::note(&format!("pw-import\t{}\t{logins}\t{}\t{}\t{locked}\t{failed}\t{visits}\t{pinned}", source.split('/').next().unwrap_or(""), merged.added, merged.updated));
        self.keep_vault();
        self.passwords.result = Some(json!({ "from": source, "merged": merged, "locked": locked, "failed": failed, "visits": visits, "pinned": pinned }));
        self.boot_passwords_pages();
        self.boot_pages_named("history");
    }

    pub(super) fn boot_pages_named(&self, page: &str) {
        let Some(ui) = &self.ui else { return };
        for id in ui.host.ids() {
            if ui.host.url(id).is_some_and(|u| omnibox::internal_page(&u) == Some(page)) {
                self.boot_page(id);
            }
        }
    }

    /// Where the file goes: the person says, where the system has the
    /// dialog; else the downloads folder.
    fn ask_where_to_export(&mut self) {
        let name = format!("{}.csv", self.i18n.t("pw.export.file"));
        let folder = self.download_rule().folder();
        if platform::has_file_dialogs() {
            let Some(ui) = &self.ui else { return };
            let proxy = self.proxy.clone();
            platform::save_as(
                &ui.window,
                &folder.join(&name),
                Box::new(move |path| {
                    let _ = proxy.send_event(UserEvent::Passwords(PwNews::ExportTo(path)));
                }),
            );
        } else {
            let path = folder.join(name);
            self.export_to(&path);
        }
    }

    fn export_to(&mut self, path: &std::path::Path) {
        let Some(text) = self.vault().map(|v| v.to_csv()) else { return };
        let written = skanpro_core::paths::write_atomic(path, text.as_bytes());
        trace::note(&format!("pw-export\t{}", written.is_ok()));
        let shown = path.to_string_lossy().into_owned();
        self.tell_all_passwords_pages(json!({ "kind": if written.is_ok() { "exported" } else { "not-exported" }, "path": shown }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_lands_where_it_is_on_screen_whatever_the_zoom() {
        // 100 % zoom on a 150 % screen: CSS pixels are logical pixels.
        let m = json!({ "x": 100.0, "y": 40.0, "w": 300.0, "h": 36.0, "dpr": 1.5 });
        assert_eq!(field_rect(&m, 1.5, 52.0), Some(RectF::new(100.0, 92.0, 300.0, 36.0)));
        // Zoomed to 200 % on a 100 % screen: twice as big.
        let m = json!({ "x": 10.0, "y": 10.0, "w": 100.0, "h": 20.0, "dpr": 2.0 });
        assert_eq!(field_rect(&m, 1.0, 50.0), Some(RectF::new(20.0, 70.0, 200.0, 40.0)));
        // Nonsense is refused.
        assert_eq!(field_rect(&json!({ "x": "a", "y": 1, "w": 1, "h": 1 }), 1.0, 0.0), None);
        assert_eq!(field_rect(&json!({ "x": 1, "y": 1, "w": 1e9, "h": 1 }), 1.0, 0.0), None);
    }

    #[test]
    fn the_fill_script_carries_its_words_as_strings_only() {
        let script = fill_script("https://a.example", "an\"); alert(1); (\"", "p\\w</script>");
        assert!(script.starts_with("window.__skanproKeys && window.__skanproKeys.fill(\"https://a.example\", "));
        assert!(script.contains(r#""an\"); alert(1); (\"""#), "a quote stays inside its string: {script}");
        assert!(script.ends_with(");"));
        let known = known_script("https://a.example\"); alert(1); (\"");
        assert!(known.contains(r#"known("https://a.example\"); alert(1); (\"")"#), "{known}");
    }

    #[test]
    fn dots_say_roughly_how_long() {
        assert_eq!(dots("ab").chars().count(), 6);
        assert_eq!(dots("correct horse battery staple").chars().count(), 12);
        assert_eq!(first_letter("  ánh"), "Á");
        assert_eq!(first_letter(""), "•");
    }
}
