use super::*;

/// A host that gives no reason to stop or to ask.
fn good() -> Checklist {
    Checklist {
        version: "v1.0.0".to_owned(),
        update_in_progress: Some(false),
        needs_bytes: Some(100),
        free_bytes: Some(100),
        daemon_runs: true,
        runs_from_here: Some(true),
        starts_again: Some(true),
        consoles: Some(1),
        consoles_at_work: Some(0),
        consoles_silent: Some(0),
        runs: Some(0),
        person_present: Some(false),
    }
}

/// The finding of `good` with one change.
fn found(order: Order, change: impl FnOnce(&mut Checklist)) -> Vec<(Question, Action, bool)> {
    let mut facts = good();
    change(&mut facts);
    let findings = findings(order, &facts).into_iter();
    findings.map(|f| (f.question, f.action, f.known)).collect()
}

#[test]
fn a_host_that_is_newer_blocks_and_one_that_cannot_be_compared_asks() {
    let version = |order| found(order, |_| {});
    assert_eq!(version(Order::Older), []);
    assert_eq!(version(Order::Same), []);
    let newer = Question::HostIsNewer;
    assert_eq!(version(Order::Newer), [(newer, Action::Block, true)]);
    assert_eq!(version(Order::Unknown), [(newer, Action::Ask, false)]);
}

type Change = fn(&mut Checklist);

#[test]
fn each_fact_that_is_bad_or_not_known_gives_its_action() {
    let rows: [(Question, Action, Change, Change); 6] = [
        (
            Question::NoSpace,
            Action::Block,
            |f| f.free_bytes = Some(99),
            |f| f.free_bytes = None,
        ),
        (
            Question::UpdateInProgress,
            Action::Block,
            |f| f.update_in_progress = Some(true),
            |f| f.update_in_progress = None,
        ),
        (
            Question::HasWork,
            Action::Ask,
            |f| f.consoles_at_work = Some(1),
            |f| f.consoles_at_work = None,
        ),
        (
            Question::PersonPresent,
            Action::Ask,
            |f| f.person_present = Some(true),
            |f| f.person_present = None,
        ),
        (
            Question::OtherProgram,
            Action::Inform,
            |f| f.runs_from_here = Some(false),
            |f| f.runs_from_here = None,
        ),
        (
            Question::NoStartAfterReboot,
            Action::Inform,
            |f| f.starts_again = Some(false),
            |f| f.starts_again = None,
        ),
    ];
    for (question, action, bad, not_known) in rows {
        assert_eq!(found(Order::Older, bad), [(question, action, true)]);
        assert_eq!(found(Order::Older, not_known), [(question, action, false)]);
    }
}

#[test]
fn a_run_is_work_and_a_silent_console_can_be() {
    let work = Question::HasWork;
    let run = found(Order::Older, |f| {
        (f.runs, f.consoles_at_work) = (Some(1), None);
    });
    assert_eq!(run, [(work, Action::Ask, true)]);
    let silent = found(Order::Older, |f| f.consoles_silent = Some(1));
    assert_eq!(silent, [(work, Action::Ask, false)]);
}

#[test]
fn only_work_that_grew_is_more_than_what_was_agreed() {
    let more = |then: Change, now: Change| {
        let (mut agreed, mut later) = (good(), good());
        then(&mut agreed);
        now(&mut later);
        more_than(&agreed, &later)
    };
    assert!(!more(|_| {}, |_| {}));
    assert!(!more(|f| f.runs = Some(2), |f| f.runs = Some(1)));
    assert!(
        !more(|f| f.runs = None, |f| f.runs = Some(1)),
        "agreed as not known"
    );
    assert!(more(|_| {}, |f| f.runs = Some(1)));
    assert!(more(|_| {}, |f| f.consoles = Some(2)));
    assert!(more(|_| {}, |f| f.consoles_at_work = Some(1)));
    assert!(more(|_| {}, |f| f.consoles_at_work = None));
    assert!(more(|_| {}, |f| f.person_present = Some(true)));
}
