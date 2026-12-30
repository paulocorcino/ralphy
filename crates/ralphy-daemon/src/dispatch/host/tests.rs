use serde_json::json;

use super::*;

const FP: &str = "SHA256:mIlxA9k46MmM6qdJOdMnAQpzGxF4WIVVL+fj+wZbw0g";

fn key_file() -> &'static str {
    if cfg!(windows) {
        r"C:\keys\id_ed25519"
    } else {
        "/home/me/.ssh/id_ed25519"
    }
}

fn argv(verb: Verb, payload: &serde_json::Value) -> Vec<String> {
    host_argv(verb, payload).unwrap_or_else(|e| panic!("{verb:?} {payload}: {e}"))
}

#[test]
fn host_argv_composes_each_verb() {
    assert_eq!(argv(Verb::HostAliases, &json!({})), ["host", "aliases"]);
    assert_eq!(
        argv(Verb::HostKey, &json!({"destination": "svrapp"})),
        ["host", "key", "svrapp"]
    );
    assert_eq!(
        argv(
            Verb::HostTrust,
            &json!({"destination": "me@10.0.0.5", "fingerprint": FP})
        ),
        ["host", "trust", "me@10.0.0.5", "--fingerprint", FP]
    );
    assert_eq!(
        argv(Verb::HostCheck, &json!({"destination": "svrapp"})),
        ["host", "check", "svrapp", "--json"]
    );
    assert_eq!(
        argv(
            Verb::HostAdd,
            &json!({"destination": "ssh://me@10.0.0.5:2222", "identity": key_file(), "name": "vps"})
        ),
        [
            "host",
            "add",
            "ssh://me@10.0.0.5:2222",
            "--json",
            "--identity",
            key_file(),
            "--name",
            "vps"
        ]
    );
    assert_eq!(
        argv(
            Verb::HostInstall,
            &json!({"destination": "svrapp", "identity": key_file(), "name": "vps"})
        ),
        [
            "host",
            "install",
            "svrapp",
            "--json",
            "--identity",
            key_file()
        ],
        "install takes no name"
    );
    assert_eq!(
        argv(
            Verb::HostCheck,
            &json!({"destination": "svrapp", "identity": "", "name": null})
        ),
        ["host", "check", "svrapp", "--json"],
        "an empty or null optional is not given"
    );
}

#[test]
fn a_password_adds_the_stdin_flag_and_never_enters_the_argv() {
    for verb in [Verb::HostCheck, Verb::HostAdd, Verb::HostInstall] {
        let payload = json!({"destination": "svrapp", "password": "hunter2"});
        let composed = argv(verb, &payload);
        assert_eq!(
            composed.last().map(String::as_str),
            Some("--password-stdin")
        );
        assert!(
            !composed.iter().any(|a| a.contains("hunter2")),
            "{composed:?}"
        );
        let password = host_password(verb, &payload).unwrap().expect("a password");
        assert_eq!(password.as_str(), "hunter2");
    }
    let empty = json!({"destination": "svrapp", "password": ""});
    assert!(host_password(Verb::HostAdd, &empty).unwrap().is_none());
    assert!(!argv(Verb::HostAdd, &empty).contains(&"--password-stdin".to_owned()));
}

#[test]
fn a_password_is_refused_where_it_does_not_belong() {
    let with = |password: serde_json::Value| json!({"destination": "svrapp", "password": password});
    assert!(host_password(Verb::HostTrust, &with(json!("x"))).is_err());
    assert!(host_password(Verb::HostRemove, &with(json!("x"))).is_err());
    assert!(host_password(Verb::HostAdd, &with(json!(12))).is_err());
    assert!(host_password(Verb::HostAdd, &with(json!("a\u{0}b"))).is_err());
    assert!(host_password(Verb::HostAdd, &with(json!("x".repeat(1025)))).is_err());
    assert!(host_argv(Verb::HostAdd, &with(json!(12))).is_err());
}

