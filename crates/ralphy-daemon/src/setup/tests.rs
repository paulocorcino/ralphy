use std::path::Path;

use super::*;
use crate::identity::{self, AVATARS};

fn identity_in(store: &Path) -> identity::Identity {
    identity::load_from(&store.join("daemon.toml"))
        .unwrap()
        .expect("the store holds an identity")
}

fn pending_code(start: FirstStart) -> SetupCode {
    match start {
        FirstStart::Pending(code) => code,
        FirstStart::Done => panic!("expected a pending setup"),
    }
}

#[test]
fn a_first_start_on_an_empty_store_names_the_daemon() {
    let store = tempfile::tempdir().unwrap();
    let start = first_start(store.path(), "MyBox.example.com").unwrap();
    assert!(matches!(start, FirstStart::Pending(_)));
    let id = identity_in(store.path());
    assert_eq!(id.name, "mybox");
    assert!(
        AVATARS.contains(&id.avatar.as_str()),
        "avatar {}",
        id.avatar
    );
}

#[test]
fn a_store_with_an_identity_and_no_setup_state_reads_as_done() {
    let store = tempfile::tempdir().unwrap();
    let toml = store.path().join("daemon.toml");
    identity::baptize(&toml, "anvil".to_owned(), AVATARS[0].to_owned()).unwrap();
    assert!(read_state(store.path()).unwrap().is_done());
    assert!(matches!(
        first_start(store.path(), "host").unwrap(),
        FirstStart::Done
    ));
    assert!(!store.path().join("setup-code").exists());
}

#[test]
fn a_second_start_keeps_the_name_and_the_id() {
    let store = tempfile::tempdir().unwrap();
    first_start(store.path(), "MyBox").unwrap();
    let first = identity_in(store.path());
    first_start(store.path(), "OtherBox").unwrap();
    let second = identity_in(store.path());
    assert_eq!(first.name, second.name);
    assert_eq!(first.id, second.id);
}

#[test]
fn each_start_while_pending_writes_a_new_code() {
    let store = tempfile::tempdir().unwrap();
    let first = pending_code(first_start(store.path(), "MyBox").unwrap());
    let second = pending_code(first_start(store.path(), "MyBox").unwrap());
    assert!(!code_matches(store.path(), first.expose()).unwrap());
    assert!(code_matches(store.path(), second.expose()).unwrap());
}

#[test]
fn the_setup_code_file_is_owner_only() {
    let store = tempfile::tempdir().unwrap();
    first_start(store.path(), "MyBox").unwrap();
    let path = store.path().join("setup-code");
    assert!(crate::owner_only::is_owner_only(&path).unwrap());
}

#[test]
fn an_unreadable_setup_state_is_an_error() {
    let store = tempfile::tempdir().unwrap();
    std::fs::write(store.path().join("setup.toml"), "status = \"maybe\"\n").unwrap();
    let err = read_state(store.path()).unwrap_err();
    assert!(format!("{err:#}").contains("setup.toml"), "{err:#}");
}

#[test]
fn finishing_the_setup_deletes_the_code() {
    let store = tempfile::tempdir().unwrap();
    first_start(store.path(), "MyBox").unwrap();
    finish(store.path()).unwrap();
    assert!(read_state(store.path()).unwrap().is_done());
    assert!(!store.path().join("setup-code").exists());
    assert!(matches!(
        first_start(store.path(), "MyBox").unwrap(),
        FirstStart::Done
    ));
    finish(store.path()).unwrap();
}

#[test]
fn the_setup_code_debug_output_holds_no_code() {
    let store = tempfile::tempdir().unwrap();
    let code = pending_code(first_start(store.path(), "MyBox").unwrap());
    assert_eq!(code.expose().len(), 32);
    assert!(!format!("{code:?}").contains(code.expose()));
    assert!(!format!("{:?}", FirstStart::Pending(code.clone())).contains(code.expose()));
}

#[test]
fn the_setup_link_carries_the_code_in_the_fragment() {
    let store = tempfile::tempdir().unwrap();
    let code = pending_code(first_start(store.path(), "MyBox").unwrap());
    let on_disk = std::fs::read_to_string(store.path().join("setup-code")).unwrap();
    assert_eq!(on_disk.len(), 32);
    assert!(on_disk
        .chars()
        .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)));
    assert_eq!(
        setup_link("127.0.0.1", 7257, &code),
        format!("http://127.0.0.1:7257/#setup={on_disk}")
    );
}

