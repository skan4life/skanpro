//! Pinned shortcuts (D-093): the app's side of `skanpro_core::pins`. The
//! store keeps them; the shell's shelf shows them in the top bar; this pins
//! and unpins (Ctrl+D, the pin in the address bar, the menus, the settings
//! page), opens them, keeps their icons fresh and writes them down.

use super::*;
use base64::Engine as _;
use skanpro_core::pins::{Pins, Toggled};
use skanpro_ui::PinView;
use std::hash::{Hash, Hasher};

/// A change is written this long after the last one: pinning one page
/// after another writes once.
const PINS_SAVE_DELAY: Duration = Duration::from_secs(1);

/// A pin's icon as the shell shows it, kept while the pin's PNG stays the
/// same: the shelf repaints only what changed.
pub(super) type PinIcons = HashMap<String, (u64, Rc<skanpro_ui::Pixmap>)>;

fn fingerprint(text: &str) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

impl App {
    /// The person's pins, or, in an incognito window, the person's to show
    /// and nothing to change (Chrome shows its bookmarks there too).
    pub(super) fn load_pins(args: &Args, dirs: &DataDirs) -> Pins {
        if args.incognito {
            Pins::load(&DataDirs::resolve(args.data_dir.clone()).pins(), false)
        } else {
            Pins::load(&dirs.pins(), true)
        }
    }

    /// Give the shell the pins as the shelf shows them.
    pub(super) fn push_pins(&mut self) {
        let mut icons = std::mem::take(&mut self.pin_icons);
        let mut kept = PinIcons::new();
        let views: Vec<PinView> = self
            .pins
            .list()
            .iter()
            .map(|pin| {
                let icon = (!pin.icon.is_empty()).then(|| fingerprint(&pin.icon)).and_then(|print| {
                    let icon = match icons.remove(&pin.url) {
                        Some((had, icon)) if had == print => Some(icon),
                        _ => base64::engine::general_purpose::STANDARD.decode(&pin.icon).ok().and_then(|png| skanpro_ui::decode_icon(&png)).map(Rc::new),
                    }?;
                    kept.insert(pin.url.clone(), (print, icon.clone()));
                    Some(icon)
                });
                PinView { title: pin.title.clone(), url: pin.url.clone(), icon }
            })
            .collect();
        self.pin_icons = kept;
        if let Some(ui) = &mut self.ui {
            ui.shell.set_pins(views);
        }
    }

    /// Something about the pins changed: write it soon, show it everywhere.
    pub(super) fn pins_changed(&mut self) {
        if self.pins.unsaved() && self.pins_save_at.is_none() {
            self.pins_save_at = Some(Instant::now() + PINS_SAVE_DELAY);
        }
        self.push_pins();
        self.sync();
        // The settings page lists them.
        self.boot_settings_page();
    }

    pub(super) fn save_pins(&mut self) {
        self.pins_save_at = None;
        if let Err(e) = self.pins.save() {
            eprintln!("skanpro: could not keep the pinned shortcuts: {e}");
        }
    }

    /// Ctrl+D, the pin in the address bar, the main menu: pin the page in
    /// front, or take its pin away.
    pub(super) fn toggle_pin(&mut self) {
        let Some(tab) = self.tabs.active_tab() else { return };
        let (id, url, title) = (tab.id, tab.url.clone(), tab.title.clone());
        // The icon the page shows now goes with the pin; a pin made before
        // the page's icon came takes it when it comes (`pin_saw_icon`).
        let icon = self.icons.get(&id).and_then(|icon| skanpro_ui::icon_png(icon)).map(|png| base64::engine::general_purpose::STANDARD.encode(png)).unwrap_or_default();
        let done = self.pins.toggle(&url, &title, &icon);
        if trace::on() {
            // Where, and how many: never the page's address or title.
            let what = match done {
                Toggled::Added(at) => format!("added\t{at}"),
                Toggled::Removed(at) => format!("removed\t{at}"),
                Toggled::Full => "full\t-1".to_string(),
                Toggled::Refused => "refused\t-1".to_string(),
            };
            trace::note(&format!("pin\t{what}\t{}", self.pins.len()));
        }
        if matches!(done, Toggled::Added(_) | Toggled::Removed(_)) {
            // The pins come out a moment to show where it went, and the pin
            // in the address bar bounces.
            if let Some(ui) = &mut self.ui {
                ui.shell.pins_changed_by_hand();
            }
            self.pins_changed();
        }
    }

    /// The pin of the page at `url` taken away (its menu, the settings
    /// page).
    pub(super) fn unpin(&mut self, url: &str) {
        let Some(at) = self.pins.find(url) else { return };
        if self.pins.remove(at).is_none() {
            return;
        }
        trace::note(&format!("pin\tremoved\t{at}\t{}", self.pins.len()));
        self.pins_changed();
    }

    /// Ctrl+Shift+B and the main menu's line: the pins stay out, or come
    /// out only when the pointer comes to the bar. A setting like any other
    /// (the settings page has its switch), kept at once.
    pub(super) fn toggle_pins_bar(&mut self) {
        let before = self.settings.clone();
        self.settings.pins_shown = !self.settings.pins_shown;
        trace::note(&format!("pins-always\t{}", if self.settings.pins_shown { "on" } else { "off" }));
        self.settings_changed(&before);
        self.boot_settings_page();
    }

