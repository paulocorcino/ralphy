use super::*;

fn mode_line(container_mode: Option<&str>) -> String {
    let facts = MachineFacts {
        container_mode: container_mode.map(str::to_owned),
        ..MachineFacts::default()
    };
    let mut out = Vec::new();
    print_report(&evaluate(&facts, false), &mut out).expect("the report prints");
    String::from_utf8(out)
        .expect("text")
        .lines()
        .find(|l| l.contains("container mode"))
        .expect("a container mode line")
        .to_owned()
}

#[test]
fn doctor_names_the_container_mode() {
    assert!(mode_line(Some("job")).ends_with("container mode: job"));
    assert!(mode_line(None).ends_with("container mode: unknown"));
}
