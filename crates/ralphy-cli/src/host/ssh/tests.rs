use std::path::{Path, PathBuf};

use anyhow::Result;

use super::*;

/// A host that answers from a table: the first entry whose needle the command
/// contains wins. It records every call, so a test can assert what was sent
/// and in which order.
#[derive(Default)]
pub(crate) struct FakeHost {
    pub answers: Vec<(String, HostOutput)>,
    pub calls: Vec<(Option<PathBuf>, String, Vec<u8>)>,
    /// The operator gave a password.
    pub password: bool,
    /// A prompt the host asks in a password session instead of the password.
    pub prompt: Option<String>,
    /// The key file of each sign-in with a named key.
    pub proofs: Vec<PathBuf>,
    /// The `-o` options each call ran with, in the order of `calls`.
    pub options: Vec<Vec<String>>,
    /// The options [`HostShell::set_options`] set last.
    pub current: Vec<String>,
    /// The answer to a knock, and the options of each knock.
    pub knock: Option<HostOutput>,
    pub knocks: Vec<Vec<String>>,
    /// Why the knock could not start, when it cannot.
    pub knock_error: Option<String>,
    /// The address and port `ssh` says it connects to.
    pub resolved: Option<(String, u16)>,
}

/// The identity a password session is recorded with.
pub(crate) const PASSWORD: &str = "<password>";

impl FakeHost {
    pub(crate) fn answer(mut self, needle: &str, out: HostOutput) -> Self {
        self.answers.push((needle.to_owned(), out));
        self
    }

    /// A host whose Ralphy is older than `doctor`, the Ralphy the flow tests
    /// written before `doctor` stand for.
    pub(crate) fn before_doctor() -> Self {
        Self::default().old_ralphy()
    }

    /// A host whose Ralphy is older than `doctor`: clap refuses the unknown
    /// subcommand.
    pub(crate) fn old_ralphy(self) -> Self {
        self.answer(
            "doctor --json",
            out(2, "", "error: unrecognized subcommand 'doctor'\n"),
        )
    }

    pub(crate) fn with_password(mut self) -> Self {
        self.password = true;
        self
    }

    /// The commands sent in a password session.
    pub(crate) fn password_commands(&self) -> Vec<&str> {
        self.calls
            .iter()
            .filter(|c| c.0.as_deref() == Some(Path::new(PASSWORD)))
            .map(|c| c.1.as_str())
            .collect()
    }

    pub(crate) fn commands(&self) -> Vec<&str> {
        self.calls.iter().map(|c| c.1.as_str()).collect()
    }

    /// The index of the first recorded command that contains `needle`.
    pub(crate) fn index_of(&self, needle: &str) -> Option<usize> {
        self.calls.iter().position(|c| c.1.contains(needle))
    }
}

impl HostShell for FakeHost {
    fn run(&mut self, identity: Option<&Path>, command: &str, stdin: &[u8]) -> Result<HostOutput> {
        self.calls.push((
            identity.map(Path::to_path_buf),
            command.to_owned(),
            stdin.to_vec(),
        ));
        self.options.push(self.current.clone());
        let pos = self
            .answers
            .iter()
            .position(|(needle, _)| command.contains(needle.as_str()))
            .unwrap_or_else(|| panic!("the fake host has no answer for {command:?}"));
        // A needle answers once when a later entry has the same needle, so a
        // test can script "refused, then accepted".
        let later = self.answers[pos + 1..]
            .iter()
            .any(|(n, _)| *n == self.answers[pos].0);
        if later {
            Ok(self.answers.remove(pos).1)
        } else {
            Ok(self.answers[pos].1.clone())
        }
    }

    fn run_with_key(&mut self, key: &PeerKey, command: &str) -> Result<HostOutput> {
        self.proofs.push(key.path.clone());
        self.run(Some(&key.path), command, b"")
    }

    fn accepts(&mut self, public_line: &str) -> Result<bool> {
        anyhow::bail!("no test here asks about the key {public_line}")
    }

