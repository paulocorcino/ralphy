//! Where the engines of this machine are, from the operator's Docker settings
//! and the addresses that each engine uses when nobody changed it (ADR-0105 D5).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::{Place, TunnelCommand, TunnelMarker, WslContainers};

/// The facts of the account that name an address.
#[derive(Debug, Default)]
struct Account {
    docker_host: Option<String>,
    /// The Docker context that the environment names.
    docker_context: Option<String>,
    /// The folder of the Docker settings.
    docker_folder: Option<PathBuf>,
    home: Option<PathBuf>,
    runtime_folder: Option<PathBuf>,
    podman_installed: bool,
}

/// Reads the environment, the Docker settings and the `PATH`: it can block.
pub(crate) fn places_of_this_machine() -> Vec<Place> {
    let home = ralphy_proc_util::home_dir();
    let account = Account {
        docker_host: text("DOCKER_HOST"),
        docker_context: text("DOCKER_CONTEXT"),
        docker_folder: filled("DOCKER_CONFIG")
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|home| home.join(".docker"))),
        runtime_folder: filled("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .or_else(|| home.as_deref().and_then(runtime_folder_of)),
        home,
        podman_installed: ralphy_proc_util::locate_program("podman").is_some(),
    };
    let usual = if cfg!(windows) {
        usual_pipes(&account)
    } else {
        usual_sockets(&account)
    };
    named_places(&account).into_iter().chain(usual).collect()
}

/// The `wslc` of this machine, which only Windows has. It reads the `PATH`.
pub(crate) fn wsl_containers(marker: TunnelMarker) -> Option<WslContainers> {
    if !cfg!(windows) {
        return None;
    }
    let program = ralphy_proc_util::locate_program("wslc")?;
    let command = TunnelCommand::new(program, Vec::<OsString>::new());
    Some(WslContainers::new(command, marker))
}

fn filled(variable: &str) -> Option<OsString> {
    std::env::var_os(variable).filter(|value| !value.is_empty())
}

fn text(variable: &str) -> Option<String> {
    filled(variable)?.into_string().ok()
}

/// The folder systemd makes for the owner of `home`, for a daemon that started
/// with no `XDG_RUNTIME_DIR`.
#[cfg(unix)]
fn runtime_folder_of(home: &Path) -> Option<PathBuf> {
    use std::os::unix::fs::MetadataExt;
    let owner = std::fs::metadata(home).ok()?.uid();
    Some(PathBuf::from(format!("/run/user/{owner}")))
}

#[cfg(not(unix))]
fn runtime_folder_of(_home: &Path) -> Option<PathBuf> {
    None
}

/// The address of `DOCKER_HOST` and the one of the current Docker context.
fn named_places(account: &Account) -> Vec<Place> {
    let context = account.docker_folder.as_deref().and_then(|folder| {
        let current = account.docker_context.clone();
        let name = current.or_else(|| current_context(folder))?;
        address_of_context(folder, &name)
    });
    let named = [account.docker_host.clone(), context];
    named
        .iter()
        .flatten()
        .map(|address| Place::named(address))
        .collect()
}

fn usual_pipes(account: &Account) -> Vec<Place> {
    let docker = [
        "npipe:////./pipe/docker_engine",
        "npipe:////./pipe/dockerDesktopLinuxEngine",
        "npipe:////./pipe/dockerDesktopWindowsEngine",
    ];
    let podman = Place::usual("npipe:////./pipe/podman-machine-default")
        .with_program(account.podman_installed);
    let docker = docker.into_iter().map(Place::usual);
    docker.chain([podman]).collect()
}

fn usual_sockets(account: &Account) -> Vec<Place> {
    let under = |folder: &Option<PathBuf>, socket: &str| {
        let folder = folder.as_ref()?;
        Some(format!("unix://{}/{socket}", folder.display()))
    };
    let docker = [
        Some("unix:///var/run/docker.sock".to_owned()),
        under(&account.runtime_folder, "docker.sock"),
        under(&account.home, ".docker/run/docker.sock"),
        under(&account.home, ".docker/desktop/docker.sock"),
    ];
    let podman = [
        under(&account.runtime_folder, "podman/podman.sock"),
        Some("unix:///run/podman/podman.sock".to_owned()),
    ];
    let docker = docker.iter().flatten().map(|at| Place::usual(at));
    let podman = podman.iter().flatten().map(|at| Place::usual(at));
    docker
        .chain(podman.map(|place| place.with_program(account.podman_installed)))
        .collect()
}

