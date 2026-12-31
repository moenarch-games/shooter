//! Typing into a text field the game draws itself. Natively the window's keys type. In the browser
//! an unseen `<input id="typing">` over the drawn field has the focus ([`crate::web::type_into`]):
//! a phone opens its keyboard for it, and pasting, dead keys and the arrow keys work. The game
//! reads it every frame and draws what it holds, so no dialog of the browser's ever opens.

use std::ops::Range;

/// The most characters a field takes.
pub const MOST: u32 = 512;

/// What the page's input holds this frame.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Typed {
    pub text: String,
    /// What is selected in `text`, in bytes: empty at the caret.
    pub selection: Range<usize>,
    /// How the typing ended, if it did.
    pub end: Option<End>,
}

/// How typing ended.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum End {
    /// Enter (or Tab).
    Enter,
    /// Escape: what was typed is dropped.
    Escape,
    /// The focus went elsewhere: a click beside the field.
    Away,
}

/// The byte range of `text` for a selection the page gives in UTF-16 units.
#[must_use]
pub fn selection(text: &str, start: u32, end: u32) -> Range<usize> {
    let byte = |units: u32| {
        let mut before = 0;
        text.char_indices()
            .find(|(_, character)| {
                let here = before;
                before += character.len_utf16();
                here >= units as usize
            })
            .map_or(text.len(), |(at, _)| at)
    };
    let start = byte(start);
    start..byte(end).max(start)
}

/// The part of `text` that fits `room`, `width` measuring it: its end, moved left only as far as
/// `caret` needs to show.
#[must_use]
pub fn shown(text: &str, caret: usize, room: f32, width: impl Fn(&str) -> f32) -> Range<usize> {
    let mut start = 0;
    while start < caret && width(&text[start..]) > room {
        start += text[start..].chars().next().map_or(1, char::len_utf8);
    }
    let mut end = text.len();
    while end > caret && width(&text[start..end]) > room {
        end -= text[..end].chars().next_back().map_or(1, char::len_utf8);
    }
    start..end
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pages_selection_lands_on_characters() {
        // Two UTF-16 units and four bytes for the robot, one and two for the umlaut.
        let text = "a🤖ü";
        assert_eq!(selection(text, 0, 0), 0..0);
        assert_eq!(selection(text, 1, 3), 1..5);
        assert_eq!(selection(text, 4, 4), 7..7);
        assert_eq!(selection(text, 9, 9), 7..7);
    }

    #[test]
    #[allow(clippy::cast_precision_loss)]
    fn a_long_text_shows_its_end_or_the_caret() {
        let width = |text: &str| text.chars().count() as f32;
        assert_eq!(shown("abc", 3, 5.0, width), 0..3);
        assert_eq!(shown("abcdefgh", 8, 5.0, width), 3..8);
        assert_eq!(shown("abcdefgh", 0, 5.0, width), 0..5);
        assert_eq!(shown("abcdefgh", 2, 5.0, width), 2..7);
        assert_eq!(shown("", 0, 5.0, width), 0..0);
    }
}
