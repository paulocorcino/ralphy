//! `ralphy host`: make a computer reached over SSH a peer, check it, and take
//! it out again (ADR-0067). Sign-in uses a key or an agent, or a password given
//! on standard input that adds Ralphy's key on the host; Ralphy never prompts. The
//! workbench can run these as verbs, so each one prints what it did and exits
//! non-zero when the work is incomplete.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use clap::Subcommand;
use ralphy_daemon::peer::key::{ssh_keygen, NewKey};
use ralphy_daemon::{auth, identity};

mod aliases;
mod checks;
mod consent;
mod install;
mod known;
mod pair;
mod password;
mod probe;
mod report;
mod shell;
mod ssh;

use consent::Consent;
use password::Password;
use report::Report;

#[derive(Subcommand)]
pub(crate) enum HostCommand {
    /// Add a computer you reach over SSH as a peer: its repos appear in the
    /// ADE. Sign-in uses your SSH config's key or agent, or Ralphy's own
    /// key.
    Add {
        /// An alias from your SSH config, or `user@host`.
        destination: String,
        /// The name to give the host's daemon when it has none.
        #[arg(long)]
        name: Option<String>,
        /// Sign in with this key file only, instead of your SSH config's key
        /// or agent.
        #[arg(long)]
        identity: Option<PathBuf>,
        /// Sign in with the account password read from standard input, when
        /// the host refuses every key. It is used once, to add Ralphy's key on
        /// the host, and is never stored.
        #[arg(long)]
        password_stdin: bool,
        /// Do not ask before the daemon on the host restarts, which closes the
        /// consoles open there.
        #[arg(long)]
        yes: bool,
        /// Print progress as one JSON object per line.
        #[arg(long, hide = true)]
        json: bool,
    },
    /// Show what a computer needs before `ralphy host add`. Changes nothing on
    /// the computer, except that a password adds Ralphy's key there.
    Check {
        /// An alias from your SSH config, or `user@host`.
        destination: String,
        /// The name `ralphy host add --name` would give the host's daemon.
        #[arg(long)]
        name: Option<String>,
        /// Sign in with this key file only, instead of your SSH config's key
        /// or agent.
        #[arg(long)]
        identity: Option<PathBuf>,
        /// Sign in with the account password read from standard input, when
        /// the host refuses every key. It is used once, to add Ralphy's key on
        /// the host, and is never stored.
        #[arg(long)]
        password_stdin: bool,
        /// Print progress as one JSON object per line.
        #[arg(long, hide = true)]
        json: bool,
    },
    /// Install this computer's version of Ralphy on a computer you reach over
    /// SSH, in ~/.ralphy/bin (%USERPROFILE%\.ralphy\bin on Windows). It needs
    /// no administrator, never replaces a newer version, and moves a running
    /// daemon to the installed binary.
    Install {
        /// An alias from your SSH config, or `user@host`.
        destination: String,
        /// Sign in with this key file only, instead of your SSH config's key
        /// or agent.
        #[arg(long)]
        identity: Option<PathBuf>,
        /// Sign in with the account password read from standard input, when
        /// the host refuses every key. It is used once, to add Ralphy's key on
        /// the host, and is never stored.
        #[arg(long)]
        password_stdin: bool,
        /// Do not ask before the daemon on the host restarts, which closes the
        /// consoles open there.
        #[arg(long)]
        yes: bool,
        /// Print progress as one JSON object per line.
        #[arg(long, hide = true)]
        json: bool,
    },
    /// Remove a host: delete this computer's key line on the host and forget it
    /// here. The host's daemon, repos and runs are not changed.
    Remove {
        /// The host's name, as the ADE shows it.
        name: String,
        /// Also change the host's access token. Every other computer connected
        /// to the host is disconnected.
        #[arg(long)]
        rotate_token: bool,
        /// Do not ask before the daemon on the host restarts, which closes the
        /// consoles open there.
        #[arg(long)]
        yes: bool,
        /// Print progress as one JSON object per line.
        #[arg(long, hide = true)]
        json: bool,
    },
    /// Put a new SSH key of Ralphy in the place of the one in use, on every host. A
    /// host that does not answer keeps the old key until a later run.
    #[command(hide = true)]
    ReplaceKey {
        /// Continue the replacement that runs, and do nothing when none does.
        #[arg(long = "continue")]
        only_continue: bool,
        /// Print progress as one JSON object per line.
        #[arg(long)]
        json: bool,
    },
    /// Read the access token of a host again, after the host refused the one that this
    /// computer has. It is saved here and never printed.
    #[command(hide = true)]
    RefreshToken {
        /// The id of the daemon of the host.
        id: String,
        /// Print progress as one JSON object per line.
        #[arg(long)]
        json: bool,
    },
    /// List the hosts in your SSH config as JSON, with the address, user and
    /// port SSH would use for each.
    Aliases,
    /// Show whether this computer knows the host key of a destination, and the
    /// key's fingerprint when it does not, as JSON. Signs in to nothing.
    Key {
        /// An alias from your SSH config, or `user@host`.
        destination: String,
    },
    /// Add a host's key to your `known_hosts`, only when its fingerprint is the
    /// one given.
    Trust {
        /// An alias from your SSH config, or `user@host`.
        destination: String,
        /// The fingerprint you checked, as `SHA256:...`.
        #[arg(long)]
        fingerprint: String,
    },
}

