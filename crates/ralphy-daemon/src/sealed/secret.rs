//! The closed list of sealed secrets (ADR-0109 D2): each one owns its kind and its path.

use std::fmt;
use std::path::{Path, PathBuf};

use crate::peer::key::{is_generation, KEY_FILE};

/// A secret of the daemon's store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Secret {
    /// The access token of the daemon.
    DaemonToken,
    /// The seed of the authenticator codes.
    TotpSeed,
    /// The seed of an enrolment that the operator did not confirm yet.
    PendingTotpSeed,
    /// The key that signs the device cookies.
    DeviceKey,
    /// The hash of the login password.
    PasswordHash,
    /// The identity of an open vault; `id` is the name of its files in the key store.
    VaultIdentity { id: String },
    /// The vault identity that a conflict set aside. It has the kind and the id of
    /// [`Secret::VaultIdentity`], so a rename moves one to the other.
    OldVaultIdentity { id: String },
    /// The relay grants that this daemon received from its peers.
    PeerGrants,
    /// The token of the Telegram bot.
    TelegramToken,
    /// The token of the events service of each repo, as one JSON map by repo.
    EventsTokens,
    /// The refresh token of the Google Drive account of the cloud storage.
    DriveToken,
    /// The access token of a peer with a tunnel; `id` is the name of its descriptor.
    PeerToken { id: String },
    /// The passphrase of one generation of the peer key, which only Ralphy knows.
    PeerKeyPassphrase { generation: String },
}

/// The secrets that a store has once. A new variant of [`Secret`] joins this list, or gets its
/// own listing as [`peer_tokens`] has: the first sealing seals no other.
pub(super) const ONE_PER_STORE: [Secret; 9] = [
    Secret::DaemonToken,
    Secret::TotpSeed,
    Secret::PendingTotpSeed,
    Secret::DeviceKey,
    Secret::PasswordHash,
    Secret::PeerGrants,
    Secret::TelegramToken,
    Secret::EventsTokens,
    Secret::DriveToken,
];

/// The listing of each kind with an id. A secret that is not here is lost by a move of the store
/// key.
const LISTINGS: [Listing; 3] = [vault_identities, peer_tokens, peer_key_passphrases];

type Listing = fn(&Path) -> Result<Vec<Secret>, String>;

/// Each secret that `store` can hold, listing by listing: the fixed ones come first.
fn listings(store: &Path) -> impl Iterator<Item = Result<Vec<Secret>, String>> + '_ {
    let listed = LISTINGS.iter().map(move |listing| listing(store));
    std::iter::once(Ok(ONE_PER_STORE.to_vec())).chain(listed)
}

/// Each secret that `store` can hold. A folder that cannot be listed is an error.
pub(super) fn every_in(store: &Path) -> Result<Vec<Secret>, String> {
    let listed: Result<Vec<_>, String> = listings(store).collect();
    Ok(listed?.concat())
}

/// [`every_in`], with no secret of a folder that cannot be listed.
pub(super) fn every_listed_in(store: &Path) -> Vec<Secret> {
    listings(store).flatten().flatten().collect()
}

/// The identity of each vault that `store` keeps, with those that a conflict set aside.
pub(super) fn vault_identities(store: &Path) -> Result<Vec<Secret>, String> {
    listed(&store.join("vaults"), vault_identity_named)
}

/// The token of each peer that `store` keeps in its own file.
pub(super) fn peer_tokens(store: &Path) -> Result<Vec<Secret>, String> {
    listed(&store.join("peers"), peer_token_named)
}

/// The passphrase of each generation of the peer key that `store` keeps.
pub(crate) fn peer_key_passphrases(store: &Path) -> Result<Vec<Secret>, String> {
    listed(&store.join("ssh"), peer_key_passphrase_named)
}

/// The secret of each file of `folder` that `named` knows.
fn listed(folder: &Path, named: fn(&str) -> Option<Secret>) -> Result<Vec<Secret>, String> {
    let failed = |e: std::io::Error| format!("listing {}: {e}", folder.display());
    let Some(listing) = super::list_if_present(folder).map_err(|e| format!("{e:#}"))? else {
        return Ok(Vec::new());
    };
    let mut found = Vec::new();
    for item in listing {
        let name = item.map_err(failed)?.file_name();
        found.extend(name.to_str().and_then(named));
    }
    Ok(found)
}

/// The vault identity whose file in the key store is `name`, as [`Secret::path_in`] writes it.
fn vault_identity_named(name: &str) -> Option<Secret> {
    let id = name.strip_suffix(".identity")?;
    Some(match id.strip_suffix(".old") {
        Some(id) => Secret::OldVaultIdentity { id: id.to_owned() },
        None => Secret::VaultIdentity { id: id.to_owned() },
    })
}

