use ralphy_machine::cgroup::{Container, Engine, Holder};

use super::belongs::{belongs_to, BelongsTo};

/// The console, the cgroup holder and the services of a process, and what it belongs to.
type Case<'a> = (Option<u64>, Option<&'a Holder>, &'a [String], BelongsTo);

fn docker() -> Container {
    Container {
        engine: Engine::Docker,
        id: "3f8a1c0b9e2d".to_owned(),
    }
}

#[test]
fn belongs_to_ranks_console_container_service() {
    let container = Holder::Container(docker());
    let unit = Holder::Unit("cron.service".to_owned());
    let shared = ["CryptSvc".to_owned(), "Dnscache".to_owned()];
    let names = |list: &[&str]| list.iter().map(|&name| name.to_owned()).collect::<Vec<_>>();
    let cases: [Case<'_>; 8] = [
        (Some(7), Some(&container), &shared, BelongsTo::Console(7)),
        (Some(7), Some(&unit), &[], BelongsTo::Console(7)),
        (Some(7), None, &shared, BelongsTo::Console(7)),
        (Some(7), None, &[], BelongsTo::Console(7)),
        (
            None,
            Some(&container),
            &shared,
            BelongsTo::Container(docker()),
        ),
        (
            None,
            Some(&unit),
            &[],
            BelongsTo::Service(names(&["cron.service"])),
        ),
        (
            None,
            None,
            &shared,
            BelongsTo::Service(names(&["CryptSvc", "Dnscache"])),
        ),
        (None, None, &[], BelongsTo::Unknown),
    ];
    for (console, cgroup, services, expected) in cases {
        assert_eq!(
            belongs_to(console, cgroup, services),
            expected,
            "{console:?} {cgroup:?} {services:?}"
        );
    }
}
