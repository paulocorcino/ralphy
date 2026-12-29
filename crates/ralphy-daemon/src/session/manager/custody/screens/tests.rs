use std::sync::Arc;

use super::super::tests::{custody_file, orphan, read_record, spawn, store};
use super::*;

#[tokio::test(flavor = "multi_thread")]
async fn save_screens_writes_each_console_screen() {
    let (_dir, ids) = store();
    let manager = Arc::new(SessionManager::continuing(ids.clone()));
    spawn(&manager);
    manager.save_screens();
    let screen = custody_file(&ids).with_file_name("rec-1.screen");
    assert!(screen.is_file(), "the screen file is written");
    assert!(
        read_record(&ids).consoles[0].screen,
        "the entry says it has a screen"
    );
}

#[test]
fn a_saved_screen_reads_back_as_its_text() {
    let (_dir, ids) = store();
    let custody = Custody::load(custody_file(&ids));
    custody.entries().push(orphan(1, 42));
    let mut screen = Screen::new(6, 20, SCROLLBACK_LINES);
    screen.feed(b"hello\r\n\x1b[31mred\x1b[0m line\r\nlast");
    let text = screen.text();
    custody.save_screens(&[(7, "rec-1".to_owned(), screen_file(&mut screen))]);
    assert_eq!(
        custody.saved_screen_text("rec-1").as_deref(),
        Some(text.as_str())
    );
}

#[test]
fn forgetting_an_entry_deletes_its_screen() {
    let (_dir, ids) = store();
    let custody = Custody::load(custody_file(&ids));
    custody.entries().push(orphan(1, 42));
    let mut screen = Screen::new(6, 20, SCROLLBACK_LINES);
    custody.save_screens(&[(7, "rec-1".to_owned(), screen_file(&mut screen))]);
    let file = custody_file(&ids).with_file_name("rec-1.screen");
    assert!(file.is_file());
    custody.forget(7);
    assert!(!file.exists(), "the screen file is deleted with its entry");
}
