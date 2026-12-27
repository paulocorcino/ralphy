//! A shell in a container: which one, and the end of its processes.

use ralphy_containers::{
    EngineError, EngineKind, EngineSearch, FoundEngine, Limits, Programs, ShellRefused, ShellStays,
    ShellToken, TunnelCommand,
};
use serde_json::Value;

use crate::{Fake, PATIENCE};

/// The engine that a search finds at `fake`, with `programs` on the machine.
async fn found(fake: &Fake, programs: Programs) -> FoundEngine {
    let limits = Limits {
        search: PATIENCE,
        tunnel_health: PATIENCE,
        ..Limits::default()
    };
    let search = EngineSearch::of([fake.place()], limits).with_programs(programs);
    let mut found = search.run().await.expect("no settings here").engines;
    found.pop().expect("one engine")
}

/// The body of each exec that the engine made.
fn made(fake: &Fake) -> Vec<Value> {
    let log = fake.log();
    let lines = log.iter().filter(|line| line.starts_with("exec "));
    let bodies = lines.filter_map(|line| line.splitn(4, ' ').nth(3));
    bodies
        .map(|body| serde_json::from_str(body).expect("a body is JSON"))
        .collect()
}

#[tokio::test]
async fn bash_is_taken_before_sh() {
    let token = ShellToken::of([1; 16]);
    let program = TunnelCommand::new("wslc", ["first"]);
    let programs = Programs::default().with(EngineKind::WslContainers, program);
    let id = "a".repeat(64);
    for (shells, wanted) in [("sh,bash", "bash"), ("sh", "sh")] {
        let fake = Fake::new("docker", "1.44").with("--shells", shells);
        let engine = found(&fake, programs.clone()).await;
        let command = engine.shell(&id, &token).await.expect("it has a shell");
        let (program, arguments) = command.into_parts();
        assert_eq!(program.to_str(), Some("wslc"));
        assert_eq!(arguments.first().and_then(|a| a.to_str()), Some("first"));
        assert_eq!(arguments.last().and_then(|a| a.to_str()), Some(wanted));
        let made = made(&fake);
        assert_eq!(made.len(), 1, "one question: {made:?}");
    }

    let fake = Fake::new("docker", "1.44");
    let engine = found(&fake, programs).await;
    let gone = engine.shell(&"f".repeat(64), &token).await;
    let wanted = ShellRefused::Engine(EngineError::Refused { status: 404 });
    assert_eq!(gone, Err(wanted));
}

#[tokio::test]
async fn the_cleanup_names_its_token_as_an_argument() {
    let tokens = [ShellToken::of([1; 16]), ShellToken::of([2; 16])];
    for (name, api, letter) in [("docker", "1.44", "a"), ("podman", "1.40", "c")] {
        let fake = Fake::new(name, api);
        let engine = fake.connect(Limits::default()).await.expect("it connects");
        for token in &tokens {
            assert_eq!(engine.end_shell(&letter.repeat(64), token).await, Ok(()));
        }
        let made = made(&fake);
        let [one, two] = made.as_slice() else {
            panic!("one exec for each shell: {made:?}");
        };
        assert_eq!(one["Cmd"][2], two["Cmd"][2], "the script has no token");
        for (body, token) in made.iter().zip(&tokens) {
            assert_eq!(body["Cmd"][4], token.as_str());
            for field in ["User", "Privileged"] {
                let value = body.get(field).unwrap_or(&Value::Null);
                assert_eq!(value, &Value::Null, "{field} is not named");
            }
        }
    }
}

#[tokio::test]
async fn a_shell_that_stays_is_no_success() {
    let id = "a".repeat(64);
    let token = ShellToken::of([1; 16]);
    let refused = format!("/containers/{id}/exec=409");
    let rows = [
        (&id, "--leaves", "2", Err(ShellStays::Left(2))),
        (&id, "--shells", "bash", Err(ShellStays::NoResult)),
        (
            &id,
            "--status",
            &refused,
            Err(EngineError::Refused { status: 409 }.into()),
        ),
        (&"f".repeat(64), "--leaves", "2", Ok(())),
    ];
    for (id, flag, value, wanted) in rows {
        let fake = Fake::new("docker", "1.44").with(flag, value);
        let engine = fake.connect(Limits::default()).await.expect("it connects");
        let ended = engine.end_shell(id, &token).await;
        assert_eq!(ended, wanted, "{flag} {value} {id}");
    }
}
