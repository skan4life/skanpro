//! Keyboard shortcuts. One table serves every source of key presses: winit
//! (when the shell has the keyboard), the engine's accelerator hook (when a
//! page has it, on Windows) and the macOS menu bar.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    NewTab,
    CloseTab,
    ReopenTab,
    NextTab,
    PrevTab,
    /// 1 to 8 pick a tab by position, 9 picks the last one.
    SelectTab(u8),
    FocusAddress,
    Reload,
    Stop,
    Back,
    Forward,
    History,
    Downloads,
    Settings,
    DevTools,
    MiniPlayer,
    TaskManager,
    /// A window of its own that keeps nothing (D-074).
    NewIncognito,
    /// The settings, at "Clear browsing data".
    ClearData,
    /// The new tab page, in the tab in front (Chrome's Alt+Home).
    Home,
    /// The page alone on the whole screen, or back.
    Fullscreen,
    MoveTabLeft,
    MoveTabRight,
    /// The menu behind the three dots.
    Menu,
    /// The address bar, to search: Chrome's Ctrl+K and Ctrl+E. Many web
    /// apps use these keys, so the page has the first say (`page_first`).
    Search,
    /// The page one size bigger or smaller, or back to the default size
    /// (D-090).
    ZoomIn,
    ZoomOut,
    ZoomReset,
    /// Pin the page in front to the top bar, or take its pin away
    /// (D-093): Chrome's Ctrl+D.
    Pin,
    /// The pinned shortcuts stay out, or come out only when the pointer
    /// comes to the bar: Chrome's Ctrl+Shift+B.
    PinsBar,
    /// The feedback corner (D-190): Chrome's Alt+Shift+I ("Report an issue").
    Feedback,
    Quit,
}

impl Command {
    /// WebView2 performs these itself while a page has the keyboard, and
    /// gives the page the first say (a web app may want F5 for itself).
    /// Stepping in from the accelerator hook would take that away.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn engine_does_it(self) -> bool {
        matches!(self, Command::Reload | Command::DevTools | Command::ZoomIn | Command::ZoomOut)
    }

    /// The page in front gets these keys first, as in Chrome: a web app
    /// that uses them for itself keeps them, and when it does not, the
    /// page's script (page.js) reports the press and the browser acts.
    /// The engine's own Ctrl+0 goes back to the size SKANPro last put,
    /// which may be the site's, not the default (D-090). Ctrl+D is a web
    /// mail's "delete" and an editor's "duplicate line" (D-093).
    pub fn page_first(self) -> bool {
        matches!(self, Command::Search | Command::ZoomReset | Command::Pin | Command::PinsBar)
    }
}

/// A key, whoever reported it. Letters are by position (US layout), so
/// shortcuts keep working on non-Latin layouts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Letter(char),
    Digit(u8),
    Tab,
    Escape,
    F4,
    F5,
    F6,
    F11,
    F12,
    Left,
    Right,
    Home,
    PageUp,
    PageDown,
    Delete,
    Backspace,
    Comma,
    BracketLeft,
    BracketRight,
    /// `=` and `+` share a key on most keyboards.
    Equal,
    Minus,
    NumpadAdd,
    NumpadSubtract,
}

impl Key {
    /// From a W3C `KeyboardEvent.code` name ("KeyT", "Digit1", "ArrowLeft").
    /// winit's key codes print as exactly these names.
    pub fn from_code(code: &str) -> Option<Key> {
        if let Some(rest) = code.strip_prefix("Key") {
            let mut chars = rest.chars();
            return match (chars.next(), chars.next()) {
                (Some(c @ 'A'..='Z'), None) => Some(Key::Letter(c)),
                _ => None,
            };
        }
        // The number pad's digits do what the others do, as in Chrome.
        if let Some(rest) = code.strip_prefix("Digit").or_else(|| code.strip_prefix("Numpad")) {
            if let Ok(n) = rest.parse::<u8>() {
                return (n <= 9).then_some(Key::Digit(n));
            }
        }
        Some(match code {
            "Tab" => Key::Tab,
            "Escape" => Key::Escape,
            "F4" => Key::F4,
            "F5" => Key::F5,
            "F6" => Key::F6,
            "F11" => Key::F11,
            "F12" => Key::F12,
            "ArrowLeft" => Key::Left,
            "ArrowRight" => Key::Right,
            "Home" => Key::Home,
            "PageUp" => Key::PageUp,
            "PageDown" => Key::PageDown,
            "Delete" => Key::Delete,
            "Backspace" => Key::Backspace,
            "Comma" => Key::Comma,
            "BracketLeft" => Key::BracketLeft,
            "BracketRight" => Key::BracketRight,
            "Equal" => Key::Equal,
            "Minus" => Key::Minus,
            "NumpadAdd" => Key::NumpadAdd,
            "NumpadSubtract" => Key::NumpadSubtract,
            _ => return None,
        })
    }