/// The peer token whose file is `name`, as [`Secret::path_in`] writes it.
fn peer_token_named(name: &str) -> Option<Secret> {
    let id = name.strip_suffix(".token")?.to_owned();
    Some(Secret::PeerToken { id })
}

/// The passphrase whose file is `name`, as [`Secret::path_in`] writes it.
fn peer_key_passphrase_named(name: &str) -> Option<Secret> {
    let generation = name
        .strip_prefix(KEY_FILE)?
        .strip_prefix('.')?
        .strip_suffix(".passphrase")?
        .to_owned();
    Some(Secret::PeerKeyPassphrase { generation })
}

/// Whether `path` is a descriptor that Ralphy wrote in `store`: an older version kept the token
/// of the peer there. The id of a daemon is a ULID.
pub(super) fn is_a_peer_descriptor(store: &Path, path: &Path) -> bool {
    path.parent() == Some(&store.join("peers"))
        && path.extension().is_some_and(|kind| kind == "toml")
        && path
            .file_stem()
            .and_then(|id| id.to_str())
            .is_some_and(is_daemon_id)
}

fn is_daemon_id(id: &str) -> bool {
    id.parse::<ulid::Ulid>().is_ok()
}

/// Whether `path` is the file of a secret of `store`, as this version names it. The id of a
/// vault is 32 hex digits.
pub(super) fn is_a_file_of(store: &Path, path: &Path) -> bool {
    let is_vault_id = |id: &str| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit());
    let name = path.file_name().and_then(|name| name.to_str());
    ONE_PER_STORE.iter().any(|one| one.path_in(store) == path)
        || name
            .and_then(vault_identity_named)
            .is_some_and(|kept| is_vault_id(kept.id()) && kept.path_in(store) == path)
        || name
            .and_then(peer_token_named)
            .is_some_and(|kept| is_daemon_id(kept.id()) && kept.path_in(store) == path)
        || name
            .and_then(peer_key_passphrase_named)
            .is_some_and(|kept| is_generation(kept.id()) && kept.path_in(store) == path)
}

