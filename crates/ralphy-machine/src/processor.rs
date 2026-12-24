//! What the CPU of the machine is: its name and its cores (ADR-0107 D5). It
//! does not change while the machine runs, so the caller reads it once.

use crate::{sys, Known, Unknown};

/// The CPU of the machine. A virtual machine has the cores its host gave it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Processor {
    /// The name its maker gives it; some ARM systems have none.
    pub name: Known<String>,
    /// The physical cores.
    pub cores: Known<u32>,
    /// The logical processors: more than the cores when a core runs two threads.
    pub logical: Known<u32>,
}

pub fn read() -> Processor {
    let (name, cores) = sys::processor();
    Processor {
        name: name.and_then(|name| clean(&name)),
        cores,
        logical: sys::describe().logical_cpus,
    }
}

/// `name` with single spaces: makers pad it to a fixed length.
fn clean(name: &str) -> Known<String> {
    let words: Vec<&str> = name.split_whitespace().collect();
    if words.is_empty() {
        return Err(Unknown::NotSupported);
    }
    Ok(words.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_padded_name_has_single_spaces_and_an_empty_one_is_unknown() {
        assert_eq!(
            clean("Intel(R) Xeon(R) CPU           E5-2680 v4  "),
            Ok("Intel(R) Xeon(R) CPU E5-2680 v4".to_owned())
        );
        assert_eq!(clean("   "), Err(Unknown::NotSupported));
    }
}
