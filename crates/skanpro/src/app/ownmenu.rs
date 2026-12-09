//! SKANPro's own menus on the screen (D-089). The shell draws them in the
//! window over the page and says which row was picked; this puts the lines
//! `menus.rs` words into them and does what a picked line is for. A page's
//! right-click menu is the engine's own, said our way: the engine waits
//! until it is told that the menu is over, and what to do if anything.
//! Where the shell has no window over the page, the system's menus show the
//! same lines (`App::show_menu`).

use super::*;
use crate::lens;
use crate::menus::PageMenu;
use skanpro_ui::icons::Icon;
use skanpro_ui::{MenuAnchor, MenuButton, MenuRow};

/// A menu of ours on the screen, and what its rows do.
pub(super) struct OpenMenu {
    /// For the trace: which menu it is ("main", "tab 2", "page").
    name: String,
    /// What each row does, row for row.
    entries: Vec<Entry>,
    /// The lines of the menus the submenu shown was opened from, the
    /// nearest last.
    up: Vec<Vec<Entry>>,
    anchor: MenuAnchor,
    button: Option<MenuButton>,
    /// A page's own menu: whose page, and what the engine said of it.
    page: Option<(TabId, PageMenu)>,
    /// The page had the keyboard when the menu opened: it gets it back.
    page_had_keyboard: bool,
}

impl OpenMenu {
    /// The tab whose page the menu is for.
    pub(super) fn page_tab(&self) -> Option<TabId> {
        self.page.as_ref().map(|(tab, _)| *tab)
    }
}

/// A menu's lines as the shell draws them.
fn rows_of(entries: &[Entry]) -> Vec<MenuRow> {
    entries
        .iter()
        .map(|entry| match entry {
            Entry::Line { label, keys, pick, enabled, checked } => MenuRow::Item {
                icon: match pick {
                    Pick::SearchImage => Some(Icon::Search),
                    Pick::DownloadVideo => Some(Icon::Video),
                    Pick::Up => Some(Icon::Back),
                    _ => None,
                },
                label: label.clone(),
                keys: keys.clone(),
                enabled: *enabled,
                more: matches!(pick, Pick::Open(_)),
                checked: *checked,
            },
            Entry::Words(text) => MenuRow::Words(text.clone()),
            Entry::Rule => MenuRow::Rule,
        })
        .collect()
}

impl App {
    /// The shell puts our own menus on the screen: it has a window over the
    /// page for them.
    pub(super) fn own_menus(&self) -> bool {
        self.ui.as_ref().is_some_and(|ui| ui.panel_overlay.is_some())
    }

    /// Put up a menu of ours. The keys go to it while it is up, as they go
    /// to the system's menus.
    pub(super) fn open_own_menu(&mut self, name: String, entries: Vec<Entry>, anchor: MenuAnchor, button: Option<MenuButton>, page: Option<(TabId, PageMenu)>) {
        // One still up is over, unpicked; where the keyboard goes back to
        // is where it was before that one.
        let mut page_had_keyboard = !self.window_focused;
        if let Some(old) = self.menu.take() {
            page_had_keyboard = old.page_had_keyboard;
            trace::note("menu-closed\t-1");
            self.menu_over(old, None, false);
        }
        self.menu = Some(OpenMenu { name, entries, up: Vec::new(), anchor, button, page, page_had_keyboard });
        self.present_menu();
        if let Some(ui) = &self.ui {
            ui.host.focus_shell();
        }
        trace::note("keyboard\tmenu");
    }

    /// Show the menu's lines (again, when a submenu takes the menu's place).
    fn present_menu(&mut self) {
        let Some(open) = &self.menu else { return };
        if trace::on() {
            // A page's menu is said without anything of the page in it.
            let lines = match &open.page {
                Some((_, page)) => menus::page_outline(&open.entries, &page.items),
                None => menus::outline(&open.entries),
            };
            trace::note(&format!("menu\t{}\t{lines}", open.name));
        }
        let Some(ui) = &mut self.ui else { return };
        ui.shell.open_menu(rows_of(&open.entries), open.anchor, open.button);
        if trace::on() {
            // Where its rows are, in the window's logical pixels: rows that
            // can be picked only, by their place in the menu (rules count).
            let parts: serde_json::Map<String, Value> = ui.shell.panel_parts().into_iter().map(|(name, r)| (name, json!([r.x, r.y, r.w, r.h]))).collect();
            trace::note(&format!("menu-parts\t{}", Value::Object(parts)));
        }
    }

