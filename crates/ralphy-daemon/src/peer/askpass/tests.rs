use std::net::{Ipv4Addr, TcpStream};
use std::time::{Duration, Instant};

use super::*;

const TTL: Duration = Duration::from_secs(60);

fn ask(env: &str, prompt: &str) -> Option<String> {
    request(env, prompt).map(|r| r.to_string()).ok()
}

fn env_of(listener: &Listener, nonce: &str) -> String {
    format!("{}:{nonce}", listener.port())
}

fn listed(prompt: &str, count: u32) -> Rule {
    Rule::Listed(vec![(prompt.to_owned(), count)])
}

#[test]
fn a_prompt_outside_the_list_gets_no_answer() {
    let registry = Arc::new(Registry::default());
    let listener = Listener::start(Arc::clone(&registry)).unwrap();
    let nonce = registry.register("s3cret", listed("Enter passphrase:", 1), TTL);
    let env = env_of(&listener, &nonce);
    assert_eq!(ask(&env, "Verification code:"), None);
    assert_eq!(ask(&env, "Enter passphrase:"), Some("s3cret".to_owned()));
    assert_eq!(
        registry.asked(&nonce).unhandled.as_deref(),
        Some("Verification code:")
    );
}

#[test]
fn a_spent_nonce_answers_nothing() {
    let registry = Arc::new(Registry::default());
    let listener = Listener::start(Arc::clone(&registry)).unwrap();
    let nonce = registry.register("s3cret", listed("Enter passphrase:", 1), TTL);
    let env = env_of(&listener, &nonce);
    assert_eq!(ask(&env, "Enter passphrase:"), Some("s3cret".to_owned()));
    assert_eq!(ask(&env, "Enter passphrase:"), None);
    assert!(registry.asked(&nonce).answered);
}

#[test]
fn a_late_nonce_answers_nothing() {
    let registry = Arc::new(Registry::default());
    let listener = Listener::start(Arc::clone(&registry)).unwrap();
    let nonce = registry.register("s3cret", Rule::password(), Duration::from_millis(50));
    let env = env_of(&listener, &nonce);
    std::thread::sleep(Duration::from_millis(120));
    assert_eq!(ask(&env, "Password:"), None);
}

#[test]
fn an_idle_connection_does_not_block_another() {
    let registry = Arc::new(Registry::default());
    let listener = Listener::start(Arc::clone(&registry)).unwrap();
    let nonce = registry.register("s3cret", Rule::password(), TTL);
    let _idle = TcpStream::connect((Ipv4Addr::LOCALHOST, listener.port())).unwrap();
    let started = Instant::now();
    assert_eq!(
        ask(&env_of(&listener, &nonce), "Password:"),
        Some("s3cret".to_owned())
    );
    assert!(started.elapsed() < Duration::from_millis(1500));
}

/// Each idle connection has a thread, and another account can open them.
#[test]
fn a_request_over_the_limit_is_closed() {
    let registry = Arc::new(Registry::default());
    let listener = Listener::start(Arc::clone(&registry)).unwrap();
    let nonce = registry.register("s3cret", Rule::password(), TTL);
    let env = env_of(&listener, &nonce);
    let open = || TcpStream::connect((Ipv4Addr::LOCALHOST, listener.port())).unwrap();
    let idle: Vec<_> = (0..MAX_OPEN).map(|_| open()).collect();
    assert_eq!(ask(&env, "Password:"), None);
    drop(idle);
    let until = Instant::now() + Duration::from_secs(5);
    while ask(&env, "Password:").is_none() {
        assert!(Instant::now() < until, "a request that ended still counts");
    }
}

#[test]
fn a_request_sent_byte_by_byte_has_one_limit() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let mut slow = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (mut stream, _) = listener.accept().unwrap();
    let writer = std::thread::spawn(move || {
        // Each byte comes long before the limit; the write fails once the reader is gone.
        for _ in 0..100 {
            if slow.write_all(b"x").is_err() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    });
    let started = Instant::now();
    read_request(&mut stream, Duration::from_millis(200)).unwrap_err();
    assert!(started.elapsed() < Duration::from_millis(1500));
    drop(stream);
    writer.join().unwrap();
}

#[test]
fn serve_answers_only_the_askpass_that_has_the_nonce() {
    let (replies, unhandled) = serve("s3cret", |env| {
        assert!(env.iter().all(|(_, v)| !v.contains("s3cret")));
        assert!(env
            .iter()
            .any(|(k, v)| k == "SSH_ASKPASS_REQUIRE" && v == "force"));
        let (_, value) = env
            .iter()
            .find(|(k, _)| k == ASKPASS_ENV)
            .expect("the askpass variable");
        let (port, _) = value.split_once(':').expect("port:nonce");
        let wrong = format!("{port}:{}", "0".repeat(64));
        Ok([
            ask(&wrong, "Password:"),
            ask(value, "Verification code:"),
            ask(value, "Password:"),
        ])
    })
    .unwrap();
    assert_eq!(replies, [None, None, Some("s3cret".to_owned())]);
    assert_eq!(unhandled.as_deref(), Some("Verification code:"));
}

