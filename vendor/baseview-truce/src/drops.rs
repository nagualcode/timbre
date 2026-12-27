//! Files dropped on a window. (Added by Jardim Sonoro; see JARDIM.md.)
//!
//! truce-egui passes on what a mouse and a keyboard do and leaves out what is
//! dragged over the window. So a drop goes in as a letter: one of three from
//! the private use area, which no keyboard has, sent to the window it belongs
//! to. The paths themselves wait here until that window comes for them.

use crate::{DropData, DropEffect, Event, EventStatus, MouseEvent};
use keyboard_types::{Code, Key, KeyState, KeyboardEvent, Location, Modifiers};
use std::path::PathBuf;
use std::sync::Mutex;

/// Files are being held over the window …
pub const OVER: &str = "\u{F0D1}";
/// … have been taken away again …
pub const LEFT: &str = "\u{F0D2}";
/// … or let go: [`take`] has them.
pub const DROPPED: &str = "\u{F0D3}";

static WAITING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// What was dropped last. Empty when somebody has been here before.
pub fn take() -> Vec<PathBuf> {
    WAITING.lock().map(|mut w| std::mem::take(&mut *w)).unwrap_or_default()
}

fn letter(which: &str) -> Event {
    Event::Keyboard(KeyboardEvent { state: KeyState::Down, key: Key::Character(which.into()), code: Code::Unidentified, location: Location::Standard, modifiers: Modifiers::empty(), repeat: false, is_composing: false })
}

/// Hands a drag to the window as a letter, anything else as it is.
#[allow(dead_code)]
pub(crate) fn route(event: MouseEvent, mut tell: impl FnMut(Event) -> EventStatus) -> EventStatus {
    let files = |d: &DropData| matches!(d, DropData::Files(f) if !f.is_empty());
    let yes = EventStatus::AcceptDrop(DropEffect::Copy);
    match event {
        MouseEvent::DragEntered { data, .. } if files(&data) => {
            tell(letter(OVER));
            yes
        }
        MouseEvent::DragMoved { data, .. } if files(&data) => yes,
        MouseEvent::DragEntered { .. } | MouseEvent::DragMoved { .. } => EventStatus::Ignored,
        MouseEvent::DragLeft => {
            tell(letter(LEFT));
            EventStatus::Ignored
        }
        MouseEvent::DragDropped { data: DropData::Files(f), .. } => {
            if let Ok(mut w) = WAITING.lock() {
                *w = f;
            }
            tell(letter(DROPPED));
            yes
        }
        MouseEvent::DragDropped { .. } => EventStatus::Ignored,
        other => tell(Event::Mouse(other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Point;

    fn heard(e: MouseEvent) -> (Vec<String>, EventStatus) {
        let mut said = vec![];
        let s = route(e, |e| {
            if let Event::Keyboard(KeyboardEvent { key: Key::Character(c), .. }) = e {
                said.push(c.to_string());
            }
            EventStatus::Ignored
        });
        (said, s)
    }

    #[test]
    fn a_drop_arrives_as_a_letter_and_its_paths_once() {
        let (position, modifiers) = (Point::new(1.0, 2.0), Modifiers::empty());
        let files = || DropData::Files(vec!["/a/violin.wav".into()]);
        let yes = EventStatus::AcceptDrop(DropEffect::Copy);
        assert_eq!(heard(MouseEvent::DragEntered { position, modifiers, data: files() }), (vec![OVER.to_string()], yes));
        assert_eq!(heard(MouseEvent::DragMoved { position, modifiers, data: files() }), (vec![], yes));
        assert_eq!(heard(MouseEvent::DragEntered { position, modifiers, data: DropData::None }), (vec![], EventStatus::Ignored));
        assert_eq!(heard(MouseEvent::DragLeft), (vec![LEFT.to_string()], EventStatus::Ignored));
        assert_eq!(heard(MouseEvent::DragDropped { position, modifiers, data: files() }), (vec![DROPPED.to_string()], yes));
        assert_eq!(take(), vec![PathBuf::from("/a/violin.wav")]);
        assert!(take().is_empty());
    }
}
