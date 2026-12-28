//! The `run` command of a container, rebuilt from what may be shown of it. The bind
//! sources, the values of the variables and the arguments are marks.

use std::collections::BTreeSet;

use bollard::models::{ContainerConfig, HostConfig, ImageConfig};
use serde::Serialize;

use crate::shown::detail::ports;
use crate::shown::windows_ports::on_the_host;
use crate::shown::{first_program, ContainerDetail, Mount, Port, Protocol, RestartPolicy, MARK};
use crate::EngineKind;

/// The networks that a container gets when its command names none.
const DEFAULT_NETWORKS: [&str; 3] = ["bridge", "nat", "podman"];

/// What the detail does not say. Each part is already without its values.
#[derive(Debug, Default)]
pub(super) struct Given {
    /// The ports as they were asked for, not those that the engine chose.
    ports: Vec<Port>,
    /// `container:<id>`, for a container on the network of another one.
    joined: Option<String>,
    /// The names of the variables that the image does not set to the same value.
    variables: BTreeSet<String>,
    entrypoint: Option<String>,
    /// The words after the image.
    command: Vec<String>,
}

impl Given {
    /// What `config` and `host` set that `image` does not set already.
    pub(super) fn of(
        kind: EngineKind,
        config: &ContainerConfig,
        host: &HostConfig,
        image: Option<&ImageConfig>,
    ) -> Self {
        let none = ImageConfig::default();
        let image = image.unwrap_or(&none);
        let of_image: BTreeSet<&String> = image.env.iter().flatten().collect();
        let own = config.env.iter().flatten();
        let own = own.filter(|entry| !of_image.contains(entry));
        let entrypoint = list(config.entrypoint.as_ref());
        let is_new = entrypoint != list(image.entrypoint.as_ref());
        let changed = is_new.then_some(entrypoint);
        let joined = host.network_mode.clone();
        let labels = config.labels.clone().unwrap_or_default();
        Self {
            ports: on_the_host(kind, ports(None, host.port_bindings.clone()), &labels),
            joined: joined.filter(|mode| mode.starts_with("container:")),
            variables: own.map(|entry| name_of(entry)).collect(),
            command: command(config, image, changed),
            entrypoint: changed.map(|words| words.first().map_or("", |w| program(w)).to_owned()),
        }
    }
}

fn list(words: Option<&Vec<String>>) -> &[String] {
    words.map_or(&[], Vec::as_slice)
}

fn name_of(entry: &str) -> String {
    match entry.split_once('=') {
        Some((name, _)) => format!("{name}={MARK}"),
        None => entry.to_owned(),
    }
}

/// The words after the image: the program with a mark for its arguments, or only the
/// mark when the first word is an argument of the entrypoint too.
fn command(
    config: &ContainerConfig,
    image: &ImageConfig,
    entrypoint: Option<&[String]>,
) -> Vec<String> {
    let words = list(config.cmd.as_ref());
    let has_arguments = entrypoint.is_some_and(|entrypoint| entrypoint.len() > 1);
    let is_of_image = words == list(image.cmd.as_ref()) && entrypoint.is_none();
    let mark = || vec![MARK.to_owned()];
    match words {
        [] if has_arguments => mark(),
        [] => Vec::new(),
        _ if is_of_image => Vec::new(),
        _ if !list(config.entrypoint.as_ref()).is_empty() => mark(),
        [one] if program(one) == one => vec![one.clone()],
        [first, ..] => vec![program(first).to_owned(), MARK.to_owned()],
    }
}

fn program(text: &str) -> &str {
    first_program(text).map_or("", |(program, _)| program)
}

/// The command for a console of this host.
pub(super) fn run_command(kind: EngineKind, detail: &ContainerDetail, given: &Given) -> String {
    let mut words: Vec<String> = [kind.program(), "run", "-d"].map(str::to_owned).into();
    let mut add = |flag: &str, value: String| words.extend([flag.to_owned(), value]);
    if let Some(name) = &detail.name {
        add("--name", name.clone());
    }
    if let Some(policy) = restart(detail) {
        add("--restart", policy);
    }
    for port in given.ports.iter().filter_map(published) {
        add("-p", port);
    }
    for (flag, mount) in detail.mounts.iter().filter_map(mounted) {
        add(flag, mount);
    }
    for network in networks(detail, given) {
        add("--network", network);
    }
    for (flag, limit) in limits(detail) {
        add(flag, limit);
    }
    for variable in &given.variables {
        add("-e", variable.clone());
    }
    if let Some(program) = &given.entrypoint {
        add("--entrypoint", program.clone());
    }
    words.push(detail.image.clone().unwrap_or_else(|| MARK.to_owned()));
    words.extend(given.command.iter().cloned());
    let shell = RunShell::of_this_host();
    let words = words.iter().map(|word| shell.quoted(word));
    words.collect::<Vec<_>>().join(" ")
}

fn restart(detail: &ContainerDetail) -> Option<String> {
    let restart = detail.restart.as_ref()?;
    Some(match (restart.policy, restart.retries) {
        (RestartPolicy::No, _) => return None,
        (RestartPolicy::Always, _) => "always".to_owned(),
        (RestartPolicy::UnlessStopped, _) => "unless-stopped".to_owned(),
        (RestartPolicy::OnFailure, Some(most)) => format!("on-failure:{most}"),
        (RestartPolicy::OnFailure, None) => "on-failure".to_owned(),
    })
}