#[derive(Deserialize)]
struct DockerSettings {
    #[serde(rename = "currentContext")]
    current_context: Option<String>,
}

#[derive(Deserialize)]
struct ContextFile {
    #[serde(rename = "Endpoints")]
    endpoints: ContextEndpoints,
}

#[derive(Deserialize)]
struct ContextEndpoints {
    docker: Option<ContextEndpoint>,
}

#[derive(Deserialize)]
struct ContextEndpoint {
    #[serde(rename = "Host")]
    host: Option<String>,
}

fn current_context(folder: &Path) -> Option<String> {
    let settings: DockerSettings = read(&folder.join("config.json"))?;
    settings.current_context
}

/// The address of the context `name`. The context `default` has no file: it is
/// the usual address.
fn address_of_context(folder: &Path, name: &str) -> Option<String> {
    let hash = format!("{:x}", Sha256::digest(name));
    let file: ContextFile = read(&folder.join("contexts/meta").join(hash).join("meta.json"))?;
    file.endpoints.docker?.host.filter(|host| !host.is_empty())
}

/// The settings in `file`, or `None` with a log line when it is there and cannot
/// be read. The line holds no text of the file, which can have a login.
fn read<T: DeserializeOwned>(file: &Path) -> Option<T> {
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        Err(error) => {
            log::warn!("{} could not be read: {error}", file.display());
            return None;
        }
    };
    let settings = serde_json::from_str(&text).ok();
    if settings.is_none() {
        log::warn!("{} is not a Docker settings file", file.display());
    }
    settings
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addresses(places: &[Place]) -> Vec<&str> {
        places.iter().map(Place::address).collect()
    }

    /// A Docker folder whose current context is `remote`.
    fn docker_folder() -> tempfile::TempDir {
        let folder = tempfile::tempdir().expect("this test needs a temp dir");
        // The SHA-256 of "remote", as the Docker CLI names the folder.
        let hash = "b71199ebd070b36beab7317920c2c2f1d777df8d05e5527d8458fda57cb17a7a";
        let context = folder.path().join("contexts/meta").join(hash);
        std::fs::create_dir_all(&context).expect("this test needs the folder");
        let file = r#"{"Name":"remote","Endpoints":{"docker":{"Host":"ssh://me@far"}}}"#;
        std::fs::write(context.join("meta.json"), file).expect("this test needs the file");
        let settings = r#"{"auths":{},"currentContext":"remote"}"#;
        std::fs::write(folder.path().join("config.json"), settings)
            .expect("this test needs the file");
        folder
    }

    #[test]
    fn the_docker_settings_name_the_host_and_the_current_context() {
        let folder = docker_folder();
        let mut account = Account {
            docker_host: Some("tcp://10.0.0.7:2375".to_owned()),
            docker_folder: Some(folder.path().to_path_buf()),
            ..Account::default()
        };
        let places = named_places(&account);
        assert_eq!(addresses(&places), ["tcp://10.0.0.7:2375", "ssh://far"]);

        // The environment wins over the file, and `default` has no address.
        account.docker_context = Some("default".to_owned());
        let places = named_places(&account);
        assert_eq!(addresses(&places), ["tcp://10.0.0.7:2375"]);
    }

    #[test]
    fn the_usual_addresses_are_those_of_docker_and_podman() {
        let account = Account {
            home: Some("/home/me".into()),
            runtime_folder: Some("/run/user/7".into()),
            ..Account::default()
        };
        assert_eq!(
            addresses(&usual_sockets(&account)),
            [
                "unix:///var/run/docker.sock",
                "unix:///run/user/7/docker.sock",
                "unix:///home/me/.docker/run/docker.sock",
                "unix:///home/me/.docker/desktop/docker.sock",
                "unix:///run/user/7/podman/podman.sock",
                "unix:///run/podman/podman.sock",
            ]
        );
        assert_eq!(
            addresses(&usual_pipes(&account)),
            [
                "npipe:////./pipe/docker_engine",
                "npipe:////./pipe/dockerDesktopLinuxEngine",
                "npipe:////./pipe/dockerDesktopWindowsEngine",
                "npipe:////./pipe/podman-machine-default",
            ]
        );
    }
}
