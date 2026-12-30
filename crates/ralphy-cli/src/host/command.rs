//! The subcommands of `ralphy host`.

use std::path::PathBuf;

use clap::{Subcommand, ValueEnum};

/// The parts of `ralphy host update`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum UpdateStep {
    /// Send the new version, and print what the operator must agree to.
    Prepare,
    /// Change the version, after they agreed.
    Finish,
    /// Remove what `prepare` sent, when they did not agree.
    Discard,
    /// Print how a `finish` ended whose output was lost.
    Outcome,
}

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
    /// Update a host to the version of this computer. The new version is sent, checked there,
    /// and started. When it does not work, the old one comes back.
    Update {
        /// An alias from your SSH config, or `user@host`.
        destination: String,
        /// Sign in with this key file only, instead of your SSH config's key
        /// or agent.
        #[arg(long)]
        identity: Option<PathBuf>,
        /// Do not ask before the change. The question is about the consoles that close, work that
        /// did not end, a person who uses the ADE there, and versions that cannot be compared.
        #[arg(long)]
        yes: bool,
        /// Do one part of the update only. The update job of the daemon runs them.
        #[arg(long, hide = true, requires = "json")]
        step: Option<UpdateStep>,
        /// With `--step finish`: the facts of the question that the operator agreed to, as
        /// `--step prepare` printed them.
        #[arg(long, hide = true, value_name = "JSON", requires = "step")]
        agreed: Option<String>,
        /// With `--step outcome`: the version that the host was given.
        #[arg(long, hide = true, value_name = "VERSION", requires = "step")]
        sent: Option<String>,
        /// Print progress as one JSON object per line.
        #[arg(long, hide = true)]
        json: bool,
    },
    /// Remove a host: delete this computer's key line on the host and forget it
    /// here. The host's daemon, repos and runs are not changed, unless you also
    /// uninstall Ralphy there.
    Remove {
        /// The host's name, as the ADE shows it.
        name: String,
        /// Also change the host's access token. Every other computer connected
        /// to the host is disconnected.
        #[arg(long)]
        rotate_token: bool,
        /// Also uninstall Ralphy from the host. Its consoles and runs end. Its
        /// projects, its conversations and its `~/.ralphy` folder stay. When this
        /// fails, the host is not removed.
        #[arg(long, conflicts_with = "rotate_token")]
        uninstall: bool,
        /// Do not ask before the consoles open on the host close.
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
