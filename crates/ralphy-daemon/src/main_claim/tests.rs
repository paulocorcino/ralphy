use std::time::{Duration, SystemTime};

use super::Claim;

fn at(secs: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000 + secs)
}

#[test]
fn a_claim_that_was_not_renewed_ends_after_three_minutes() {
    // (case, seconds after A's last claim, what B's claim answers)
    let rows = [
        ("2 min 59 s", 179, Err("A".to_owned())),
        ("3 min 1 s", 181, Ok(())),
    ];
    for (case, age, want) in rows {
        let mut claim = Claim::default();
        assert_eq!(claim.try_take("A", at(0)), Ok(()), "{case}: A takes it");
        assert_eq!(claim.try_take("B", at(age)), want, "{case}");
        let holder = if want.is_ok() { "B" } else { "A" };
        assert_eq!(claim.holder(at(age)), Some(holder), "{case}");
    }
}
