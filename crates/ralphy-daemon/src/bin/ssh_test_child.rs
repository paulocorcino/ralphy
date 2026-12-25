//! Test helper child of `tests/peer_key.rs` and `tests/peer_tunnel/peer_key.rs`:
//! it stands in for `ssh-keygen`, for `ssh`, and for the `ralphy` that runs them.
//!
//! - Copied as `ssh`, it asks for the passphrase of the key file of its argv as
//!   OpenSSH does, adds the file and the answer to `ssh.log` beside itself, and
//!   ends. With the word `refuse` in `mode` it says that the host took no key.
//! - Copied as `ssh-keygen` and called with `-p`, it adds its arguments to
//!   `argv.log` and encrypts the key file after the prompts of OpenSSH. A key
//!   that is encrypted, or the word `old` in `mode`, makes it ask for the old
//!   passphrase first.
//! - Copied as `ssh-keygen`, it adds its arguments to `argv.log` beside itself,
//!   asks its askpass program the two prompts of OpenSSH 10.0, and writes a key
//!   file with a header that says if the answer was empty. An argument or a
//!   variable of its environment that holds the answer adds the line `leaked`.
//!   The file `mode` beside it changes that: `fail` ends with an error after the
//!   key is half written, `silent` asks nothing, `mixed` writes another public
//!   half.
//! - Started with `RALPHY_ASKPASS`, it is the askpass side of `ralphy`.
//! - Called with `<store>`, it runs the first sealing as the daemon does, and
//!   fails with what that could not do.
//! - Called with `<store> <ssh>`, it gets the peer key as `ralphy host add`
//!   does, and prints the path of the key.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{bail, ensure, Context, Result};
use data_encoding::BASE64;
use ralphy_daemon::peer::askpass::{run_child, ASKPASS_ENV};
use ralphy_daemon::peer::key::{ensure_peer_key, peer_keygen, read_header};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    run(&args)
}

fn run(args: &[String]) -> Result<()> {
    let exe = std::env::current_exe()?;
    // `ssh` and `ssh-keygen` have the variable of askpass too, so the name decides first.
    match exe.file_stem().and_then(|name| name.to_str()) {
        Some("ssh-keygen") => return keygen(&exe, args),
        Some("ssh") => return ssh(&exe, args),
        _ => {}
    }
    if let Ok(env) = std::env::var(ASKPASS_ENV) {
        let prompt = args.first().context("askpass has no prompt")?;
        return run_child(&env, prompt, std::io::stdout());
    }
    let (store, ssh) = match args {
        [store] => return first_sealing(Path::new(store)),
        [store, ssh] => (store, ssh),
        _ => bail!("usage: <store> [<ssh>]"),
    };
    let generate = peer_keygen(PathBuf::from(ssh), "ralphy-peer@test".to_owned());
    let key = ensure_peer_key(Path::new(store), generate)?;
    writeln!(std::io::stdout(), "{}", key.path.display())?;
    Ok(())
}

fn first_sealing(store: &Path) -> Result<()> {
    let first = ralphy_daemon::sealed::first_sealing(store, &[]);
    first.level?;
    let undone: Vec<_> = first.undone.iter().map(|e| format!("{e:#}")).collect();
    ensure!(undone.is_empty(), "{}", undone.join("; "));
    Ok(())
}

fn keygen(exe: &Path, args: &[String]) -> Result<()> {
    let folder = exe.parent().context("a folder")?;
    let mode = std::fs::read_to_string(folder.join("mode")).unwrap_or_default();
    let mut log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(folder.join("argv.log"))?;
    writeln!(log, "{}", args.join(" "))?;
    let path = args.last().context("no file to write")?;

    let encrypts = args.iter().any(|arg| arg == "-p");
    let first = if encrypts {
        let old = read_header(&std::fs::read(path)?)?.encrypted || mode == "old";
        ensure!(
            !old || !ask("Enter old passphrase: ")?.is_empty(),
            "Failed to load key {path}: incorrect passphrase supplied to decrypt private key"
        );
        "Enter new passphrase (empty for no passphrase): ".to_owned()
    } else {
        format!("Enter passphrase for \"{path}\" (empty for no passphrase): ")
    };
    let answer = if mode == "silent" {
        String::new()
    } else {
        let first = ask(&first)?;
        let second = ask("Enter same passphrase again: ")?;
        ensure!(first == second, "the two answers are not the same");
        first
    };
    let in_env = || std::env::vars().any(|(_, value)| value.contains(&answer));
    if !answer.is_empty() && (args.iter().any(|arg| arg.contains(&answer)) || in_env()) {
        writeln!(log, "leaked")?;
    }
    write_key(path, answer.is_empty())?;
    ensure!(mode != "fail", "the disk is full");
    if encrypts {
        return Ok(());
    }
    let public: &[u8] = if mode == "mixed" { b"OTHER" } else { b"PEER" };
    let line = format!("ssh-ed25519 {} ralphy-peer@test\n", BASE64.encode(public));
    std::fs::write(format!("{path}.pub"), line)?;
    Ok(())
}

fn ssh(exe: &Path, args: &[String]) -> Result<()> {
    let folder = exe.parent().context("a folder")?;
    let key = args.iter().skip_while(|arg| *arg != "-i").nth(1);
    let line = match key {
        Some(path) => {
            let answer = ask(&format!("Enter passphrase for key '{path}': "))?;
            format!("{path} {answer}")
        }
        None => "no key file".to_owned(),
    };
    let mut log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(folder.join("ssh.log"))?;
    writeln!(log, "{line}")?;
    let mode = std::fs::read_to_string(folder.join("mode")).unwrap_or_default();
    if mode == "refuse" {
        bail!("me@svrapp: Permission denied (publickey).");
    }
    bail!("Connection to svrapp closed by remote host.")
}

/// What the askpass program answers to `prompt`; empty when it fails, as
/// OpenSSH reads it.
fn ask(prompt: &str) -> Result<String> {
    let askpass = std::env::var_os("SSH_ASKPASS").context("no askpass program")?;
    let out = Command::new(askpass)
        .arg(prompt)
        .stdin(Stdio::null())
        .output()?;
    if !out.status.success() {
        return Ok(String::new());
    }
    Ok(String::from_utf8(out.stdout)?.trim_end().to_owned())
}

/// A key file of OpenSSH whose public half is the bytes `PEER`.
fn write_key(path: &str, plain: bool) -> Result<()> {
    let mut bytes = b"openssh-key-v1\0".to_vec();
    let cipher: &[u8] = if plain { b"none" } else { b"aes256-ctr" };
    for part in [cipher, b"bcrypt", b"options"] {
        push(&mut bytes, part)?;
    }
    bytes.extend(1u32.to_be_bytes());
    push(&mut bytes, b"PEER")?;
    push(&mut bytes, b"the private half")?;
    let label = "OPENSSH PRIVATE KEY";
    let body = BASE64.encode(&bytes);
    let text = format!("-----BEGIN {label}-----\n{body}\n-----END {label}-----\n");
    std::fs::write(path, text)?;
    Ok(())
}

fn push(bytes: &mut Vec<u8>, part: &[u8]) -> Result<()> {
    bytes.extend(u32::try_from(part.len())?.to_be_bytes());
    bytes.extend(part);
    Ok(())
}