    /// A pinned shortcut was pressed: its page in the tab in front; with
    /// the middle button, or Ctrl (Command on a Mac) held, in a new tab
    /// behind this one, as a link opens.
    pub(super) fn open_pin(&mut self, index: usize, behind: bool) {
        let Some(url) = self.pins.list().get(index).map(|pin| pin.url.clone()) else { return };
        trace::note(&format!("pin-open\t{index}\t{}", if behind { "behind" } else { "here" }));
        self.go_to_pin(&url, behind);
    }

    pub(super) fn go_to_pin(&mut self, url: &str, behind: bool) {
        if !is_web(url) {
            return;
        }
        match self.tabs.active() {
            Some(from) if behind => {
                let new = self.tabs.open_from(from, url, "", true);
                self.ensure_view(new);
                self.sync();
                self.touch();
            }
            Some(id) => {
                self.pin_here(id, url);
                self.give_keyboard();
            }
            None => {
                self.tabs.open(url, "", Placement::End, true);
                self.show_active();
            }
        }
    }

    /// A page showed its icon: its pins take it, so a pin made before the
    /// icon came, or of a site that changed its icon, shows the one it has.
    pub(super) fn pin_saw_icon(&mut self, url: &str, png: &[u8]) {
        if self.pins.find(url).is_none() {
            return;
        }
        let icon = base64::engine::general_purpose::STANDARD.encode(png);
        if self.pins.saw_icon(url, &icon) {
            self.pins_changed();
        }
    }

    /// A pinned shortcut's own menu, where it was right-clicked.
    pub(super) fn pin_menu(&mut self, index: usize, x: f32, y: f32) {
        let Some(url) = self.pins.list().get(index).map(|pin| pin.url.clone()) else { return };
        let entries = menus::pin(&self.i18n, &url, self.pins.kept());
        self.put_pin_menu(format!("pin {index}"), entries, x, y);
    }

    /// The menu of the pins that do not fit in the bar, under its chip.
    pub(super) fn pins_more_menu(&mut self, x: f32, y: f32) {
        let Some(ui) = &self.ui else { return };
        let hidden = ui.shell.pins_hidden();
        let pins: Vec<(String, String)> = hidden.into_iter().filter_map(|at| self.pins.list().get(at)).map(|pin| (pin.title.clone(), pin.url.clone())).collect();
        if pins.is_empty() {
            return;
        }
        let entries = menus::more_pins(&self.i18n, &pins);
        self.put_pin_menu("pins".to_string(), entries, x, y);
    }

    fn put_pin_menu(&mut self, name: String, entries: Vec<Entry>, x: f32, y: f32) {
        if self.own_menus() {
            self.open_own_menu(name, entries, MenuAnchor::Point { x, y }, None, None);
            return;
        }
        if !platform::has_menus() {
            return;
        }
        let Some(ui) = &self.ui else { return };
        let lines: Vec<MenuLine<'_>> = entries
            .iter()
            .map(|entry| match entry {
                Entry::Line { label, keys, enabled, .. } => MenuLine::Pick { text: label, keys, enabled: *enabled },
                Entry::Words(text) => MenuLine::Words(text),
                Entry::Rule => MenuLine::Rule,
            })
            .collect();
        if trace::on() {
            trace::note(&format!("menu\t{name}\t{}", menus::outline(&entries)));
        }
        let picked = platform::popup_menu(&ui.window, &lines, MenuPlace::At { left: x, top: y }, None);
        if trace::on() {
            trace::note(&format!("menu-closed\t{}", picked.map_or(-1, |line| line as i64)));
        }
        if let Some(Entry::Line { pick, enabled: true, .. }) = picked.and_then(|line| entries.get(line)) {
            self.pick_pin_line(pick.clone());
        }
    }

    /// What the pins' own lines do (the rest of a menu's lines `pick` does).
    pub(super) fn pick_pin_line(&mut self, pick: Pick) {
        match pick {
            Pick::GoTo(url) => {
                trace::note("pin-open\tmore\there");
                self.go_to_pin(&url, false);
            }
            Pick::Unpin(url) => self.unpin(&url),
            Pick::OpenPins => self.open_settings_at("browsing"),
            Pick::OpenLink { url, incognito } => {
                if incognito && !self.incognito {
                    self.open_incognito_at(Some(&url));
                } else {
                    self.go_to_pin(&url, true);
                }
            }
            _ => {}
        }
    }

    /// The pins for the settings page: each with its title, its site and
    /// its icon; and whether they can be changed here.
    pub(super) fn pins_view(&self) -> Value {
        let list: Vec<Value> = self
            .pins
            .list()
            .iter()
            .map(|pin| json!({ "url": pin.url, "title": pin.title, "site": omnibox::host(&pin.url).unwrap_or_default(), "icon": pin.icon }))
            .collect();
        json!({ "list": list, "kept": self.pins.kept() })
    }

    /// What the main menu's pin lines can do for the page in front.
    pub(super) fn pin_lines(&self) -> menus::PinLines {
        let url = self.tabs.active_tab().map_or("", |tab| tab.url.as_str());
        menus::PinLines { can: self.pins.can_pin(url), pinned: self.pins.find(url).is_some(), always: self.settings.pins_shown }
    }
}