#[test]
fn the_password_rule_answers_the_password_prompt_once() {
    let mut rule = Rule::password();
    let mut unhandled = None;
    assert!(rule.decide("root@10.1.1.4's password:", &mut unhandled));
    assert!(!rule.decide("root@10.1.1.4's password:", &mut unhandled));
    assert_eq!(unhandled, None);

    let mut rule = Rule::password();
    assert!(!rule.decide("Verification code:", &mut unhandled));
    assert_eq!(unhandled.as_deref(), Some("Verification code:"));
    assert!(rule.decide("(user@mac) Password:", &mut unhandled));

    let mut rule = Rule::password();
    let mut unhandled = None;
    assert!(rule.decide("Password:", &mut unhandled));
    assert!(!rule.decide("New password:", &mut unhandled));
    assert_eq!(unhandled.as_deref(), Some("New password:"));
}

/// Which of `prompts` get the secret, asked in order.
fn answered(mut rule: Rule, prompts: &[&str]) -> Vec<bool> {
    let ask = |prompt: &&str| rule.decide(prompt, &mut None);
    prompts.iter().map(ask).collect()
}

/// The prompts of `ssh-keygen`, from OpenSSH 9.5 and 10.0.
#[test]
fn each_ssh_keygen_prompt_gets_one_answer() {
    let plain = "Enter passphrase (empty for no passphrase):";
    let named = "Enter passphrase for \"k\" (empty for no passphrase):";
    let other = "Enter passphrase for \"other\" (empty for no passphrase):";
    let new = "Enter new passphrase (empty for no passphrase):";
    let again = "Enter same passphrase again:";
    let old = "Enter old passphrase:";
    let made = || Rule::new_key(std::path::Path::new("k"));
    assert_eq!(answered(made(), &[plain, again]), [true, true]);
    assert_eq!(
        answered(made(), &[named, again, again]),
        [true, true, false]
    );
    assert_eq!(answered(made(), &[other, new, old]), [false; 3]);
    let added = Rule::first_passphrase();
    assert_eq!(
        answered(added, &[old, plain, new, again, new]),
        [false, false, true, true, false]
    );
    let opened = || Rule::open_key(std::path::Path::new("k"));
    let (asks, asks_named) = ("Enter passphrase:", "Enter passphrase for \"k\":");
    assert_eq!(
        answered(opened(), &[plain, old, asks, asks]),
        [false, false, true, false]
    );
    let prompts = [
        other,
        "Enter passphrase for \"other\":",
        asks_named,
        asks_named,
    ];
    assert_eq!(answered(opened(), &prompts), [false, false, true, false]);
}

#[test]
fn the_keychain_option_is_only_for_apples_ssh() {
    let of = |on_macos, ssh| ssh::keeps_in_keychain(on_macos, std::path::Path::new(ssh));
    assert!(of(true, "/usr/bin/ssh"));
    assert!(!of(true, "/opt/homebrew/bin/ssh"));
    assert!(!of(false, "/usr/bin/ssh"));
}

#[test]
fn a_prompt_for_another_key_gets_no_answer() {
    let key = std::path::Path::new("/home/me/.ralphy/ssh/peer_ed25519.0011223344556677");
    let prompt = "Enter passphrase for key '/home/me/.ralphy/ssh/peer_ed25519.0011223344556677':";
    let others = [
        "Enter passphrase for key '/home/me/.ssh/id_ed25519':",
        "Enter passphrase for key '/home/me/.ralphy/ssh/peer_ed25519.8899aabbccddeeff':",
        "Enter passphrase for key '/home/me/.ralphy/ssh/peer_ed25519.0011':",
        "Enter passphrase for '/home/me/.ralphy/ssh/peer_ed25519.0011223344556677':",
        "/home/me/.ralphy/ssh/peer_ed25519.0011223344556677",
        "me@host's password:",
        "Are you sure you want to continue connecting (yes/no/[fingerprint])?",
        "",
    ];
    let mut rule = Rule::peer_key(key);
    let mut unhandled = None;
    for other in others {
        assert!(!rule.decide(other, &mut unhandled), "{other}");
    }
    assert!(!rule.decide(&format!("{prompt} {prompt}"), &mut unhandled));
    assert!(rule.decide(prompt, &mut unhandled));
    assert!(!rule.decide(prompt, &mut unhandled), "one answer");
}

/// The words are the ones of OpenSSH 8.9, 9.5 and 10.0 (measured 2026-12-25).
#[test]
fn a_refused_sign_in_says_if_the_key_is_the_reason() {
    use KeyRefused::{Passphrase, PathCut};
    let store = format!("/home/{}é/ssh", "x".repeat(60));
    let key = PathBuf::from(format!("{store}/peer_ed25519.0011223344556677"));
    let refused = "me@host: Permission denied (publickey,password).";
    let find = |answered, prompt: Option<&str>, said| {
        let asked = Asked {
            answered,
            unhandled: prompt.map(str::to_owned),
        };
        KeyRefused::find(&key, &asked, said)
    };
    assert_eq!(find(true, None, refused), Some(Passphrase));
    assert_eq!(find(false, None, refused), None, "the host refused the key");
    let second_factor = "me@host: Permission denied (keyboard-interactive).";
    assert_eq!(find(true, None, second_factor), None);
    assert_eq!(find(true, None, "Connection reset by peer"), None);

    let cut = format!("Enter passphrase for key '{store}/peer_ed25519.00':");
    let in_a_character = format!(
        "Enter passphrase for key '/home/{}\u{fffd}':",
        "x".repeat(60)
    );
    for prompt in [&cut, &in_a_character] {
        assert_eq!(
            find(false, Some(prompt), refused),
            Some(PathCut),
            "{prompt}"
        );
    }
    for prompt in ["Enter passphrase for key '/home/other':", "Password:"] {
        assert_eq!(find(false, Some(prompt), refused), None, "{prompt}");
    }
}
