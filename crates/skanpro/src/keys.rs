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
    Quit,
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
        Key::BracketLeft if primary => Back,
        Key::BracketRight if primary => Forward,
        Key::Letter('H') if primary && !m.shift => History,
        Key::Letter('Y') if primary && !m.shift => History,
        Key::Letter('J') if primary && !m.shift => Downloads,
        Key::Comma if primary => Settings,
        Key::Letter('I') if primary && m.shift => DevTools,
        Key::F12 if plain => DevTools,
        Key::Letter('P') if m.alt && !m.primary => MiniPlayer,
        Key::Letter('Q') if primary && cfg!(target_os = "macos") => Quit,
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
    fn altgr_combinations_are_left_alone() {
        // AltGr arrives as Ctrl+Alt on Windows; it types characters.
        let altgr = Chord { primary: true, shift: false, alt: true, ctrl: true };
        assert_eq!(command_for(Key::Letter('T'), altgr), None);
        assert_eq!(command_for(Key::Letter('L'), altgr), None);
    }
}