pub(crate) fn run(cmd: &HostCommand) -> Result<()> {
    ralphy_proc_util::session::end_sessions_on_stop()
        .context("preparing the end of ssh when this command is stopped")?;
    run_flow(cmd)
}

fn run_flow(cmd: &HostCommand) -> Result<()> {
    match cmd {
        HostCommand::Add {
            destination,
            name,
            identity,
            password_stdin,
            json,
            yes,
        } => asking(*json, *yes, |local, out| {
            let mut shell = ssh::Ssh::new(destination)?.with_password(password(*password_stdin)?);
            let keygen = peer_keygen(shell.program(), local);
            let descriptor = pair::add(
                &mut shell,
                local,
                destination,
                identity.as_deref(),
                name.as_deref(),
                keygen,
                |p| std::net::TcpListener::bind(("127.0.0.1", p)).is_ok(),
                &probe::probe,
                out,
            )?;
            nudge(local.port, &descriptor.daemon_id, out)
        }),
        HostCommand::Check {
            destination,
            name,
            identity,
            password_stdin,
            json,
        } => paired(*json, |local, out| {
            let mut shell = ssh::Ssh::new(destination)?.with_password(password(*password_stdin)?);
            let keygen = peer_keygen(shell.program(), local);
            pair::check(
                &mut shell,
                local,
                pair::Destination {
                    dest: destination,
                    key_file: identity.as_deref(),
                    keygen,
                },
                name.as_deref(),
                out,
            )
            .map(|_| ())
        }),
        HostCommand::Install {
            destination,
            identity,
            password_stdin,
            json,
            yes,
        } => asking(*json, *yes, |local, out| {
            let mut shell = ssh::Ssh::new(destination)?.with_password(password(*password_stdin)?);
            let keygen = peer_keygen(shell.program(), local);
            install::install(
                &mut shell,
                local,
                pair::Destination {
                    dest: destination,
                    key_file: identity.as_deref(),
                    keygen,
                },
                &mut install::Releases { store: local.store },
                out,
            )
        }),
        HostCommand::Remove {
            name,
            rotate_token,
            json,
            yes,
        } => remove(name, *rotate_token, (*json, *yes)),
        HostCommand::ReplaceKey {
            only_continue,
            json,
        } => replace_key(*only_continue, *json),
        HostCommand::RefreshToken { id, json } => refresh_token(id, *json),
        HostCommand::Aliases => {
            let list = aliases::list(&ssh_program()?)?;
            outln!("{list}");
            Ok(())
        }
        HostCommand::Key { destination } => {
            let ssh = ssh_program()?;
            let keygen = ssh_keygen(&ssh).context("no ssh-keygen program found")?;
            let state = known::key(&ssh, &keygen, destination)?;
            outln!("{state}");
            Ok(())
        }
        HostCommand::Trust {
            destination,
            fingerprint,
        } => {
            known::trust(&ssh_program()?, destination, fingerprint)?;
            outln!("Trusted the host key of {destination}.");
            Ok(())
        }
    }
}