/// `None` for a port of the container that the host does not publish.
fn published(port: &Port) -> Option<String> {
    // A port with an address of the host and no number is one that the engine chooses.
    let public = port.public.or(port.ip.as_ref().map(|_| 0))?;
    let ip = port.ip.as_deref().map_or_else(String::new, |ip| {
        // An address of IPv6 has colons of its own.
        if ip.contains(':') {
            format!("[{ip}]:")
        } else {
            format!("{ip}:")
        }
    });
    let public = match (public, ip.is_empty()) {
        (0, true) => String::new(),
        (0, false) => ":".to_owned(),
        (public, _) => format!("{public}:"),
    };
    let protocol = match port.protocol {
        Some(Protocol::Tcp) | None => "",
        Some(Protocol::Udp) => "/udp",
        Some(Protocol::Sctp) => "/sctp",
    };
    Some(format!("{ip}{public}{}{protocol}", port.private))
}

/// The flag and the value of a mount: a volume by its name, and a mark for a folder
/// of the host.
fn mounted(mount: &Mount) -> Option<(&'static str, String)> {
    let destination = mount.destination.as_deref()?;
    if mount.kind.as_deref() == Some("tmpfs") {
        return Some(("--tmpfs", destination.to_owned()));
    }
    // The engine gives a volume with no name one of its own.
    let made_up = |name: &&str| name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit());
    let source = match (mount.kind.as_deref(), mount.name.as_deref()) {
        (Some("volume"), name) => name.filter(|name| !made_up(name)),
        _ => Some(MARK),
    };
    let source = source.map_or_else(String::new, |source| format!("{source}:"));
    let read_only = if mount.read_only { ":ro" } else { "" };
    Some(("-v", format!("{source}{destination}{read_only}")))
}

fn networks(detail: &ContainerDetail, given: &Given) -> Vec<String> {
    if let Some(joined) = &given.joined {
        return vec![joined.clone()];
    }
    let named = detail.networks.iter();
    let named = named.filter(|name| !DEFAULT_NETWORKS.contains(&name.as_str()));
    named.cloned().collect()
}

fn limits(detail: &ContainerDetail) -> impl Iterator<Item = (&'static str, String)> {
    let limits = &detail.limits;
    let all = [
        ("--cpus", limits.cpus.map(|cpus| cpus.to_string())),
        ("--memory", limits.memory.map(memory)),
        ("--pids-limit", limits.pids.map(|pids| pids.to_string())),
    ];
    all.into_iter()
        .filter_map(|(flag, limit)| Some((flag, limit?)))
}

fn memory(bytes: u64) -> String {
    let units = [(1 << 30, "g"), (1 << 20, "m"), (1 << 10, "k")];
    let whole = units.iter().find(|(unit, _)| bytes.is_multiple_of(*unit));
    whole.map_or_else(
        || bytes.to_string(),
        |(unit, name)| format!("{}{name}", bytes / unit),
    )
}

/// Whose quotes the command has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RunShell {
    Posix,
    PowerShell,
}

impl RunShell {
    pub(super) fn of_this_host() -> Self {
        if cfg!(windows) {
            Self::PowerShell
        } else {
            Self::Posix
        }
    }

    /// `word` as one word of a command line, where nothing in it is run.
    fn quoted(self, word: &str) -> String {
        let is_plain = |c: char| {
            let known = c.is_ascii_alphanumeric() || "-_./:=".contains(c);
            known || MARK.contains(c)
        };
        if !word.is_empty() && word.chars().all(is_plain) {
            return word.to_owned();
        }
        let inside = match self {
            Self::Posix => word.replace('\'', r"'\''"),
            Self::PowerShell => word.chars().fold(String::new(), doubled),
        };
        format!("'{inside}'")
    }
}

/// `PowerShell` takes a typographic quote as a quote too, and two of them as one.
fn doubled(mut text: String, c: char) -> String {
    text.push(c);
    if matches!(c, '\'' | '\u{2018}'..='\u{201b}') {
        text.push(c);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_of_the_run_command_is_quoted_for_the_shell_of_the_host() {
        let rows = [
            ("shop-db-1", "shop-db-1", "shop-db-1"),
            ("A=•••", "A=•••", "A=•••"),
            ("", "''", "''"),
            ("a b", "'a b'", "'a b'"),
            ("$(x);`y`", "'$(x);`y`'", "'$(x);`y`'"),
            ("it's", r"'it'\''s'", "'it''s'"),
            ("a\u{2019}b", "'a\u{2019}b'", "'a\u{2019}\u{2019}b'"),
            ("[::1]:80:80", "'[::1]:80:80'", "'[::1]:80:80'"),
        ];
        for (word, posix, powershell) in rows {
            assert_eq!(RunShell::Posix.quoted(word), posix, "{word}");
            assert_eq!(RunShell::PowerShell.quoted(word), powershell, "{word}");
        }
    }
}