    fn has_password(&self) -> bool {
        self.password
    }

    fn run_with_password(&mut self, command: &str, stdin: &[u8]) -> Result<HostOutput> {
        assert!(
            self.password,
            "a password session with no password: {command:?}"
        );
        if let Some(prompt) = &self.prompt {
            let message = format!("the host asked {prompt:?}");
            return Err(ssh_error(SshFailure::Prompt, message));
        }
        self.run(Some(Path::new(PASSWORD)), command, stdin)
    }

    fn set_options(&mut self, options: Vec<String>) {
        self.current = options;
    }

    fn knock(&mut self, options: &[String]) -> Result<HostOutput> {
        self.knocks.push(options.to_vec());
        if let Some(why) = &self.knock_error {
            anyhow::bail!("{why}");
        }
        let answer = self.knock.clone();
        Ok(answer.unwrap_or_else(|| panic!("the fake host has no knock answer: {options:?}")))
    }

    fn resolve(&mut self) -> Result<(String, u16)> {
        Ok(self
            .resolved
            .clone()
            .unwrap_or_else(|| panic!("the fake host has no resolved address")))
    }
}

pub(crate) fn out(code: i32, stdout: &str, stderr: &str) -> HostOutput {
    HostOutput {
        code: Some(code),
        stdout: stdout.to_owned(),
        stderr: stderr.to_owned(),
    }
}

#[test]
fn ssh_argv_is_strict_and_batch() {
    let argv = ssh_argv(Path::new("ssh"), "svrapp", None, "uname -s");
    assert!(
        argv.iter().any(|a| a == "StrictHostKeyChecking=yes"),
        "{argv:?}"
    );
    assert!(argv.iter().any(|a| a == "BatchMode=yes"), "{argv:?}");
    let dash = argv.iter().position(|a| a == "--").expect("a -- separator");
    assert_eq!(argv[dash + 1], "svrapp");
    assert_eq!(argv.last().map(String::as_str), Some("uname -s"));
    assert!(!argv.iter().any(|a| a == "-i"), "{argv:?}");

    let argv = ssh_argv(
        Path::new("ssh"),
        "svrapp",
        Some(KeyFile::Operator(Path::new("peer_ed25519"))),
        "uname -s",
    );
    let i = argv.iter().position(|a| a == "-i").expect("-i");
    assert_eq!(argv[i + 1], "peer_ed25519");
    assert!(argv.iter().any(|a| a == "IdentitiesOnly=yes"), "{argv:?}");
    let dash = argv.iter().position(|a| a == "--").expect("a -- separator");
    assert!(i < dash);
}

#[test]
fn the_operators_key_keeps_batch_mode() {
    let base = "ssh -o BatchMode=yes -o StrictHostKeyChecking=yes -o ConnectTimeout=15 \
                -o ServerAliveInterval=15 -o ServerAliveCountMax=3";
    let argv = |key| ssh_argv(Path::new("ssh"), "svrapp", key, "exit").join(" ");
    assert_eq!(argv(None), format!("{base} -- svrapp exit"));
    assert_eq!(
        argv(Some(KeyFile::Operator(Path::new("mine")))),
        format!("{base} -i mine -o IdentitiesOnly=yes -- svrapp exit")
    );
}

#[test]
fn tunnel_and_host_flow_share_the_options() {
    let spec = ralphy_daemon::peer::TunnelSpec {
        destination: "svrapp".to_owned(),
        peer_port: 7257,
        peer_socket: None,
        local_port: 7401,
        identity_file: Some("key".to_owned()),
        uses_peer_key: true,
        local_name: None,
    };
    let ssh = Path::new("ssh");
    let options = "-o BatchMode=no -o PreferredAuthentications=publickey \
                   -o NumberOfPasswordPrompts=1 -o IdentitiesOnly=yes \
                   -o AddKeysToAgent=no -o StrictHostKeyChecking=yes";
    for argv in [
        ralphy_daemon::peer::tunnel::tunnel_argv(ssh, &spec),
        ssh_argv(ssh, "svrapp", Some(KeyFile::Peer(Path::new("key"))), "exit"),
    ] {
        let text = argv.join(" ");
        assert!(text.contains(options) && text.contains("-i key"), "{text}");
        // `ssh` keeps the first value of an option.
        for name in ["BatchMode=", "IdentitiesOnly=", "StrictHostKeyChecking="] {
            assert_eq!(text.matches(name).count(), 1, "{text}");
        }
    }
}