    /// The shell says row `row` was picked: it has blinked, and the menu
    /// has gone.
    pub(super) fn menu_picked(&mut self, el: &ActiveEventLoop, row: usize) {
        let Some(mut open) = self.menu.take() else { return };
        trace::note(&format!("menu-closed\t{row}"));
        let picked = match open.entries.get(row) {
            Some(Entry::Line { pick, enabled: true, label, .. }) => Some((pick.clone(), label.clone())),
            _ => None,
        };
        match picked {
            Some((Pick::Open(inner), label)) => {
                // A submenu, in the menu's place; its first line leads back.
                let back = Entry::Line { label, keys: String::new(), pick: Pick::Up, enabled: true, checked: false };
                let lines = [vec![back, Entry::Rule], inner].concat();
                open.up.push(std::mem::replace(&mut open.entries, lines));
                self.menu = Some(open);
                self.present_menu();
            }
            Some((Pick::Up, _)) => {
                if let Some(lines) = open.up.pop() {
                    open.entries = lines;
                }
                self.menu = Some(open);
                self.present_menu();
            }
            Some((Pick::Engine(command), _)) => self.menu_over(open, Some(command), true),
            Some((Pick::SearchImage, _)) => {
                let page = open.page.clone();
                self.menu_over(open, None, true);
                if let Some((tab, menu)) = page {
                    self.search_image(tab, &menu);
                }
            }
            Some((pick, _)) => {
                self.menu_over(open, None, true);
                self.pick(el, pick);
            }
            None => self.menu_over(open, None, true),
        }
    }

    /// The shell's menu went without a pick: Escape, a press beside it, the
    /// keyboard going elsewhere, another tab in front. Looked at after the
    /// shell's picks have been heard.
    pub(super) fn menu_gone(&mut self) {
        if self.menu.is_none() || self.ui.as_ref().is_none_or(|ui| ui.shell.menu_open()) {
            return;
        }
        if let Some(open) = self.menu.take() {
            trace::note("menu-closed\t-1");
            self.menu_over(open, None, true);
        }
    }

    /// A menu is over. The engine hears what its page's menu came to:
    /// `command`, one of its own lines, or nothing. With `keyboard`, the
    /// page gets the keyboard back if it had it and nothing else took it
    /// meanwhile (before the engine does the command: Paste goes where the
    /// page's caret is).
    fn menu_over(&mut self, open: OpenMenu, command: Option<i32>, keyboard: bool) {
        let back = keyboard && open.page_had_keyboard && self.window_focused && self.ui.as_ref().is_some_and(|ui| !ui.shell.address_focused());
        if back {
            self.give_keyboard();
        }
        if let (Some((tab, menu)), Some(ui)) = (&open.page, &self.ui) {
            if trace::on() {
                trace::note(&format!("page-menu-done\t{}", command.map_or("-".to_string(), |c| c.to_string())));
            }
            ui.host.finish_menu(*tab, menu.serial, command);
        }
    }

    /// A page asks for its right-click menu (D-089): ours, SKANPro's lines
    /// for what was clicked first, then the engine's, where it was asked.
    pub(super) fn page_menu(&mut self, id: TabId, menu: PageMenu) {
        let shown = self.tabs.active() == Some(id) && self.own_menus();
        let engine = omnibox::engine(&self.settings.search_engine).name;
        let mini = self.mini_line() == menus::MiniLine::Open;
        let entries = menus::page(&self.i18n, &menu, engine, mini);
        let Some(ui) = &self.ui else { return };
        if !shown || entries.is_empty() {
            ui.host.finish_menu(id, menu.serial, None);
            return;
        }
        // The engine says where in the view's pixels.
        let scale = ui.window.scale_factor() as f32;
        let anchor = MenuAnchor::Point { x: menu.at.0 / scale, y: menu.at.1 / scale + ui.host.page_top() };
        self.open_own_menu("page".to_string(), entries, anchor, None, Some((id, menu)));
    }

    // ----- Google Lens -----

