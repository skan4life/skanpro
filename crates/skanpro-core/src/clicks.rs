//! What a click asks for when a page opens a tab with it: the tab in front,
//! or behind the page the person is on (the middle button, or Ctrl with a
//! click, as in every browser).
//!
//! The engines do not all say which it was. Where one does not, the browser
//! keeps the last mouse button that the system reported going down over a
//! page, never what a page says about itself, and reads the answer off that.

use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Other,
}

/// A mouse button going down over a page, and what was held on the keyboard
/// at that moment. `primary` is Ctrl, or Command on macOS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Press {
    pub button: MouseButton,
    pub primary: bool,
    pub shift: bool,
}

/// A tab asked for longer than this after the last button went down does
/// not come from that click (a button can be held for a moment, and a page
/// may take one to answer; a script that opens a window seconds later is
/// not the click's doing any more).
pub const CLICK_MEMORY: Duration = Duration::from_secs(3);

/// Does a tab that a page asks for now open behind the page in front?
/// `press`: the last button that went down over the page and how long ago
/// that was. `primary`, `shift`: what is held on the keyboard right now,
/// which counts when no click is behind the request (a link followed with
/// Ctrl+Enter).
pub fn opens_behind(press: Option<(Press, Duration)>, primary: bool, shift: bool) -> bool {
    match press.filter(|(_, ago)| *ago <= CLICK_MEMORY) {
        Some((press, _)) => !press.shift && (press.button == MouseButton::Middle || (press.button == MouseButton::Left && press.primary)),
        None => primary && !shift,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JUST_NOW: Duration = Duration::from_millis(120);

    fn click(button: MouseButton, primary: bool, shift: bool) -> Option<(Press, Duration)> {
        Some((Press { button, primary, shift }, JUST_NOW))
    }

    #[test]
    fn a_plain_click_opens_in_front() {
        assert!(!opens_behind(click(MouseButton::Left, false, false), false, false));
        assert!(!opens_behind(None, false, false));
    }

    #[test]
    fn the_middle_button_and_ctrl_with_a_click_open_behind() {
        assert!(opens_behind(click(MouseButton::Middle, false, false), false, false));
        assert!(opens_behind(click(MouseButton::Left, true, false), false, false));
        assert!(opens_behind(click(MouseButton::Middle, true, false), false, false));
    }

    #[test]
    fn shift_brings_the_tab_to_the_front() {
        assert!(!opens_behind(click(MouseButton::Middle, false, true), false, false));
        assert!(!opens_behind(click(MouseButton::Left, true, true), false, false));
        // Shift alone asks for a window of its own elsewhere: a tab in front here.
        assert!(!opens_behind(click(MouseButton::Left, false, true), false, false));
    }

    /// The engine decides when the button comes up; by the time it asks us
    /// the fingers may be off the keys again, or on other ones.
    #[test]
    fn the_keys_held_with_the_click_count_not_the_ones_held_afterwards() {
        assert!(opens_behind(click(MouseButton::Left, true, false), false, true));
        assert!(!opens_behind(click(MouseButton::Left, false, false), true, false));
        assert!(!opens_behind(click(MouseButton::Middle, false, true), true, false));
    }

    /// A link followed from the keyboard (Ctrl+Enter) has no click behind it.
    #[test]
    fn without_a_click_the_keys_held_now_count() {
        assert!(opens_behind(None, true, false));
        assert!(!opens_behind(None, true, true));
        assert!(!opens_behind(None, false, true));
        let long_ago = Some((Press { button: MouseButton::Middle, primary: false, shift: false }, CLICK_MEMORY + Duration::from_millis(1)));
        assert!(!opens_behind(long_ago, false, false));
        assert!(opens_behind(long_ago, true, false));
        let just_in_time = Some((Press { button: MouseButton::Middle, primary: false, shift: false }, CLICK_MEMORY));
        assert!(opens_behind(just_in_time, false, false));
    }

    /// The right button opens a menu, whatever is held with it.
    #[test]
    fn another_button_asks_for_nothing() {
        assert!(!opens_behind(click(MouseButton::Other, false, false), false, false));
        assert!(!opens_behind(click(MouseButton::Other, true, false), false, false));
    }
}