/// A shared connection of the operator's config is open with another key.
#[test]
fn the_proof_of_a_key_uses_no_shared_connection() {
    let argv = proof_argv(Path::new("ssh"), "svrapp", Path::new("key"), "uname -s").join(" ");
    let alone = "-i key -o ControlMaster=no -o ControlPath=none -o IdentityAgent=none \
                 -- svrapp uname -s";
    assert!(argv.ends_with(alone), "{argv}");
}

/// A host that does not have the line of the key is asked for the password; a
/// key that does not open is not the refusal of the host.
#[test]
fn a_key_that_does_not_open_is_not_a_host_that_refuses_it() {
    let refused = |answered, code| {
        let asked = Asked {
            answered,
            unhandled: None,
        };
        let out = out(code, "", "me@svrapp: Permission denied (publickey).\r\n");
        refused_key(Path::new("key"), &asked, &out)
    };
    assert_eq!(refused(true, 255), Some(KeyRefused::Passphrase));
    assert_eq!(refused(false, 255), None);
    assert_eq!(refused(true, 1), None, "the words of the remote command");
}

/// The host refused this key, and `ssh` signed in with one of the operator's config.
#[test]
fn a_sign_in_with_another_key_is_no_proof() {
    let proof = |answered, code| {
        let asked = Asked {
            answered,
            unhandled: None,
        };
        ensure_the_key_signed_in("svrapp", &asked, &out(code, "Linux\n", ""))
    };
    let why = proof(false, 0).unwrap_err().to_string();
    assert!(why.contains("another key signed in"), "{why}");
    assert!(proof(true, 0).is_ok());
    // The first question to a Windows host fails there, after the sign-in.
    assert!(proof(true, 1).is_ok() && proof(false, 1).is_err());
    assert!(proof(false, 255).is_ok(), "a refusal has its own words");
}

// format of the log of `OpenSSH_for_Windows_9.5p2` with LogLevel=DEBUG1, 2026-12-25
#[test]
fn the_answer_to_an_offered_key_is_read() {
    let ours = r"C:\\Users\\me\\ralphy-replaced-key.pub ED25519 SHA256:x explicit";
    let mine = "C:/Users/me/mine ED25519 SHA256:x explicit";
    let offer = |key: &str| format!("debug1: Offering public key: {key}\n");
    let accepts = |key: &str| format!("debug1: Server accepts key: {key}\n");
    let refuses = "debug1: Authentications that can continue: publickey\n".to_owned();
    let before = format!("debug1: identity file {ours} type 3\n{refuses}");
    let answer = |log: &[String]| answer_to_offer(&format!("{before}{}", log.concat()));

    let accepted = [offer(ours), accepts(ours), offer(mine), refuses.clone()];
    assert_eq!(answer(&accepted), Some(true));
    let not_accepted = [offer(ours), refuses.clone(), offer(mine), accepts(mine)];
    assert_eq!(answer(&not_accepted), Some(false));
    // The connection ended before the answer, or the key was not offered.
    assert_eq!(answer(&[offer(ours), offer(mine), refuses]), None);
    assert_eq!(answer(&[offer(mine), accepts(mine)]), None);
}

#[test]
fn an_ssh_ends_at_the_limit_of_its_host() {
    let ssh = Ssh {
        program: std::env::current_exe().unwrap(),
        destination: "svrapp".to_owned(),
        password: None,
        options: Vec::new(),
        until: None,
        peer_key: None,
    };
    let argv = [ssh.program.display().to_string(), "--list".to_owned()];
    assert!(ssh.spawn(&argv, &[], b"").unwrap().ok());
    let why = ssh
        .until(Instant::now())
        .spawn(&argv, &[], b"")
        .unwrap_err();
    assert!(why.to_string().contains("took too long"), "{why}");
}

