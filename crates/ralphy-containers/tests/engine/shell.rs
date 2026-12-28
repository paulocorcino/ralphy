//! A shell in a container: which one, and the end of its processes.

use ralphy_containers::{
    EngineCause, EngineError, EngineKind, EngineSearch, FoundEngine, Limits, Programs,
    ShellRefused, ShellStays, ShellToken, TunnelCommand,
};
use serde_json::{json, Value};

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

    // The words of an engine for a program that is not there, or other ones.
    let words = r#"exec: "sh": executable file not found in $PATH"#;
    let other = "exec format error";
    let start = "/exec/1/start=400";
    let said = |text: &str| json!({ "message": text }).to_string();
    let rows = [
        (["bash", "", ""], Ok("bash")),
        (["none", "", ""], Err(json!("not found in $PATH"))),
        (["none", start, &said(words)], Err(json!(words))),
        (["none", start, &said(other)], Ok("sh")),
    ];
    for ([shells, status, says], wanted) in rows {
        let fake = Fake::new("docker", "1.44").with("--shells", shells);
        let fake = fake.with("--status", status).with("--says", says);
        let engine = found(&fake, programs.clone()).await;
        let shell = match engine.shell(&id, &token).await {
            Ok(command) => Ok(command.into_parts().1.pop().expect("it has arguments")),
            Err(ShellRefused::NoShell(text)) => Err(json!(text)),
            Err(other) => panic!("{shells} {status}: {other:?}"),
        };
        assert_eq!(shell, wanted.map(Into::into), "{shells} {status} {says}");
    }

    let fake = Fake::new("docker", "1.44");
    let engine = found(&fake, programs).await;
    let gone = engine.shell(&"f".repeat(64), &token).await;
    let Err(ShellRefused::Engine(gone)) = gone else {
        panic!("the engine refuses it: {gone:?}");
    };
    assert_eq!(gone.cause(), &EngineCause::Refused { status: 404 });
}

#[tokio::test]
async fn the_cleanup_names_its_token_as_an_argument() {
    let tokens = [ShellToken::of([1; 16]), ShellToken::of([2; 16])];
    for (name, api, letter) in [("docker", "1.44", "a"), ("podman", "1.40", "c")] {
        let fake = Fake::new(name, api);
        let engine = fake.connect(&Limits::default()).await.expect("it connects");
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
    let exec = format!("/containers/{id}/exec=409");
    let start = "/exec/1/start=400";
    let refused = |status| ShellStays::from(EngineError::from(EngineCause::Refused { status }));
    let rows = [
        (&id, "--leaves", "2", Err(ShellStays::Left(2))),
        (&id, "--status", &exec, Err(refused(409))),
        (&id, "--status", start, Err(refused(400))),
        (&"f".repeat(64), "--leaves", "2", Ok(())),
    ];
    for (id, flag, value, wanted) in rows {
        let fake = Fake::new("docker", "1.44").with(flag, value);
        let engine = fake.connect(&Limits::default()).await.expect("it connects");
        let ended = engine.end_shell(id, &token).await;
        assert_eq!(ended, wanted, "{flag} {value} {id}");
    }
}

#[tokio::test]
async fn a_missing_tool_is_the_final_end_of_a_cleanup() {
    let token = ShellToken::of([1; 16]);
    let words = r#"exec: "sh": executable file not found in $PATH"#;
    let message = json!({ "message": words }).to_string();
    let not_started = [("--status", "/exec/1/start=400"), ("--says", &message)];
    let rows = [
        (&[("--shells", "bash")][..], "not found in $PATH"),
        (&not_started, words),
    ];
    for (flags, said) in rows {
        let fake = Fake::new("docker", "1.44");
        let fake = flags.iter().fold(fake, |fake, (f, v)| fake.with(f, v));
        let engine = fake.connect(&Limits::default()).await.expect("it connects");
        let stays = engine.end_shell(&"a".repeat(64), &token).await;
        let stays = stays.expect_err("the image has no `sh`");
        assert!(stays.is_final(), "{stays:?}");
        assert_eq!(json!(stays.text()), said);
        // The same answer for a container that is gone is a success.
        let gone = engine.end_shell(&"f".repeat(64), &token).await;
        assert_eq!(gone, Ok(()));
    }
}