fn remove(name: &str, rotate_token: bool, (json, yes): (bool, bool)) -> Result<()> {
    asking(json, yes, |local, out| {
        let host = pair::find_host(local.store, name)?;
        let destination = host
            .tunnel
            .as_ref()
            .map(|t| t.destination.clone())
            .with_context(|| format!("{name} is not reached through a tunnel"))?;
        let mut shell = ssh::Ssh::new(&destination)?;
        pair::remove(&mut shell, local.store, &host, rotate_token, out)
    })
}

fn replace_key(only_continue: bool, json: bool) -> Result<()> {
    paired(json, |local, out| {
        let keygen = peer_keygen(&ssh_program()?, local);
        let run = pair::Run::now(only_continue);
        let shell_for = |dest: &str, until| Ok(ssh::Ssh::new(dest)?.until(until));
        pair::replace_key(local.store, run, shell_for, keygen, out)
    })
}

fn refresh_token(id: &str, json: bool) -> Result<()> {
    paired(json, |local, out| {
        let host = pair::find_host_by_id(local.store, id)?;
        pair::refresh_token(local.store, &host, ssh::Ssh::new, out)
    })
}

/// [`run_paired`] for a flow that restarts no daemon.
fn paired(
    json: bool,
    flow: impl FnOnce(&pair::Local<'_>, &mut Report<std::io::Stdout>) -> Result<()>,
) -> Result<()> {
    run_paired(json, Consent::Nobody, flow)
}

/// [`run_paired`] for a flow that can restart the daemon of the host, with its `--yes`.
fn asking(
    json: bool,
    yes: bool,
    flow: impl FnOnce(&pair::Local<'_>, &mut Report<std::io::Stdout>) -> Result<()>,
) -> Result<()> {
    run_paired(json, Consent::of(yes, json), flow)
}

/// Run a flow that signs in to a host, with this computer's identity and a
/// report in the mode asked for. In JSON mode a failure is also the last
/// line on stdout; the exit code stays non-zero.
fn run_paired(
    json: bool,
    consent: Consent,
    flow: impl FnOnce(&pair::Local<'_>, &mut Report<std::io::Stdout>) -> Result<()>,
) -> Result<()> {
    let store = auth::store_dir()?;
    let me = identity::load_from(&identity::daemon_toml_path()?)?;
    let build = ralphy_release::Build::parse(env!("RALPHY_VERSION"));
    let latest = if build.ahead { latest_release() } else { None };
    let local = pair::Local {
        store: &store,
        daemon_id: me.as_ref().map(|i| i.id.to_string()),
        name: me.as_ref().map(|i| i.name.clone()),
        port: crate::daemon::daemon_port(&store),
        build,
        target: crate::update::apply::host_target(),
        latest,
    };
    let stdout = std::io::stdout();
    let mut out = if json {
        Report::json(stdout)
    } else {
        Report::text(stdout)
    }
    .with_consent(consent);
    let result = flow(&local, &mut out);
    if let Err(e) = &result {
        if let Err(w) = out.failed(e) {
            eoutln!("could not print the failure as JSON: {w:#}");
        }
    }
    result
}

/// The newest published release tag, read from GitHub each time; the cache
/// answers only when the read fails. A cache inside its TTL can miss a release
/// published since, and that older release can speak another peer protocol.
/// `None` offline or when nothing was ever read.
fn latest_release() -> Option<String> {
    use ralphy_release::fetch::{self, RefreshOpts};
    let cache = ralphy_release::cache_file()?;
    fetch::refresh_if_stale(&RefreshOpts {
        force: true,
        ..RefreshOpts::new(&cache)
    });
    fetch::load(&cache)
        .into_iter()
        .filter(|r| !r.draft)
        .filter_map(|r| r.version().map(|v| (v, r.tag_name)))
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, tag)| tag)
}

/// The password on standard input, when the flow was asked to read one.
fn password(from_stdin: bool) -> Result<Option<Password>> {
    if !from_stdin {
        return Ok(None);
    }
    Password::read(std::io::stdin().lock()).map(Some)
}

fn ssh_program() -> Result<PathBuf> {
    ralphy_daemon::peer::tunnel::ssh_program().context("no ssh program found: install OpenSSH")
}

/// The peer key generator for a flow that signs in with the program `ssh`.
fn peer_keygen(ssh: &Path, local: &pair::Local<'_>) -> impl FnOnce(&NewKey<'_>) -> Result<()> {
    let comment = format!("ralphy-peer@{}", local.name.as_deref().unwrap_or("ralphy"));
    ralphy_daemon::peer::key::peer_keygen(ssh.to_path_buf(), comment)
}

/// Ask the local daemon to open the new tunnel now, and print what it says.
/// The daemon holds the tunnel, not this command, so it outlives this process.
fn nudge(port: u16, daemon_id: &str, out: &mut Report<impl Write>) -> Result<()> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(5)))
        .timeout_recv_response(Some(Duration::from_secs(40)))
        .timeout_recv_body(Some(Duration::from_secs(40)))
        .proxy(None)
        .http_status_as_error(false)
        .build()
        .into();
    let url = format!("http://127.0.0.1:{port}/api/fleet/nudge?daemon_id={daemon_id}");
    let asked = crate::daemon::bearer::ask(|bearer| bearer.on(agent.post(&url)).send_empty());
    let (mut resp, bearer) = match asked {
        Ok(asked) => asked,
        Err(ureq::Error::Io(_) | ureq::Error::ConnectionFailed) => {
            out.note(
                "The daemon on this computer is not running. The tunnel opens when it starts.",
            )?;
            return Ok(());
        }
        Err(e) => {
            out.note(&format!(
                "Could not ask the daemon on this computer to open the tunnel: {e}. \
                 The ADE opens it when it shows the host."
            ))?;
            return Ok(());
        }
    };
    let status = resp.status().as_u16();
    if let Some(e) = bearer.missed(status) {
        out.note(&format!(
            "Could not ask the daemon on this computer to open the tunnel: {e}. \
             The ADE opens it when it shows the host."
        ))?;
        return Ok(());
    }
    let body: serde_json::Value = match resp.body_mut().read_json() {
        Ok(body) => body,
        Err(e) => {
            out.note(&format!(
                "The daemon on this computer gave an answer that is not JSON ({status}): {e}."
            ))?;
            return Ok(());
        }
    };
    if status != 200 {
        let why = body["error"].as_str().unwrap_or("no reason given");
        out.note(&format!(
            "The daemon on this computer did not open the tunnel ({status}): {why}. \
             The ADE opens it when it shows the host."
        ))?;
        return Ok(());
    }
    let state = body["state"].as_str().unwrap_or("unknown");
    out.note(&format!("Tunnel: {state}"))?;
    if let Some(diagnosis) = body["diagnosis"].as_str().filter(|d| !d.is_empty()) {
        out.note(diagnosis)?;
    }
    nudge_verdict(&body).map_err(|message| anyhow::anyhow!(message))
}