#[test]
fn a_step_is_recorded_while_pending_and_refused_after_the_finish() {
    let store = tempfile::tempdir().unwrap();
    first_start(store.path(), "MyBox").unwrap();
    mark_step(store.path(), Step::Security, StepOutcome::Skipped).unwrap();
    let state = read_state(store.path()).unwrap();
    assert_eq!(state.steps.security, StepOutcome::Skipped);
    assert_eq!(state.steps.name, StepOutcome::Open);
    finish(store.path()).unwrap();
    assert!(mark_step(store.path(), Step::Agent, StepOutcome::Done).is_err());
    assert_eq!(
        read_state(store.path()).unwrap().steps.security,
        StepOutcome::Skipped
    );
}

#[test]
fn the_setup_link_page_is_owner_only() {
    let store = tempfile::tempdir().unwrap();
    let code = pending_code(first_start(store.path(), "MyBox").unwrap());
    let link = setup_link("127.0.0.1", 7257, &code);
    let page = write_link_page(store.path(), &link).unwrap();
    assert_eq!(page, store.path().join("setup-link.html"));
    assert!(crate::owner_only::is_owner_only(&page).unwrap());
}

#[test]
fn finishing_the_setup_deletes_the_link_page() {
    let store = tempfile::tempdir().unwrap();
    let code = pending_code(first_start(store.path(), "MyBox").unwrap());
    let page = write_link_page(store.path(), &setup_link("127.0.0.1", 7257, &code)).unwrap();
    assert!(page.exists());
    finish(store.path()).unwrap();
    assert!(!page.exists());
    finish(store.path()).unwrap();
}

#[test]
fn the_link_page_moves_the_browser_to_the_link() {
    let store = tempfile::tempdir().unwrap();
    let first = "http://127.0.0.1:7257/#setup=aaaa";
    let page = write_link_page(store.path(), first).unwrap();
    let text = std::fs::read_to_string(&page).unwrap();
    assert!(text.contains(&format!("location.replace(\"{first}\")")));
    assert_eq!(
        text.matches("<script").count(),
        1,
        "the page holds one script"
    );
    let second = "http://127.0.0.1:7257/#setup=bbbb";
    write_link_page(store.path(), second).unwrap();
    let text = std::fs::read_to_string(&page).unwrap();
    assert!(text.contains("location.replace("));
    assert!(text.contains(second));
    assert!(!text.contains(first));
}

#[test]
fn a_link_that_is_not_a_plain_address_is_refused_and_writes_no_page() {
    let store = tempfile::tempdir().unwrap();
    for bad in [
        "http://h:1/#setup=a\"b",
        "http://h:1/#setup=</script>",
        "http://h:1/#setup=a\\b",
        "http://h:1/#setup=a\nb",
        "javascript:alert(1)",
        "http://",
    ] {
        assert!(write_link_page(store.path(), bad).is_err(), "{bad:?}");
    }
    assert!(!store.path().join("setup-link.html").exists());
}

#[test]
fn a_valid_link_is_in_the_page_as_a_string_literal() {
    let store = tempfile::tempdir().unwrap();
    let link = "http://[::1]:7257/#setup=ab12";
    let page = write_link_page(store.path(), link).unwrap();
    let text = std::fs::read_to_string(page).unwrap();
    assert!(
        text.contains(&format!("location.replace(\"{link}\")")),
        "{text}"
    );
}

#[test]
fn a_link_page_that_cannot_be_deleted_does_not_keep_the_code() {
    let store = tempfile::tempdir().unwrap();
    first_start(store.path(), "MyBox").unwrap();
    std::fs::create_dir(store.path().join("setup-link.html")).unwrap();
    assert!(finish(store.path()).is_err());
    assert!(!store.path().join("setup-code").exists());
}

#[test]
fn the_string_literal_of_a_link_cannot_end_the_script_block() {
    let literal = link_page::js_string("a</script>\"b\\c").unwrap();
    assert!(!literal.contains('<'), "{literal}");
    assert_eq!(literal, "\"a\\u003c/script>\\\"b\\\\c\"");
}

#[test]
fn a_new_start_deletes_the_old_link_page() {
    let store = tempfile::tempdir().unwrap();
    let code = pending_code(first_start(store.path(), "MyBox").unwrap());
    let page = write_link_page(store.path(), &setup_link("127.0.0.1", 7257, &code)).unwrap();
    first_start(store.path(), "MyBox").unwrap();
    assert!(!page.exists());
}

fn setup_finished_lines(store: &Path) -> usize {
    let text = std::fs::read_to_string(crate::audit::log_path_in(store)).unwrap_or_default();
    text.lines()
        .filter(|l| l.contains("\"event\":\"setup_finished\""))
        .count()
}

#[test]
fn the_console_end_of_the_setup_writes_one_audit_line() {
    let store = tempfile::tempdir().unwrap();
    first_start(store.path(), "MyBox").unwrap();
    finish_from_console(store.path()).unwrap();
    assert!(read_state(store.path()).unwrap().is_done());
    assert_eq!(setup_finished_lines(store.path()), 1);
}
