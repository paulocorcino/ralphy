//! The argv that the daemon composes for a host flow parses with the real command line.

use ralphy_daemon::dispatch::{refresh_token_argv, REPLACE_KEY_ARGV};

use super::*;
use crate::host::HostCommand;

fn parse(argv: &[&str]) -> Command {
    let all = std::iter::once("ralphy").chain(argv.iter().copied());
    Cli::try_parse_from(all)
        .expect("the argv of the daemon must parse")
        .command
}

#[test]
fn the_argv_of_the_token_flow_parses() {
    let id = "01ARZ3NDEKTSV4RRFFQ69G5FC0";
    let Command::Host(HostCommand::RefreshToken { id: parsed, json }) =
        parse(&refresh_token_argv(id))
    else {
        panic!("expected `host refresh-token`");
    };
    assert_eq!(parsed, id);
    assert!(json, "the daemon reads the progress lines");
}

#[test]
fn the_argv_of_the_key_flow_parses() {
    let Command::Host(HostCommand::ReplaceKey {
        only_continue,
        json,
    }) = parse(&REPLACE_KEY_ARGV)
    else {
        panic!("expected `host replace-key`");
    };
    assert!(only_continue, "the daemon never starts another replacement");
    assert!(!json);
}