/// The nudge answer says `ready: false` when the tunnel does not reach the
/// daemon. An older daemon sends no `ready`, and that is not a failure.
fn nudge_verdict(body: &serde_json::Value) -> std::result::Result<(), String> {
    if body["ready"].as_bool() != Some(false) {
        return Ok(());
    }
    let diagnosis = body["diagnosis"].as_str().unwrap_or("").trim();
    let diagnosis = diagnosis.trim_end_matches('.');
    if diagnosis.is_empty() {
        Err("the host was added, but the tunnel does not reach its daemon".to_owned())
    } else {
        Err(format!(
            "the host was added, but the tunnel does not reach its daemon: {diagnosis}"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::nudge_verdict;
    use serde_json::json;

    #[test]
    fn a_nudge_that_is_not_ready_fails_the_add_with_its_diagnosis() {
        let body =
            json!({"ready": false, "state": "down", "diagnosis": "Ubuntu refused the token."});
        let message = nudge_verdict(&body).expect_err("not ready must fail");
        assert!(
            message.ends_with("its daemon: Ubuntu refused the token"),
            "{message}"
        );
        assert!(!message.contains("--peer-store"), "{message}");
        assert!(!message.ends_with('.'), "{message}");
    }

    #[test]
    fn a_ready_nudge_passes() {
        assert!(nudge_verdict(&json!({"ready": true})).is_ok());
    }

    #[test]
    fn a_body_without_ready_passes() {
        assert!(nudge_verdict(&json!({"state": "up"})).is_ok());
    }
}
