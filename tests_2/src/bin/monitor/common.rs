use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers};

pub const ADDR: &str = "0.0.0.0:8080";

pub fn is_quit(event: &Event) -> bool {
    matches!(
        event,
        Event::Key(key) if key.kind == KeyEventKind::Press && (key.code == KeyCode::Esc || (key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL)))
    )
}
