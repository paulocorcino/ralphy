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
        registry.unhandled(&nonce).as_deref(),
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
}
