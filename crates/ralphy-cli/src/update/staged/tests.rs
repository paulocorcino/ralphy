use ralphy_daemon::update_record::{Before, UpdateResult};

use super::*;

fn record(in_place: bool, result: Option<UpdateResult>, writer: Writer) -> UpdateRecord {
    UpdateRecord {
        expected: "v1".to_owned(),
        before: Before {
            program: None,
            args: Vec::new(),
            autostart: false,
        },
        writer,
        in_place,
        result,
    }
}

#[test]
fn a_follower_ends_at_its_step_at_a_result_or_with_the_update() {
    let alive = Writer::this_process;
    let waits = |record: &UpdateRecord, until| reached(record, until).is_none();
    assert!(waits(&record(false, None, alive()), Until::InPlace));
    let in_place = record(true, None, alive());
    assert!(matches!(reached(&in_place, Until::InPlace), Some(Ok(()))));
    assert!(waits(&in_place, Until::TheResult));

    let why = Some("no answer".to_owned());
    let back = UpdateResult {
        healthy: false,
        why,
    };
    let went_back = record(true, Some(back), alive());
    let end = reached(&went_back, Until::TheResult).expect("the end");
    assert_eq!(end.expect_err("it went back").to_string(), "no answer");

    let ended = Writer {
        started: Some(1),
        ..alive()
    };
    let end = reached(&record(true, None, ended), Until::TheResult).expect("the end");
    end.expect_err("nobody writes the result any more");
}

#[test]
fn an_update_is_refused_while_another_one_runs() {
    let store = tempfile::tempdir().expect("a store");
    refuse_a_second(store.path()).expect("no update yet");
    let running = record(false, None, Writer::this_process());
    running.write_in(store.path()).expect("the record");
    refuse_a_second(store.path()).expect_err("one at a time");
}