impl Secret {
    /// The word that names this kind in a sealed file and in the record of the first sealing.
    /// Both are on disk: a word never changes.
    pub(super) fn kind(&self) -> &'static str {
        match self {
            Secret::DaemonToken => "daemon-token",
            Secret::TotpSeed => "totp-seed",
            Secret::PendingTotpSeed => "totp-pending-seed",
            Secret::DeviceKey => "device-key",
            Secret::PasswordHash => "password-hash",
            Secret::VaultIdentity { .. } | Secret::OldVaultIdentity { .. } => "vault-identity",
            Secret::PeerGrants => "peer-grants",
            Secret::TelegramToken => "telegram-token",
            Secret::EventsTokens => "events-tokens",
            Secret::DriveToken => "drive-token",
            Secret::PeerToken { .. } => "peer-token",
            Secret::PeerKeyPassphrase { .. } => "peer-key-passphrase",
        }
    }

    /// The id that tells two secrets of one kind apart; empty for a kind with one secret.
    pub(super) fn id(&self) -> &str {
        match self {
            Secret::VaultIdentity { id }
            | Secret::OldVaultIdentity { id }
            | Secret::PeerToken { id } => id,
            Secret::PeerKeyPassphrase { generation } => generation,
            Secret::DaemonToken
            | Secret::TotpSeed
            | Secret::PendingTotpSeed
            | Secret::DeviceKey
            | Secret::PasswordHash
            | Secret::PeerGrants
            | Secret::TelegramToken
            | Secret::EventsTokens
            | Secret::DriveToken => "",
        }
    }

    /// The store that holds the file of this secret at `path`: as many folders up as
    /// [`path_in`](Self::path_in) goes down.
    pub(super) fn store_of<'a>(&self, path: &'a Path) -> &'a Path {
        let depth = self.path_in(Path::new("")).components().count();
        path.ancestors().nth(depth).unwrap_or(Path::new(""))
    }

    /// The one thing the operator does to replace this secret, as a sentence. It names the file
    /// by its place in the store.
    pub(super) fn replacement(&self) -> String {
        let file = self
            .path_in(Path::new(""))
            .to_string_lossy()
            .replace('\\', "/");
        match self {
            Secret::DaemonToken | Secret::DeviceKey | Secret::OldVaultIdentity { .. } => format!(
                "Stop the daemon, delete the file {file} in the Ralphy store, and start it again"
            ),
            // With the login on and no seed, only `ralphy daemon setup` arms a new one: the
            // daemon does not start, and a running one would open the login at its next change.
            Secret::TotpSeed => format!(
                "Stop the daemon, delete the file {file} in the Ralphy store, run `ralphy daemon \
                 setup` to set up the authenticator again, and start the daemon"
            ),
            Secret::PendingTotpSeed => format!(
                "Delete the file {file} in the Ralphy store, then enroll the authenticator again \
                 in the security dialog"
            ),
            Secret::PasswordHash => format!(
                "Stop the daemon, delete the file {file} in the Ralphy store, start it again, \
                 then set a new password in the security dialog"
            ),
            Secret::VaultIdentity { .. } => format!(
                "Delete the file {file} in the Ralphy store, then open the vault with its password"
            ),
            Secret::PeerGrants => {
                format!("Delete the file {file} in the Ralphy store, then add each peer again")
            }
            Secret::TelegramToken
            | Secret::EventsTokens
            | Secret::DriveToken
            | Secret::PeerToken { .. }
            | Secret::PeerKeyPassphrase { .. } => {
                format!(
                    "Delete the file {file} in the Ralphy store, then {}",
                    self.again()
                )
            }
        }
    }

    /// How the operator gives this secret again, once its old value is gone.
    pub(super) fn again(&self) -> &'static str {
        match self {
            Secret::TelegramToken => "run `ralphy telegram setup --token <token>`",
            // Only a start of the daemon opens these tokens again.
            Secret::EventsTokens => {
                "run `ralphy config set events.token <token>` in each repo, and start the daemon \
                 again"
            }
            // The lost token still works at Google. Removing Ralphy there ends each of its
            // tokens, so it comes before the new connection.
            Secret::DriveToken => {
                "remove Ralphy in the settings of your Google account and connect Google Drive \
                 again in the Ralphy settings"
            }
            Secret::PeerToken { .. } => "add the host again with `ralphy host add <user@host>`",
            // The next `host add` makes a new key, and no host has its line yet.
            Secret::PeerKeyPassphrase { .. } => {
                "add each host that uses the key of Ralphy again with \
                 `ralphy host add <user@host>`, and start the daemon again"
            }
            Secret::DaemonToken
            | Secret::TotpSeed
            | Secret::PendingTotpSeed
            | Secret::DeviceKey
            | Secret::PasswordHash
            | Secret::VaultIdentity { .. }
            | Secret::OldVaultIdentity { .. }
            | Secret::PeerGrants => "set it again",
        }
    }

    /// The file of this secret in `store`.
    pub fn path_in(&self, store: &Path) -> PathBuf {
        match self {
            Secret::DaemonToken => store.join("daemon-token"),
            Secret::TotpSeed => store.join("daemon-totp"),
            Secret::PendingTotpSeed => store.join("daemon-totp.pending"),
            Secret::DeviceKey => store.join("daemon-device-key"),
            Secret::PasswordHash => store.join("daemon-password"),
            Secret::VaultIdentity { id } => store.join("vaults").join(format!("{id}.identity")),
            Secret::OldVaultIdentity { id } => {
                store.join("vaults").join(format!("{id}.old.identity"))
            }
            Secret::PeerGrants => store.join("vaults").join("peers.grants.json"),
            Secret::TelegramToken => store.join("telegram.token"),
            Secret::EventsTokens => store.join("events.tokens"),
            Secret::DriveToken => store.join("cloud-storage").join("google-drive.json"),
            Secret::PeerToken { id } => store.join("peers").join(format!("{id}.token")),
            Secret::PeerKeyPassphrase { generation } => store
                .join("ssh")
                .join(format!("{KEY_FILE}.{generation}.passphrase")),
        }
    }
}

/// The name that an error message shows.
impl fmt::Display for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Secret::DaemonToken => "daemon token",
            Secret::TotpSeed => "authenticator seed",
            Secret::PendingTotpSeed => "authenticator seed that waits for its first code",
            Secret::DeviceKey => "device key",
            Secret::PasswordHash => "login password",
            Secret::VaultIdentity { .. } => "identity of an open vault",
            Secret::OldVaultIdentity { .. } => "vault identity set aside by a conflict",
            Secret::PeerGrants => "vault grants from other daemons",
            Secret::TelegramToken => "Telegram bot token",
            Secret::EventsTokens => "list of events tokens",
            Secret::DriveToken => "Google Drive token",
            Secret::PeerToken { .. } => "access token of a peer",
            Secret::PeerKeyPassphrase { .. } => "passphrase of the peer key",
        })
    }
}
