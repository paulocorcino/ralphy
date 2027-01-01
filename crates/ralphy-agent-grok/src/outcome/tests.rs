use super::*;

const FINISHED: &str = include_str!("../../fixtures/finished.jsonl");
const REFUSED: &str = include_str!("../../fixtures/refused.jsonl");
const KILLED: &str = include_str!("../../fixtures/killed.jsonl");
const LIMITED: &str = include_str!("../../fixtures/limited.txt");

/// A call that wrote `stdout` and `stderr` and ended by itself.
fn ended(stdout: &str, stderr: &str, exited_cleanly: bool) -> HeadlessRun {
    HeadlessRun {
        stdout: stdout.to_owned(),
        log: format!("{stdout}\n{stderr}"),
        exited_cleanly,
        timed_out: false,
        idle_killed: false,
        stopped: false,
        exit_code: Some(i32::from(!exited_cleanly)),
    }
}

/// A finished stream whose last message is `text`.
fn finished_with(text: &str) -> String {
    let message = serde_json::json!({
        "type": "assistant",
        "message": {"role": "assistant", "content": [{"type": "text", "text": text}]},
    });
    FINISHED
        .lines()
        .map(|line| match serde_json::from_str::<Value>(line) {
            Ok(record) if record["type"] == "result" => format!("{message}\n{line}\n"),
            _ => format!("{line}\n"),
        })
        .collect()
}

fn outcome(run: &HeadlessRun, committed: bool) -> Outcome {
    classify(&fold_stream(&run.stdout), run, committed, None)
}

#[test]
fn the_last_message_is_the_final_text_and_not_the_joined_result() {
    let fold = fold_stream(FINISHED);
    assert_eq!(fold.final_text, "done");
    assert_eq!(fold.model.as_deref(), Some("grok-4.7"));
    assert!(fold.session_id.is_some());
    assert!(fold.succeeded);
    assert_eq!(fold.refused, Vec::<String>::new());
}

#[test]
fn a_refused_command_is_named_and_does_not_fail_the_run() {
    let fold = fold_stream(REFUSED);
    assert!(fold.succeeded);
    assert_eq!(fold.refused.len(), 2, "{:?}", fold.refused);
    assert!(fold.refused[0].starts_with("`git push origin main`: BLOCKED by Ralphy guard"));
}

#[test]
fn a_sentinel_counts_only_with_a_result_and_a_clean_exit() {
    let done = finished_with(&format!(
        "All good.\n{}",
        ralphy_adapter_support::DONE_SENTINEL
    ));
    assert_eq!(outcome(&ended(&done, "", true), true), Outcome::Done);
    let cut: Vec<&str> = done
        .lines()
        .filter(|line| !line.contains(r#""type":"result""#))
        .collect();
    let cut = cut.join("\n");
    assert_ne!(outcome(&ended(&cut, "", true), true), Outcome::Done);
    assert_ne!(outcome(&ended(&done, "", false), true), Outcome::Done);
}

#[test]
fn a_killed_call_is_not_a_success() {
    let mut run = ended(KILLED, "", false);
    assert!(!fold_stream(KILLED).succeeded);
    run.timed_out = true;
    assert_eq!(outcome(&run, false), Outcome::Timeout);
}

#[test]
fn the_limit_text_on_stderr_is_a_limit_with_the_reset_of_the_read_out() {
    let init = FINISHED.lines().next().expect("a record");
    let run = ended(init, LIMITED, false);
    assert_eq!(outcome(&run, false), Outcome::Limit(None));
    let reset = ResetAt {
        text: "2027-01-08T16:27:39Z".to_owned(),
        at: None,
    };
    let fold = fold_stream(init);
    assert_eq!(
        classify(&fold, &run, false, Some(reset.clone())),
        Outcome::Limit(Some(reset))
    );
}

#[test]
fn a_finished_run_that_talks_about_a_limit_is_not_limited() {
    let text = format!("{LIMITED}\n{}", ralphy_adapter_support::DONE_SENTINEL);
    let done = finished_with(&text);
    assert_eq!(limit_sentence(&done), None, "a record is not stderr");
    // A sub-call can meet a limit that the vendor then got over.
    assert_eq!(outcome(&ended(&done, LIMITED, true), true), Outcome::Done);
}

#[test]
fn a_limit_note_names_the_commits_that_stay() {
    let sentence = limit_sentence(LIMITED).expect("a limit");
    let note = limit_note(sentence, Some("abc1234..def5678"));
    assert!(note.contains("You've hit your usage limit"), "{note}");
    assert!(note.contains("abc1234..def5678"), "{note}");
    assert!(!limit_note(sentence, None).contains("committed"));
}