#[test]
fn classify_host_key_unknown() {
    // format of OpenSSH 9 with StrictHostKeyChecking=yes
    let o = out(
        255,
        "",
        "No ED25519 host key is known for svrapp and you have requested strict checking.\r\n\
         Host key verification failed.\r\n",
    );
    assert_eq!(classify(&o), Some(SshFailure::HostKeyUnknown));
}

#[test]
fn classify_host_key_changed() {
    let o = out(
        255,
        "",
        "@@@@@@@@\r\n@    WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED!     @\r\n\
         @@@@@@@@\r\nHost key verification failed.\r\n",
    );
    assert_eq!(classify(&o), Some(SshFailure::HostKeyChanged));
}

#[test]
fn classify_auth_refused() {
    let o = out(255, "", "paulo@svrapp: Permission denied (publickey).\r\n");
    assert_eq!(classify(&o), Some(SshFailure::AuthRefused));
}

#[test]
fn classify_unreachable() {
    for err in [
        "ssh: connect to host svrapp port 22: Connection refused",
        "ssh: connect to host 10.0.0.9 port 22: Connection timed out",
        "ssh: Could not resolve hostname svrapp: No such host is known.",
        "ssh: connect to host 10.0.0.9 port 22: No route to host",
    ] {
        assert_eq!(
            classify(&out(255, "", err)),
            Some(SshFailure::Unreachable),
            "{err}"
        );
    }
}

#[test]
fn classify_other_and_the_remote_commands_own_error() {
    assert_eq!(
        classify(&out(
            255,
            "",
            "kex_exchange_identification: read: Connection reset"
        )),
        Some(SshFailure::Other)
    );
    assert_eq!(classify(&out(1, "", "Permission denied")), None);
    assert_eq!(classify(&out(0, "Linux\n", "")), None);
}

#[test]
fn ssh_password_argv_asks_once_and_keeps_the_host_key_check() {
    let argv = ssh_password_argv(Path::new("ssh"), "root@10.1.1.4", "uname -s");
    for opt in [
        "StrictHostKeyChecking=yes",
        "PubkeyAuthentication=no",
        "NumberOfPasswordPrompts=1",
    ] {
        assert!(argv.iter().any(|a| a == opt), "{opt} missing: {argv:?}");
    }
    // BatchMode=yes also turns off askpass, so the password could never be
    // given.
    assert!(!argv.iter().any(|a| a.starts_with("BatchMode")), "{argv:?}");
    let dash = argv.iter().position(|a| a == "--").expect("a -- separator");
    assert_eq!(argv[dash + 1..], ["root@10.1.1.4", "uname -s"]);
}

#[test]
fn ssh_error_keeps_its_text() {
    let err = SshError {
        kind: SshFailure::Unreachable,
        message: "could not reach 10.1.1.4".to_owned(),
        key_line: Some("ssh-ed25519 AAAA".to_owned()),
    };
    assert_eq!(err.to_string(), "could not reach 10.1.1.4");
}

#[test]
fn a_knock_tests_the_key_with_the_options_and_signs_in_to_nothing() {
    let options = ["-o".to_owned(), "HostName=mac.local".to_owned()];
    let argv = knock_argv(Path::new("ssh"), "paulo@192.168.1.20", &options);
    let dash = argv.iter().position(|a| a == "--").expect("a -- separator");
    assert_eq!(argv[dash + 1..], ["paulo@192.168.1.20", "exit"]);
    assert_eq!(
        argv[dash - 4..dash],
        [
            "-o",
            "HostName=mac.local",
            "-o",
            "PreferredAuthentications=none"
        ]
    );
    assert!(argv.iter().any(|a| a == "BatchMode=yes"), "{argv:?}");
}
