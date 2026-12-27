//! The fake container engine of `ralphy-containers`, for this crate's tests: a
//! test binary is visible only to the crate that owns it.

#[path = "../../../ralphy-containers/src/bin/engine_test_child.rs"]
mod engine;

fn main() -> std::process::ExitCode {
    engine::main()
}
