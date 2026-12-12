use super::*;
use crate::doctor::{evaluate, print_report, MachineFacts};

fn local(project: &str, path: &str) -> LocalProject {
    LocalProject {
        project: project.to_owned(),
        path: path.to_owned(),
    }
}

fn peer_row(daemon: &str, project: &str, path: &str) -> FleetRow {
    FleetRow {
        local: false,
        daemon_name: daemon.to_owned(),
        environment: "wsl".to_owned(),
        project: project.to_owned(),
        path: path.to_owned(),
    }
}

fn on_a_slow_disk(_: &Path) -> FsClass {
    FsClass::SendsNone
}

fn on_a_fast_disk(_: &Path) -> FsClass {
    FsClass::SendsEvents
}

#[test]
fn doctor_names_a_project_on_a_disk_with_no_events() {
    let lines = project_lines(
        &[local("owner/fincal", "/mnt/c/Dev/FinCal")],
        &[],
        on_a_slow_disk,
    );
    assert_eq!(lines.len(), 1, "{lines:?}");
    let line = lines.first().expect("one line");
    assert_eq!(line.note, ProjectNote::SlowDisk);
    assert!(
        line.text.starts_with("owner/fincal is on a disk"),
        "{line:?}"
    );
    let every = format!("every {} seconds", SLOW_DISK_POLL.as_secs());
    assert!(line.text.contains(&every), "{line:?}");
    let none = project_lines(&[local("owner/fincal", "C:/x")], &[], on_a_fast_disk);
    assert!(none.is_empty(), "{none:?}");
}

#[test]
fn doctor_names_a_project_registered_on_two_daemons_of_the_fleet() {
    let fleet = [
        peer_row("wsl", "owner/fincal", "/mnt/c/Dev/FinCal"),
        peer_row("wsl", "owner/other", "/mnt/c/Dev/FinCal"),
        peer_row("far", "owner/fincal", "/home/x/fincal"),
    ];
    let lines = project_lines(
        &[local("owner/fincal", "C:/Dev/FinCal")],
        &fleet,
        on_a_fast_disk,
    );
    assert_eq!(lines.len(), 1, "{lines:?}");
    let line = lines.first().expect("one line");
    assert_eq!(line.note, ProjectNote::RegisteredTwice);
    assert!(
        line.text.contains("registered on wsl at /mnt/c/Dev/FinCal"),
        "{line:?}"
    );
    let mut own = peer_row("here", "owner/fincal", "C:/Dev/FinCal");
    own.local = true;
    let alone = project_lines(
        &[local("owner/fincal", "C:/Dev/FinCal")],
        &[own],
        on_a_fast_disk,
    );
    assert!(alone.is_empty(), "{alone:?}");
}

#[test]
fn a_wsl_path_and_a_windows_path_name_the_same_folder() {
    assert!(same_folder("/mnt/c/Dev/FinCal", "C:/Dev/FinCal"));
    assert!(same_folder("/mnt/c/Dev/FinCal/", "c:\\dev\\fincal"));
    assert!(!same_folder("/mnt/c/Dev/FinCal", "D:/Dev/FinCal"));
    assert!(!same_folder("/mnt/cc/Dev/FinCal", "C:/Dev/FinCal"));
}

#[test]
fn two_paths_of_one_shape_are_two_folders() {
    assert!(!same_folder("C:/Dev/X", "c:\\dev\\x"));
    assert!(!same_folder("/home/a/x", "/home/a/x"));
    assert!(!same_folder("/mnt/c/Dev/X", "/mnt/c/dev/x"));
}

#[test]
fn doctor_without_a_daemon_shows_no_fleet_line() {
    let lines = project_lines(
        &[local("owner/fincal", "/mnt/c/Dev/FinCal")],
        &[],
        on_a_slow_disk,
    );
    let mut report = evaluate(&MachineFacts::default(), false);
    report.projects = lines;
    let mut out = Vec::new();
    print_report(&report, &mut out).expect("printing");
    let out = String::from_utf8(out).expect("utf-8");
    assert!(out.contains("[warn] owner/fincal is on a disk"), "{out}");
    assert!(!out.contains("also registered"), "{out}");
    let json = serde_json::to_value(&report).expect("serializing");
    assert_eq!(json["projects"][0]["note"], "slow-disk");
}

#[test]
fn doctor_shows_the_read_cost_of_each_repo() {
    let rows: Vec<RepoCostRow> = serde_json::from_str(
        r#"[{"id":"owner/quick","name":"quick","read_ms":40},
            {"id":"owner/heavy","name":"heavy","read_ms":400},
            {"id":"owner/new","name":"new"}]"#,
    )
    .expect("the rows of /api/repos parse");
    let lines = read_cost_lines(&rows);
    assert_eq!(lines.len(), 2, "one line per repo with a cost: {lines:?}");
    let quick = lines.iter().find(|l| l.project == "quick").expect("quick");
    assert_eq!(quick.note, ProjectNote::ReadCost);
    assert!(quick.text.contains("40 ms"), "{quick:?}");
    assert!(!quick.text.contains("every minute"), "{quick:?}");
    let heavy = lines.iter().find(|l| l.project == "heavy").expect("heavy");
    assert_eq!(heavy.note, ProjectNote::ExpensiveRead);
    assert!(heavy.text.contains("400 ms"), "{heavy:?}");
    assert!(heavy.text.contains("every minute"), "{heavy:?}");

    let mut report = evaluate(&MachineFacts::default(), false);
    report.projects = lines;
    let mut out = Vec::new();
    print_report(&report, &mut out).expect("printing");
    let out = String::from_utf8(out).expect("utf-8");
    assert!(out.contains("[ok  ] quick takes"), "{out}");
    assert!(out.contains("[warn] heavy takes"), "{out}");
}
