//! The access token of a peer with a tunnel: it is a sealed secret beside its descriptor
//! (ADR-0109 D2). A descriptor with no tunnel keeps its token: a daemon in WSL wrote both.

use std::path::Path;

use anyhow::{anyhow, bail, Context, Result};
use zeroize::Zeroizing;

use super::PeerDescriptor;
use crate::sealed::{self, Secret, Taken, TokenInSettings};

/// Where the token of the descriptor `<id>.toml` is, and where an older version kept it.
pub(super) fn place(id: &str) -> TokenInSettings {
    TokenInSettings {
        secret: Secret::PeerToken { id: id.to_owned() },
        file: format!("peers/{id}.toml").into(),
        take,
    }
}

/// The place of the token of each descriptor of `store`.
pub(crate) fn places_in(store: &Path) -> Result<Vec<TokenInSettings>> {
    let folder = store.join("peers");
    let Some(listing) = sealed::list_if_present(&folder)? else {
        return Ok(Vec::new());
    };
    let mut places = Vec::new();
    for item in listing {
        let item = item.with_context(|| format!("listing {}", folder.display()))?;
        let name = item.file_name();
        places.extend(
            name.to_str()
                .and_then(|n| n.strip_suffix(".toml"))
                .map(place),
        );
    }
    Ok(places)
}

/// Puts `token` in the place of the one of `known`, a peer of `store` with a tunnel. Nothing
/// else of its descriptor changes. `false`, and nothing is written, when the store does not
/// have `known` any more as it was read.
pub fn replace(store: &Path, known: &PeerDescriptor, token: &str) -> Result<bool> {
    let place = place(&known.daemon_id);
    let path = store.join(place.file.as_ref());
    let replaced = place.replace(&path, token.as_bytes(), |descriptor, token| {
        toml::from_str::<PeerDescriptor>(descriptor).is_ok_and(|mut now| {
            if let Some(tunnel) = now.tunnel.as_mut() {
                tunnel.mark_peer_key(store);
            }
            token.clone_into(&mut now.token);
            now == *known
        })
    });
    Ok(replaced?)
}

/// Cuts the token out of the text of a descriptor with a tunnel. Every other field stays, also
/// one that a newer version wrote.
fn take(descriptor: &str) -> Result<Option<Taken>> {
    let mut table: toml::Table = descriptor.parse().map_err(|e| not_valid(descriptor, &e))?;
    if !table.contains_key("tunnel") {
        return Ok(None);
    }
    let value = match table.remove("token") {
        None => return Ok(None),
        Some(toml::Value::String(token)) => Zeroizing::new(token.into_bytes()),
        Some(_) => bail!("its token is not a text"),
    };
    if value.is_empty() {
        return Ok(None);
    }
    let settings = toml::to_string_pretty(&table).context("serializing the peer descriptor")?;
    Ok(Some(Taken { value, settings }))
}

/// It names only a line: the text of that line could be the token.
fn not_valid(text: &str, error: &toml::de::Error) -> anyhow::Error {
    match error.span().and_then(|span| text.get(..span.start)) {
        Some(before) => anyhow!("line {} is not valid", before.matches('\n').count() + 1),
        None => anyhow!("it is not valid"),
    }
}
