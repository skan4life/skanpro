//! The single-line text field behind the address bar: caret, selection,
//! clipboard, IME preedit and inline completion.

use crate::canvas::{Canvas, RectF};
use crate::text::{TextEngine, REGULAR};
use crate::theme::Theme;
use crate::{Clipboard, EditKey, Mods};

/// What a key press did, as far as the owner of the field cares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldEvent {
    None,
    /// Text was inserted: a good moment to offer a completion.
    Typed,
    /// Text was removed or replaced without typing.
    Edited,
    Submit,
    Cancel,
}

#[derive(Default)]
pub struct TextField {
    text: String,
    /// Caret position (byte index into `text`).
    cursor: usize,
    /// The other end of the selection; equal to `cursor` when nothing is selected.
    anchor: usize,
    /// IME composition text shown at the caret but not yet committed.
    preedit: String,
    scroll: f32,
    blink: f32,
    selecting: bool,
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl TextField {
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Nothing typed and nothing being composed: room for a placeholder.
    pub fn is_blank(&self) -> bool {
        self.text.is_empty() && self.preedit.is_empty()
    }

    pub fn set_text(&mut self, text: &str) {
        self.text = text.replace(['\n', '\r'], " ");
        self.cursor = self.text.len();
        self.anchor = self.cursor;
        self.preedit.clear();
        self.scroll = 0.0;
        self.blink = 0.0;
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.cursor = self.text.len();
        self.blink = 0.0;
    }

    pub fn selection(&self) -> (usize, usize) {
        (self.cursor.min(self.anchor), self.cursor.max(self.anchor))
    }

    pub fn has_selection(&self) -> bool {
        self.cursor != self.anchor
    }

    fn delete_selection(&mut self) -> bool {
        let (a, b) = self.selection();
        if a == b {
            return false;
        }
        self.text.replace_range(a..b, "");
        self.cursor = a;
        self.anchor = a;
        true
    }

    /// Insert text at the caret, replacing the selection.
    pub fn insert(&mut self, s: &str) {
        let clean: String = s.chars().filter(|c| !c.is_control()).collect();
        self.delete_selection();
        self.text.insert_str(self.cursor, &clean);
        self.cursor += clean.len();
        self.anchor = self.cursor;
        self.blink = 0.0;
    }

    pub fn set_preedit(&mut self, s: &str) {
        if !s.is_empty() {
            self.delete_selection();
        }
        self.preedit = s.to_string();
        self.blink = 0.0;
    }

    fn prev_boundary(&self, from: usize, word: bool) -> usize {
        let mut it = self.text[..from].char_indices().rev().peekable();
        let Some((mut i, first)) = it.next() else { return 0 };
        if !word {
            return i;
        }
        // Skip separators, then the word before them.
        let mut in_word = is_word(first);
        for (j, c) in it {
            if is_word(c) {
                in_word = true;
            } else if in_word {
                break;
            }
            i = j;
        }
        i
    }

    fn next_boundary(&self, from: usize, word: bool) -> usize {
        let mut it = self.text[from..].char_indices();
        let Some((_, first)) = it.next() else { return self.text.len() };
        if !word {
            return from + first.len_utf8();
        }
        let mut seen_word = is_word(first);
        for (j, c) in it {
            if is_word(c) {
                seen_word = true;
            } else if seen_word {
                return from + j;
            }
        }
        self.text.len()
    }

    fn move_to(&mut self, index: usize, extend: bool) {
        self.cursor = index;
        if !extend {
            self.anchor = index;
        }
        self.blink = 0.0;
    }

    pub fn key(&mut self, key: EditKey, mods: Mods, clipboard: &mut dyn Clipboard) -> FieldEvent {
        let (a, b) = self.selection();
        match key {
            EditKey::Left => {
                let to = if self.has_selection() && !mods.shift { a } else { self.prev_boundary(self.cursor, mods.word) };
                self.move_to(to, mods.shift);
            }
            EditKey::Right => {
                let to = if self.has_selection() && !mods.shift { b } else { self.next_boundary(self.cursor, mods.word) };
                self.move_to(to, mods.shift);
            }
            EditKey::Home => self.move_to(0, mods.shift),
            EditKey::End => self.move_to(self.text.len(), mods.shift),
            EditKey::Backspace | EditKey::Delete => {
                if !self.delete_selection() {
                    let (from, to) = if key == EditKey::Backspace {
                        (self.prev_boundary(self.cursor, mods.word), self.cursor)
                    } else {
                        (self.cursor, self.next_boundary(self.cursor, mods.word))
                    };
                    if from == to {
                        return FieldEvent::None;
                    }
                    self.text.replace_range(from..to, "");
                    self.move_to(from, false);
                }
                self.blink = 0.0;
                return FieldEvent::Edited;
            }
            EditKey::SelectAll => self.select_all(),
            EditKey::Copy | EditKey::Cut => {
                if a != b {
                    clipboard.set(&self.text[a..b]);
                    if key == EditKey::Cut {
                        self.delete_selection();
                        return FieldEvent::Edited;
                    }
                }
            }
            EditKey::Paste => {
                if let Some(s) = clipboard.get() {
                    // A pasted address often carries stray whitespace or a line break.
                    self.insert(s.trim());
                    return FieldEvent::Edited;
                }
            }
            EditKey::Enter => return FieldEvent::Submit,
            EditKey::Escape => return FieldEvent::Cancel,
            // For the rows under the field; the shell turns them into Home
            // and End when there are none.
            EditKey::Up | EditKey::Down => {}
        }
        FieldEvent::None
    }

    /// The part of the text the user actually typed, without a completion
    /// that is still selected after the caret.
    pub fn typed(&self) -> &str {
        if self.anchor == self.text.len() && self.cursor < self.anchor {
            &self.text[..self.cursor]
        } else {
            &self.text
        }
    }

    /// Show `full` as an inline completion: the remainder appears selected
    /// after the caret, so typing on replaces it and Enter accepts it.
    pub fn offer_completion(&mut self, full: &str) {
        let typed = self.text.len();
        let at_end = self.cursor == typed && self.anchor == typed && self.preedit.is_empty();
        if !at_end || full.len() <= typed || !full.is_char_boundary(typed) || !full[..typed].eq_ignore_ascii_case(&self.text) {
            return;
        }
        self.text.push_str(&full[typed..]);
        self.cursor = typed;
        self.anchor = self.text.len();
    }

    /// The text as displayed: the committed text with any IME composition
    /// spliced in at the caret. Returns it with the caret's byte index.
    fn shown(&self) -> (String, usize) {
        if self.preedit.is_empty() {
            return (self.text.clone(), self.cursor);
        }
        let mut s = self.text.clone();
        s.insert_str(self.cursor, &self.preedit);
        (s, self.cursor + self.preedit.len())
    }

    /// Pointer pressed at `x` logical pixels from the left edge of the text area.
    pub fn pointer_down(&mut self, x: f32, clicks: u8, shift: bool, engine: &mut TextEngine, size: f32, scale: f32) {
        let line = engine.line(&self.text, size * scale, REGULAR, None);
        let index = line.index_at((x + self.scroll) * scale, self.text.len());
        match clicks {
            2 => {
                let start = self.prev_boundary(self.next_boundary(index, false).min(self.text.len()), true);
                self.anchor = start;
                self.cursor = self.next_boundary(start, true);
            }
            n if n >= 3 => self.select_all(),
            _ => {
                self.move_to(index, shift);
                self.selecting = true;
            }
        }
        self.blink = 0.0;
    }

    pub fn pointer_drag(&mut self, x: f32, engine: &mut TextEngine, size: f32, scale: f32) {
        if self.selecting {
            let line = engine.line(&self.text, size * scale, REGULAR, None);
            self.cursor = line.index_at((x + self.scroll) * scale, self.text.len());
            self.blink = 0.0;
        }
    }

    pub fn pointer_up(&mut self) {
        self.selecting = false;
    }

    /// Advance the caret blink. Returns true when the caret changed state.
    pub fn tick(&mut self, dt: f32) -> bool {
        let before = self.caret_visible();
        self.blink += dt;
        before != self.caret_visible()
    }

    fn caret_visible(&self) -> bool {
        self.blink % 1.06 < 0.53
    }

    /// Where the caret is, in logical pixels relative to the text area
    /// (for placing the IME candidate window).
    pub fn caret_offset(&self, engine: &mut TextEngine, size: f32, scale: f32) -> f32 {
        let (shown, caret) = self.shown();
        engine.line(&shown, size * scale, REGULAR, None).caret_x(caret) / scale - self.scroll
    }

    pub fn paint(&mut self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme, area: RectF, size: f32) {
        let s = canvas.scale;
        let (shown, caret) = self.shown();
        let line = engine.line(&shown, size * s, REGULAR, None);
        let caret_x = line.caret_x(caret) / s;

        // Keep the caret in view.
        let room = (area.w - 2.0).max(1.0);
        if caret_x - self.scroll > room {
            self.scroll = caret_x - room;
        }
        if caret_x - self.scroll < 0.0 {
            self.scroll = caret_x;
        }
        self.scroll = self.scroll.clamp(0.0, (line.width / s - room).max(0.0));

        let clip = canvas.clip_for(area);
        let band = RectF::new(0.0, area.cy() - size * 0.78, 0.0, size * 1.56);
        let (a, b) = self.selection();
        if a != b && self.preedit.is_empty() {
            let x0 = (area.x + line.caret_x(a) / s - self.scroll).max(area.x);
            let x1 = (area.x + line.caret_x(b) / s - self.scroll).min(area.right());
            if x1 > x0 {
                canvas.rrect(RectF::new(x0, band.y, x1 - x0, band.h), 3.0, theme.selection);
            }
        }
        let top = (area.cy() * s - line.height / 2.0).round() as i32;
        engine.draw_line(canvas, &line, ((area.x - self.scroll) * s).round() as i32, top, theme.ink, clip);
        if !self.preedit.is_empty() {
            // Underline the composition so it reads as "not committed yet".
            let x0 = area.x + line.caret_x(self.cursor) / s - self.scroll;
            canvas.rect(RectF::new(x0, band.bottom() - 3.0, caret_x - self.scroll - (x0 - area.x), 1.0), theme.ink2);
        }
        if self.caret_visible() {
            let x = area.x + caret_x - self.scroll;
            if x >= area.x - 1.0 && x <= area.right() + 1.0 {
                canvas.rrect(RectF::new(x - 0.75, band.y + 1.0, 1.5, band.h - 2.0), 0.75, theme.accent);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MemoryClipboard;

    fn field(text: &str) -> TextField {
        let mut f = TextField::default();
        f.set_text(text);
        f
    }

    const NONE: Mods = Mods { shift: false, primary: false, word: false };
    const SHIFT: Mods = Mods { shift: true, primary: false, word: false };
    const WORD: Mods = Mods { shift: false, primary: false, word: true };

    #[test]
    fn typing_replaces_the_selection() {
        let mut f = field("hello world");
        f.select_all();
        f.insert("xin chào");
        assert_eq!(f.text(), "xin chào");
        assert!(!f.has_selection());
    }

    #[test]
    fn backspace_handles_multibyte_characters() {
        let mut f = field("phở");
        let mut clip = MemoryClipboard::default();
        assert_eq!(f.key(EditKey::Backspace, NONE, &mut clip), FieldEvent::Edited);
        assert_eq!(f.text(), "ph");
        f.key(EditKey::Backspace, NONE, &mut clip);
        f.key(EditKey::Backspace, NONE, &mut clip);
        assert_eq!(f.key(EditKey::Backspace, NONE, &mut clip), FieldEvent::None);
    }

    #[test]
    fn word_motion_stops_at_url_separators() {
        let mut f = field("vnexpress.net/the-thao");
        let mut clip = MemoryClipboard::default();
        f.key(EditKey::Backspace, WORD, &mut clip);
        assert_eq!(f.text(), "vnexpress.net/the-");
        f.key(EditKey::Home, NONE, &mut clip);
        f.key(EditKey::Right, WORD, &mut clip);
        f.key(EditKey::Delete, WORD, &mut clip);
        assert_eq!(f.text(), "vnexpress/the-");
    }

    #[test]
    fn copy_cut_paste_round_trip() {
        let mut f = field("abc def");
        let mut clip = MemoryClipboard::default();
        f.key(EditKey::Left, Mods { shift: true, primary: false, word: true }, &mut clip);
        f.key(EditKey::Cut, NONE, &mut clip);
        assert_eq!((f.text(), clip.0.as_str()), ("abc ", "def"));
        f.key(EditKey::Home, NONE, &mut clip);
        clip.0 = "  pasted\n".into();
        f.key(EditKey::Paste, NONE, &mut clip);
        assert_eq!(f.text(), "pastedabc ");
    }

    #[test]
    fn shift_arrows_select_and_plain_arrows_collapse() {
        let mut f = field("abcd");
        let mut clip = MemoryClipboard::default();
        f.key(EditKey::Left, SHIFT, &mut clip);
        f.key(EditKey::Left, SHIFT, &mut clip);
        assert_eq!(f.selection(), (2, 4));
        f.key(EditKey::Left, NONE, &mut clip);
        assert_eq!(f.selection(), (2, 2));
    }

    #[test]
    fn completion_is_selected_after_the_caret() {
        let mut f = field("");
        f.insert("yo");
        f.offer_completion("youtube.com");
        assert_eq!(f.text(), "youtube.com");
        assert_eq!(f.typed(), "yo");
        assert_eq!(f.selection(), (2, 11));
        // Typing on replaces the suggestion.
        f.insert("u");
        assert_eq!(f.text(), "you");
        // A completion that does not extend what was typed is ignored.
        f.offer_completion("yahoo.com");
        assert_eq!(f.text(), "you");
        // Backspace removes only the suggestion.
        f.offer_completion("YouTube.com");
        let mut clip = MemoryClipboard::default();
        f.key(EditKey::Backspace, NONE, &mut clip);
        assert_eq!(f.text(), "you");
    }

    #[test]
    fn control_characters_never_enter_the_text() {
        let mut f = field("");
        f.insert("a\tb\u{8}c\n");
        assert_eq!(f.text(), "abc");
    }
}
