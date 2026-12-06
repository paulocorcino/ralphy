//! The operator's shell environment, which the daemon gives to its children (#1138).

mod format;

pub use format::{parse_env, print_env};
