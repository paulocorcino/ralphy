use super::*;
use crate::Unknown;

#[test]
fn the_linux_uptime_and_thread_count_are_read_from_proc() {
    assert_eq!(linux::up_seconds("351234.56 2701234.89\n"), Ok(351_234));
    assert_eq!(linux::threads("0.52 0.58 0.59 3/1234 56789\n"), Ok(1_234));
    assert_eq!(linux::up_seconds(""), Err(Unknown::Failed));
    assert_eq!(
        linux::threads("0.52 0.58 0.59 1234 56789\n"),
        Err(Unknown::Failed)
    );
}