    /// From a Windows virtual-key code, which is what WebView2 reports for
    /// a key pressed inside a page.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn from_virtual_key(vk: u32) -> Option<Key> {
        Some(match vk {
            0x41..=0x5A => Key::Letter(char::from(vk as u8)),
            0x30..=0x39 => Key::Digit((vk - 0x30) as u8),
            // The number pad switches tabs too.
            0x60..=0x69 => Key::Digit((vk - 0x60) as u8),
            0x09 => Key::Tab,
            0x1B => Key::Escape,
            0x73 => Key::F4,
            0x74 => Key::F5,
            0x75 => Key::F6,
            0x7A => Key::F11,
            0x7B => Key::F12,
            0x25 => Key::Left,
            0x27 => Key::Right,
            0x24 => Key::Home,
            0x21 => Key::PageUp,
            0x22 => Key::PageDown,
            0x2E => Key::Delete,
            0x08 => Key::Backspace,
            0xBC => Key::Comma,
            0xDB => Key::BracketLeft,
            0xDD => Key::BracketRight,
            // VK_OEM_PLUS is the key of `=` and `+`, whatever the layout.
            0xBB => Key::Equal,
            0xBD => Key::Minus,
            0x6B => Key::NumpadAdd,
            0x6D => Key::NumpadSubtract,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Chord {
    /// Ctrl on Windows and Linux, Command on macOS.
    pub primary: bool,
    pub shift: bool,
    pub alt: bool,
    /// The physical Control key (differs from `primary` only on macOS).
    pub ctrl: bool,
}

/// The shortcuts of Chrome and Edge (and of Chrome on the Mac), so that
/// hands that know those know these. SKANPro has one window: Ctrl+N opens a
/// tab, and Ctrl+Shift+W closes the window, which ends the browser (its
/// tabs come back at the next start).
pub fn command_for(key: Key, m: Chord) -> Option<Command> {
    use Command::*;
    let mac = cfg!(target_os = "macos");
    let plain = !m.primary && !m.alt && !m.ctrl;
    let primary = m.primary && !m.alt;
    Some(match key {
        Key::Letter('T') if primary && m.shift => ReopenTab,
        Key::Letter('T') if primary => NewTab,
        Key::Letter('N') if primary && m.shift => NewIncognito,
        Key::Letter('N') if primary => NewTab,
        Key::Letter('W') if primary && m.shift => Quit,
        Key::Letter('W') if primary => CloseTab,
        Key::F4 if primary => CloseTab,
        Key::Tab if m.ctrl && m.shift => PrevTab,
        Key::Tab if m.ctrl => NextTab,
        Key::PageDown if m.ctrl && m.shift && !m.alt => MoveTabRight,
        Key::PageUp if m.ctrl && m.shift && !m.alt => MoveTabLeft,
        Key::PageDown if m.ctrl && !m.alt => NextTab,
        Key::PageUp if m.ctrl && !m.alt => PrevTab,
        // The Mac's own: Command+Option+arrows and Command+Shift+brackets.
        Key::Right if mac && m.primary && m.alt && !m.shift => NextTab,
        Key::Left if mac && m.primary && m.alt && !m.shift => PrevTab,
        Key::BracketRight if mac && primary && m.shift => NextTab,
        Key::BracketLeft if mac && primary && m.shift => PrevTab,
        Key::Digit(n @ 1..=9) if primary && !m.shift => SelectTab(n),
        Key::Letter('L') if primary && !m.shift => FocusAddress,
        Key::Letter('D') if m.alt && !m.primary => FocusAddress,
        Key::F6 if plain => FocusAddress,
        Key::Letter('K' | 'E') if primary && !m.shift && !mac => Search,
        Key::Letter('R') if primary => Reload,
        Key::F5 if !m.alt => Reload,
        Key::Left if m.alt && !m.primary => Back,
        Key::Right if m.alt && !m.primary => Forward,
        Key::Home if m.alt && !m.primary && !mac => Home,
        Key::Letter('H') if mac && primary && m.shift => Home,
        // The Mac's own habits. Elsewhere these keys belong to pages
        // (Ctrl+Y is redo, Ctrl+[ outdents in editors).
        Key::BracketLeft if primary && mac => Back,
        Key::BracketRight if primary && mac => Forward,
        Key::Letter('Y') if primary && !m.shift && mac => History,
        Key::Letter('J') if primary && m.shift && mac => Downloads,
        Key::Letter('Q') if primary && mac => Quit,
        // Windows closes a window on Alt+F4 by itself, but not while a
        // page has the keyboard.
        Key::F4 if m.alt && !m.primary && !mac => Quit,
        // Command+H hides the application on a Mac.
        Key::Letter('H') if primary && !m.shift && !mac => History,
        Key::Letter('J') if primary && !m.shift && !mac => Downloads,
        Key::Delete if primary && m.shift && !mac => ClearData,
        Key::Backspace if primary && m.shift && mac => ClearData,
        Key::Comma if primary => Settings,
        Key::Letter('I') if primary && m.shift => DevTools,
        Key::Letter('I') if mac && m.primary && m.alt && !m.shift => DevTools,
        Key::F12 if plain => DevTools,
        Key::F11 if plain && !mac => Fullscreen,
        Key::Letter('F') if mac && m.primary && m.ctrl && !m.alt => Fullscreen,
        Key::Letter('F' | 'E') if m.alt && !m.primary && !m.shift && !mac => Menu,
        // Option+P types a character on a Mac.
        Key::Letter('P') if m.alt && !m.primary && !mac => MiniPlayer,
        // As in Chrome and Edge.
        Key::Escape if m.shift && plain => TaskManager,
        // With or without Shift: `+` is Shift+`=` on many keyboards.
        Key::Equal | Key::NumpadAdd if primary => ZoomIn,
        Key::Minus | Key::NumpadSubtract if primary => ZoomOut,
        Key::Digit(0) if primary && !m.shift => ZoomReset,
        Key::Letter('D') if primary && !m.shift => Pin,
        Key::Letter('B') if primary && m.shift => PinsBar,
        // Option+Shift+I types a character on a Mac.
        Key::Letter('I') if m.alt && m.shift && !m.primary && !mac => Feedback,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: Chord = Chord { primary: true, shift: false, alt: false, ctrl: true };
    const PS: Chord = Chord { primary: true, shift: true, alt: false, ctrl: true };
    const ALT: Chord = Chord { primary: false, shift: false, alt: true, ctrl: false };
    const NONE: Chord = Chord { primary: false, shift: false, alt: false, ctrl: false };

    #[test]
    fn the_shortcuts_people_know() {
        assert_eq!(command_for(Key::Letter('T'), P), Some(Command::NewTab));
        assert_eq!(command_for(Key::Letter('T'), PS), Some(Command::ReopenTab));
        assert_eq!(command_for(Key::Letter('W'), P), Some(Command::CloseTab));
        assert_eq!(command_for(Key::Tab, P), Some(Command::NextTab));
        assert_eq!(command_for(Key::Tab, PS), Some(Command::PrevTab));
        assert_eq!(command_for(Key::Digit(3), P), Some(Command::SelectTab(3)));
        assert_eq!(command_for(Key::Letter('L'), P), Some(Command::FocusAddress));
        assert_eq!(command_for(Key::Left, ALT), Some(Command::Back));
        assert_eq!(command_for(Key::F5, NONE), Some(Command::Reload));
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn the_shortcuts_of_chrome_and_edge() {
        let ctrl_shift = PS;
        assert_eq!(command_for(Key::Letter('H'), P), Some(Command::History));
        assert_eq!(command_for(Key::Letter('J'), P), Some(Command::Downloads));
        assert_eq!(command_for(Key::Letter('N'), ctrl_shift), Some(Command::NewIncognito));
        assert_eq!(command_for(Key::Letter('N'), P), Some(Command::NewTab));
        assert_eq!(command_for(Key::Letter('W'), ctrl_shift), Some(Command::Quit));
        assert_eq!(command_for(Key::Delete, ctrl_shift), Some(Command::ClearData));
        assert_eq!(command_for(Key::PageDown, P), Some(Command::NextTab));
        assert_eq!(command_for(Key::PageUp, P), Some(Command::PrevTab));
        assert_eq!(command_for(Key::PageDown, ctrl_shift), Some(Command::MoveTabRight));
        assert_eq!(command_for(Key::PageUp, ctrl_shift), Some(Command::MoveTabLeft));
        assert_eq!(command_for(Key::Home, ALT), Some(Command::Home));
        assert_eq!(command_for(Key::F11, NONE), Some(Command::Fullscreen));
        assert_eq!(command_for(Key::Letter('F'), ALT), Some(Command::Menu));
        assert_eq!(command_for(Key::Letter('E'), ALT), Some(Command::Menu));
        assert_eq!(command_for(Key::Letter('K'), P), Some(Command::Search));
        assert_eq!(command_for(Key::Letter('E'), P), Some(Command::Search));
        assert!(Command::Search.page_first());
        assert!(!Command::History.page_first());
        // Chrome's "Report an issue" (D-190); Alt+I alone stays the page's.
        assert_eq!(command_for(Key::Letter('I'), Chord { primary: false, shift: true, alt: true, ctrl: false }), Some(Command::Feedback));
        assert_eq!(command_for(Key::Letter('I'), ALT), None);
        // Delete and Home alone are for the page.
        assert_eq!(command_for(Key::Delete, NONE), None);
        assert_eq!(command_for(Key::Home, NONE), None);
        assert_eq!(command_for(Key::Home, P), None);
    }

    #[test]
    fn zoom_keys_as_in_every_browser() {
        assert_eq!(command_for(Key::Equal, P), Some(Command::ZoomIn));
        assert_eq!(command_for(Key::Equal, PS), Some(Command::ZoomIn), "Ctrl and +, which is Shift and =");
        assert_eq!(command_for(Key::NumpadAdd, P), Some(Command::ZoomIn));
        assert_eq!(command_for(Key::Minus, P), Some(Command::ZoomOut));
        assert_eq!(command_for(Key::NumpadSubtract, P), Some(Command::ZoomOut));
        assert_eq!(command_for(Key::Digit(0), P), Some(Command::ZoomReset));
        assert_eq!(Key::from_code("Numpad0"), Some(Key::Digit(0)));
        assert_eq!(Key::from_virtual_key(0x60), Some(Key::Digit(0)));
        assert_eq!(Key::from_virtual_key(0xBB), Some(Key::Equal));
        assert_eq!(Key::from_code("Minus"), Some(Key::Minus));
        // Typing them is typing.
        assert_eq!(command_for(Key::Equal, NONE), None);
        assert_eq!(command_for(Key::Minus, Chord { shift: true, ..NONE }), None);
        assert_eq!(command_for(Key::Digit(0), NONE), None);
        // The engine zooms by itself while a page has the keyboard, after
        // the page; Ctrl+0 is ours once the page leaves it alone.
        assert!(Command::ZoomIn.engine_does_it() && Command::ZoomOut.engine_does_it());
        assert!(Command::ZoomReset.page_first() && !Command::ZoomReset.engine_does_it());
    }

    #[test]
    fn pin_keys_as_in_chrome() {
        assert_eq!(command_for(Key::Letter('D'), P), Some(Command::Pin));
        assert_eq!(command_for(Key::Letter('B'), PS), Some(Command::PinsBar));
        // Alt+D is the address bar's, Ctrl+B a page's (bold), Ctrl+Shift+D
        // nothing of ours.
        assert_eq!(command_for(Key::Letter('D'), ALT), Some(Command::FocusAddress));
        assert_eq!(command_for(Key::Letter('B'), P), None);
        assert_eq!(command_for(Key::Letter('D'), PS), None);
        // A web mail's Ctrl+D (delete) and an editor's (duplicate line)
        // come first.
        assert!(Command::Pin.page_first() && Command::PinsBar.page_first());
        assert!(!Command::Pin.engine_does_it() && !Command::PinsBar.engine_does_it());
    }

    #[test]
    fn plain_typing_is_never_a_shortcut() {
        for c in 'A'..='Z' {
            assert_eq!(command_for(Key::Letter(c), NONE), None);
            assert_eq!(command_for(Key::Letter(c), Chord { shift: true, ..NONE }), None);
        }
        assert_eq!(command_for(Key::Tab, NONE), None);
        assert_eq!(command_for(Key::Left, NONE), None);
    }

    #[test]
    fn key_names_follow_the_dom_code_names() {
        assert_eq!(Key::from_code("KeyT"), Some(Key::Letter('T')));
        assert_eq!(Key::from_code("Digit9"), Some(Key::Digit(9)));
        assert_eq!(Key::from_code("ArrowLeft"), Some(Key::Left));
        assert_eq!(Key::from_code("Keyboard"), None);
        assert_eq!(Key::from_code("Digit12"), None);
        assert_eq!(Key::from_code("Space"), None);
    }

    #[test]
    fn virtual_keys_map_like_code_names() {
        assert_eq!(Key::from_virtual_key(0x54), Some(Key::Letter('T')));
        assert_eq!(Key::from_virtual_key(0x39), Some(Key::Digit(9)));
        assert_eq!(Key::from_virtual_key(0x61), Some(Key::Digit(1)));
        assert_eq!(Key::from_virtual_key(0x09), Some(Key::Tab));
        assert_eq!(Key::from_virtual_key(0x25), Some(Key::Left));
        assert_eq!(Key::from_virtual_key(0x7A), Some(Key::F11));
        assert_eq!(Key::from_virtual_key(0x22), Some(Key::PageDown));
        assert_eq!(Key::from_virtual_key(0x2E), Some(Key::Delete));
        assert_eq!(Key::from_code("PageDown"), Some(Key::PageDown));
        assert_eq!(Key::from_code("F11"), Some(Key::F11));
        assert_eq!(Key::from_virtual_key(0x20), None);
        assert_eq!(Key::from_virtual_key(0x10), None);
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn keys_that_pages_use_stay_with_the_page() {
        // Redo, and indenting in web editors.
        assert_eq!(command_for(Key::Letter('Y'), P), None);
        assert_eq!(command_for(Key::BracketLeft, P), None);
        assert_eq!(command_for(Key::BracketRight, P), None);
        assert_eq!(command_for(Key::Letter('H'), P), Some(Command::History));
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn alt_f4_quits_and_ctrl_f4_closes_a_tab() {
        let alt = Chord { primary: false, shift: false, alt: true, ctrl: false };
        assert_eq!(command_for(Key::F4, alt), Some(Command::Quit));
        assert_eq!(command_for(Key::F4, P), Some(Command::CloseTab));
        assert_eq!(command_for(Key::F4, Chord::default()), None);
    }

    #[test]
    fn altgr_combinations_are_left_alone() {
        // AltGr arrives as Ctrl+Alt on Windows; it types characters.
        let altgr = Chord { primary: true, shift: false, alt: true, ctrl: true };
        assert_eq!(command_for(Key::Letter('T'), altgr), None);
        assert_eq!(command_for(Key::Letter('L'), altgr), None);
    }
}
