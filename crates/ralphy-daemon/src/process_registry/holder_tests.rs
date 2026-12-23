//! Which console holds a process, asked by pid and start time (ADR-0107 D4).

use super::tests::{registry, Fake};
use super::*;

#[test]
fn the_registry_names_the_console_of_a_process() {
    let (registry, _fake) = registry(&[(10, 100), (11, 110)]);
    let other = Arc::new(Fake::default());
    other.set(&[(20, 200)]);
    registry.register(8, ContainerMode::Job, other);
    assert_eq!(
        registry.console_of(10, StartTime::from_stored(100)),
        Some(7)
    );
    assert_eq!(
        registry.console_of(20, StartTime::from_stored(200)),
        Some(8)
    );
    assert_eq!(registry.console_of(30, StartTime::from_stored(300)), None);
}

#[test]
fn a_reused_pid_with_another_start_has_no_console() {
    let (registry, _fake) = registry(&[(10, 100)]);
    assert_eq!(registry.console_of(10, StartTime::from_stored(101)), None);
}