    /// Search the picture a page's menu was opened on with Google Lens, in
    /// a new tab beside its page: the picture itself if it can be had again
    /// from its address, else what the page shows of it.
    fn search_image(&mut self, tab: TabId, menu: &PageMenu) {
        trace::note(&format!("lens\tasked\t{}", if menu.target == menus::Target::Image { "image" } else { "frame" }));
        let at = menu.at;
        let proxy = self.proxy.clone();
        match menu.source.clone().filter(|_| menu.target == menus::Target::Image) {
            Some(address) if address.starts_with("data:") => {
                // Read on a thread of its own: a big picture takes a while.
                std::thread::spawn(move || {
                    let ready = lens::from_data_address(&address).and_then(lens::prepare);
                    let _ = proxy.send_event(UserEvent::Lens(tab, Box::new(lens::Step::Ready(ready))));
                });
            }
            Some(address) if address.starts_with("https://") || address.starts_with("http://") => {
                lens::fetch(address, move |bytes| {
                    let ready = bytes.and_then(lens::prepare);
                    let _ = proxy.send_event(UserEvent::Lens(tab, Box::new(lens::Step::Fetched(ready, at))));
                });
            }
            // The engine said no address (or a picture of its own kind):
            // the page is asked where the picture is, and a picture's own
            // address, if it names one, is tried before the cut.
            _ => self.lens_cut(tab, at, menu.target == menus::Target::Image),
        }
    }

    pub(super) fn lens_step(&mut self, tab: TabId, step: lens::Step) {
        match step {
            lens::Step::Fetched(Some(ready), _) | lens::Step::Ready(Some(ready)) => self.lens_open(tab, ready),
            lens::Step::Fetched(None, at) => {
                trace::note("lens\tnot-fetched");
                self.lens_cut(tab, at, false);
            }
            lens::Step::Placed(answer, fetch) => match lens::named_address(&answer).filter(|_| fetch) {
                Some(address) => {
                    trace::note("lens\tnamed-by-page");
                    let proxy = self.proxy.clone();
                    lens::fetch(address, move |bytes| {
                        let ready = bytes.and_then(lens::prepare);
                        let _ = proxy.send_event(UserEvent::Lens(tab, Box::new(lens::Step::FetchedNamed(ready, answer))));
                    });
                }
                None => self.lens_capture(tab, answer),
            },
            lens::Step::FetchedNamed(Some(ready), _) => self.lens_open(tab, ready),
            lens::Step::FetchedNamed(None, answer) => {
                trace::note("lens\tnot-fetched");
                self.lens_capture(tab, answer);
            }
            lens::Step::Ready(None) => trace::note("lens-failed\tnothing to send"),
        }
    }

    /// Ask the page where the picture under the click is: it is cut out of
    /// what the page shows, unless (`fetch`) the page names a picture's
    /// address that gives the picture itself.
    fn lens_cut(&mut self, tab: TabId, at: (f32, f32), fetch: bool) {
        let Some(ui) = &self.ui else { return };
        let proxy = self.proxy.clone();
        ui.host.ask_page(tab, &lens::rect_question(at.0, at.1), move |answer| {
            let _ = proxy.send_event(UserEvent::Lens(tab, Box::new(lens::Step::Placed(answer, fetch))));
        });
    }

    fn lens_capture(&mut self, tab: TabId, answer: String) {
        let Some(ui) = &self.ui else { return };
        let proxy = self.proxy.clone();
        ui.host.capture(
            tab,
            Box::new(move |png| {
                trace::note(&format!("lens\tcaptured\t{}", png.len()));
                // Cut on a thread of its own: a picture of a 4K screen
                // takes a while to read.
                std::thread::spawn(move || {
                    let ready = lens::cut(&png, &answer);
                    let _ = proxy.send_event(UserEvent::Lens(tab, Box::new(lens::Step::Ready(ready))));
                });
            }),
        );
    }

    /// Send the picture to Lens in a new tab beside its page, in front: the
    /// browser posts it as the tab's first page (D-091).
    fn lens_open(&mut self, tab: TabId, (mime, bytes): (&'static str, Vec<u8>)) {
        // The page it came from closed meanwhile.
        let Some(view) = self.ui.as_ref().map(|ui| ui.host.page_size()) else { return };
        if self.tabs.get(tab).is_none() {
            return;
        }
        trace::note(&format!("lens\tready\t{mime}\t{}", bytes.len()));
        let upload = lens::upload(mime, &bytes, self.i18n.lang(), view);
        let new = self.tabs.open_from(tab, &upload.url, "Google Lens", false);
        self.first_post = Some((new, upload.post));
        self.show_active();
        // Handed to the engine with the tab's view, or kept for nobody.
        if self.first_post.take().is_none() {
            trace::note(&format!("lens\tsent\t{mime}\t{}", bytes.len()));
        } else {
            trace::note("lens-failed\tno view for its tab");
        }
    }
}
