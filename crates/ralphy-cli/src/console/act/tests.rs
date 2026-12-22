use std::cell::RefCell;

use serde_json::json;

use super::*;

/// A daemon with the console `api #1` (record `rec-1`), which runs with the
/// deactivation `offer`, and the inactive `web` (record `rec-2`), whose
/// conversation can continue.
struct Fake {
    offer: Value,
    answer: Answer,
    agrees: bool,
    posted: RefCell<Vec<String>>,
    asked: RefCell<Vec<String>>,
}

impl Fake {
    fn new() -> Fake {
        Fake {
            offer: json!({ "offer": "ready" }),
            answer: (200, "{}".to_owned()),
            agrees: false,
            posted: RefCell::default(),
            asked: RefCell::default(),
        }
    }

    fn read(&self, path: &str) -> Value {
        let window = |id: &str, name: &str, daemon: Option<&str>| DeskRecord {
            id: id.to_owned(),
            kind: "agent".to_owned(),
            console_name: Some(name.to_owned()),
            daemon_id: daemon.map(str::to_owned),
            ..DeskRecord::default()
        };
        match path {
            "/api/desk" => {
                let windows = vec![
                    window("rec-1", "api #1", None),
                    window("rec-2", "web", Some("01ME")),
                    window("rec-3", "twin", None),
                    window("rec-4", "twin", None),
                    window("rec-5", "far", Some("01FAR")),
                ];
                let desk = DeskStore {
                    windows,
                    ..DeskStore::default()
                };
                serde_json::to_value(desk).expect("a desk")
            }
            "/api/sessions?local=1" => json!([
                { "id": 7, "record": "rec-1", "deactivation": self.offer },
            ]),
            "/api/sessions/action?record=rec-2" => json!({ "action": "continue" }),
            "/api/sessions/action?record=rec-3" => json!({ "action": "start_new" }),
            other => panic!("an unexpected read: {other}"),
        }
    }

    /// The exit code and the text of `act`, or the error.
    fn run(&self, act: Act<'_>) -> Result<(u8, String), String> {
        let desk = Desk {
            read: &|path| Ok(self.read(path)),
            post: &|path| {
                self.posted.borrow_mut().push(path.to_owned());
                Ok(self.answer.clone())
            },
            agrees: &|lost| {
                self.asked.borrow_mut().push(lost.to_owned());
                Ok(self.agrees)
            },
            me: Some("01ME".to_owned()),
        };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = desk
            .execute(act, &mut out, &mut err)
            .map_err(|e| e.to_string())?;
        out.append(&mut err);
        Ok((code, String::from_utf8(out).expect("text")))
    }
}

fn args(console: &str, yes: bool) -> ActArgs {
    let console = console.to_owned();
    ActArgs { console, yes }
}

fn resume(console: &str) -> ContinueArgs {
    let console = console.to_owned();
    ContinueArgs { console }
}

#[test]
fn a_console_is_named_by_its_id_its_record_or_its_name() {
    for key in ["7", "rec-1", "api #1"] {
        let fake = Fake::new();
        let done = fake.run(Act::Deactivate(&args(key, false)));
        assert_eq!(done, Ok((0, "deactivated api #1\n".to_owned())), "{key}");
        assert_eq!(*fake.posted.borrow(), ["/api/sessions/deactivate?id=7"]);
    }
}

#[test]
fn an_unknown_or_ambiguous_name_exits_two_and_does_nothing() {
    let fake = Fake::new();
    let (code, text) = fake.run(Act::Continue(&resume("nope"))).expect("it runs");
    assert_eq!((code, text.contains("nope")), (2, true), "{text}");
    let (code, text) = fake.run(Act::Continue(&resume("twin"))).expect("it runs");
    assert_eq!((code, text.contains("rec-3, rec-4")), (2, true), "{text}");
    assert!(fake.posted.borrow().is_empty());
}

#[test]
fn a_console_of_another_daemon_is_refused() {
    let fake = Fake::new();
    let refused = fake.run(Act::New(&args("far", true))).expect_err("refused");
    assert!(refused.contains("another daemon"), "{refused}");
    assert!(fake.posted.borrow().is_empty());
}

#[test]
fn deactivate_asks_only_when_something_may_be_lost() {
    let mut fake = Fake::new();
    let ask = ["conversation_ends", "working", "work_processes"];
    fake.offer = json!({ "offer": "ready", "ask": ask });
    let (_, text) = fake
        .run(Act::Deactivate(&args("7", false)))
        .expect("it runs");
    assert_eq!(text, "nothing changed\n");
    let asked = "This agent cannot continue: its conversation ends. \
                 The agent is working. Its current turn stops. Its work processes end. \
                 Text you did not send is lost.";
    assert_eq!(*fake.asked.borrow(), [asked]);
    assert!(fake.posted.borrow().is_empty());

    fake.run(Act::Deactivate(&args("7", true)))
        .expect("--yes goes on");
    assert_eq!(
        (fake.asked.borrow().len(), fake.posted.borrow().len()),
        (1, 1)
    );
}

#[test]
fn deactivate_says_what_the_daemon_answered() {
    let mut fake = Fake::new();
    fake.answer = (200, r#"{"deactivated":true,"processes_left":2}"#.to_owned());
    let (_, text) = fake
        .run(Act::Deactivate(&args("7", false)))
        .expect("it runs");
    assert!(text.contains("2 of its processes still run"), "{text}");
    fake.answer = (409, "an Always on console keeps running".to_owned());
    let refused = fake.run(Act::Deactivate(&args("7", false)));
    assert_eq!(
        refused,
        Err("an Always on console keeps running".to_owned())
    );
    let (code, text) = fake
        .run(Act::Deactivate(&args("web", false)))
        .expect("it runs");
    assert_eq!((code, text.as_str()), (0, "web is already inactive\n"));
}

#[test]
fn continue_starts_an_inactive_console_and_leaves_a_live_one() {
    let fake = Fake::new();
    let (_, text) = fake.run(Act::Continue(&resume("api #1"))).expect("it runs");
    assert_eq!(text, "api #1 already runs\n");
    assert!(fake.posted.borrow().is_empty());
    let (_, text) = fake.run(Act::Continue(&resume("web"))).expect("it runs");
    assert_eq!(text, "continued web\n");
    let path = "/api/sessions/start?record=rec-2&action=continue";
    assert_eq!(*fake.posted.borrow(), [path]);
}

#[test]
fn new_asks_when_the_console_runs_or_can_continue() {
    let mut fake = Fake::new();
    for key in ["api #1", "web"] {
        let (_, text) = fake.run(Act::New(&args(key, false))).expect("it runs");
        assert_eq!(text, "nothing changed\n", "{key}");
    }
    assert_eq!(fake.asked.borrow().len(), 2);
    assert!(fake.posted.borrow().is_empty());
    fake.run(Act::New(&args("rec-3", false))).expect("it runs");
    assert_eq!(fake.asked.borrow().len(), 2, "nothing is left behind");
    fake.agrees = true;
    fake.run(Act::New(&args("web", false))).expect("it runs");
    let start = |record: &str| format!("/api/sessions/start?record={record}&action=start_new");
    assert_eq!(*fake.posted.borrow(), [start("rec-3"), start("rec-2")]);
}
