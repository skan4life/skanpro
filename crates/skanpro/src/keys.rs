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
    Quit,
}

impl Command {
    /// WebView2 performs these itself while a page has the keyboard, and
    /// gives the page the first say (a web app may want F5 for itself).
    /// Stepping in from the accelerator hook would take that away.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn engine_does_it(self) -> bool {
        matches!(self, Command::Reload | Command::DevTools)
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
    F12,
    Left,
    Right,
    Comma,
    BracketLeft,
    BracketRight,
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
        if let Some(rest) = code.strip_prefix("Digit") {
            return rest.parse::<u8>().ok().filter(|n| *n <= 9).map(Key::Digit);
        }
        Some(match code {
            "Tab" => Key::Tab,
            "Escape" => Key::Escape,
            "F4" => Key::F4,
            "F5" => Key::F5,
            "F6" => Key::F6,
            "F12" => Key::F12,
            "ArrowLeft" => Key::Left,
            "ArrowRight" => Key::Right,
            "Comma" => Key::Comma,
            "BracketLeft" => Key::BracketLeft,
            "BracketRight" => Key::BracketRight,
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
            0x7B => Key::F12,
            0x25 => Key::Left,
            0x27 => Key::Right,
            0xBC => Key::Comma,
            0xDB => Key::BracketLeft,
            0xDD => Key::BracketRight,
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

pub fn command_for(key: Key, m: Chord) -> Option<Command> {
    use Command::*;
    let mac = cfg!(target_os = "macos");
    let plain = !m.primary && !m.alt && !m.ctrl;
    let primary = m.primary && !m.alt;
    Some(match key {
        Key::Letter('T') if primary && m.shift => ReopenTab,
        Key::Letter('T') if primary => NewTab,
        Key::Letter('W') if primary && !m.shift => CloseTab,
        Key::F4 if primary => CloseTab,
        Key::Tab if m.ctrl && m.shift => PrevTab,
        Key::Tab if m.ctrl => NextTab,
        Key::Digit(n @ 1..=9) if primary && !m.shift => SelectTab(n),
        Key::Letter('L') if primary && !m.shift => FocusAddress,
        Key::Letter('D') if m.alt && !m.primary => FocusAddress,
        Key::F6 if plain => FocusAddress,
        Key::Letter('R') if primary => Reload,
        Key::F5 if !m.alt => Reload,
        Key::Left if m.alt && !m.primary => Back,
        Key::Right if m.alt && !m.primary => Forward,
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
        Key::Comma if primary => Settings,
        Key::Letter('I') if primary && m.shift => DevTools,
        Key::F12 if plain => DevTools,
        // Option+P types a character on a Mac.
        Key::Letter('P') if m.alt && !m.primary && !mac => MiniPlayer,
        // As in Chrome and Edge.
        Key::Escape if m.shift && plain => TaskManager,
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