#[test]
fn host_argv_remove_rotates_or_uninstalls_only_when_asked() {
    let id = "01ARZ3NDEKTSV4RRFFQ69G5FC0";
    assert_eq!(
        argv(Verb::HostRemove, &json!({"host": id, "rotate_token": true})),
        ["host", "remove", id, "--json", "--rotate-token"]
    );
    assert_eq!(
        argv(Verb::HostRemove, &json!({"host": id, "uninstall": true})),
        ["host", "remove", id, "--json", "--uninstall"]
    );
    for payload in [
        json!({"host": id, "rotate_token": false, "uninstall": false}),
        json!({"host": id}),
    ] {
        assert_eq!(
            argv(Verb::HostRemove, &payload),
            ["host", "remove", id, "--json"]
        );
    }
    assert_eq!(
        host_argv(
            Verb::HostRemove,
            &json!({"host": id, "rotate_token": "yes"})
        ),
        Err(ArgvError::BadParam("rotate_token"))
    );
}

#[test]
fn host_argv_refuses_an_option_or_a_broken_value() {
    for dest in ["-oProxyCommand=x", "a b", "", "x\n", "tab\there"] {
        assert_eq!(
            host_argv(Verb::HostAdd, &json!({"destination": dest})),
            Err(ArgvError::BadParam("destination")),
            "{dest:?}"
        );
    }
    assert_eq!(
        host_argv(Verb::HostCheck, &json!({})),
        Err(ArgvError::BadParam("destination"))
    );
    assert_eq!(
        host_argv(Verb::HostRemove, &json!({"host": "-x"})),
        Err(ArgvError::BadParam("host"))
    );
    assert_eq!(
        host_argv(
            Verb::HostAdd,
            &json!({"destination": "svrapp", "identity": "keys/id"})
        ),
        Err(ArgvError::BadParam("identity"))
    );
    assert_eq!(
        host_argv(
            Verb::HostAdd,
            &json!({"destination": "svrapp", "name": "-oX"})
        ),
        Err(ArgvError::BadParam("name"))
    );
    for fp in ["MD5:aa", "SHA256:short", "", &format!("{FP}=")] {
        assert_eq!(
            host_argv(
                Verb::HostTrust,
                &json!({"destination": "svrapp", "fingerprint": fp})
            ),
            Err(ArgvError::BadParam("fingerprint")),
            "{fp:?}"
        );
    }
}

#[test]
fn host_argv_refuses_a_verb_outside_the_family() {
    assert_eq!(
        host_argv(Verb::Run, &json!({})),
        Err(ArgvError::BadParam("verb"))
    );
}

#[test]
fn host_argv_pins_every_limit() {
    let refused = |verb: Verb, payload: serde_json::Value, field: &'static str| {
        assert_eq!(
            host_argv(verb, &payload),
            Err(ArgvError::BadParam(field)),
            "{payload}"
        );
    };
    for dest in ["a\u{0}b".to_owned(), "\u{7f}".to_owned(), "x".repeat(256)] {
        refused(Verb::HostKey, json!({"destination": dest}), "destination");
    }
    assert!(host_argv(Verb::HostKey, &json!({"destination": "x".repeat(255)})).is_ok());
    for name in ["a b".to_owned(), "a\u{1}".to_owned(), "n".repeat(65)] {
        refused(
            Verb::HostAdd,
            json!({"destination": "svrapp", "name": name}),
            "name",
        );
    }
    let with_newline = format!("{}\n", key_file());
    let too_long = format!("{}{}", key_file(), "k".repeat(4096));
    for identity in [with_newline, too_long] {
        refused(
            Verb::HostAdd,
            json!({"destination": "svrapp", "identity": identity}),
            "identity",
        );
    }
    refused(
        Verb::HostTrust,
        json!({"destination": "svrapp", "fingerprint": format!("SHA256:{}", "-".repeat(43))}),
        "fingerprint",
    );
}

#[test]
fn a_bad_identity_is_reported_before_a_bad_name() {
    assert_eq!(
        host_argv(
            Verb::HostAdd,
            &json!({"destination": "svrapp", "identity": "keys/id", "name": "-oX"})
        ),
        Err(ArgvError::BadParam("identity"))
    );
}

#[test]
fn only_a_verb_that_can_restart_the_host_gets_the_agreement() {
    let agreed = json!({"destination": "svrapp", "host": "vps", "close_consoles": true});
    for verb in [Verb::HostAdd, Verb::HostInstall, Verb::HostRemove] {
        assert_eq!(argv(verb, &agreed).last().unwrap(), "--yes", "{verb:?}");
    }
    assert!(!argv(Verb::HostCheck, &agreed).contains(&"--yes".to_owned()));
}
