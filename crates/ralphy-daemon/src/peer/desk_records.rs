//! The records of this daemon's desk, told to each peer (`POST
//! /api/peer/desk-records`): a peer keeps the inactive consoles that this daemon
//! opened there, and removes those the desk does not have (ADR-0083 amendment
//! 2026-12-28 (2)). It also hears which of them are Always on (amendment
//! 2026-12-30).
//!
//! Every [`EVERY`], so a peer that was off when a console was closed hears of it
//! later, and soon after a console leaves the desk or its Always on changes. A
//! desk that cannot be read is not told: the peer would remove every console.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::Duration;

use futures_util::future::join_all;
use tokio::sync::broadcast::{self, error::RecvError};
use tokio::sync::watch;

use super::{client, read_peer_store, PeerDescriptor};
use crate::routes::{blocking_read, Push};

pub(crate) const EVERY: Duration = Duration::from_secs(60);

const PATH: &str = "/api/peer/desk-records";

/// The body of [`PATH`].
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct DeskRecords {
    /// The daemon that has the desk.
    pub(crate) daemon_id: String,
    #[serde(flatten)]
    pub(crate) told: Told,
}

/// What a peer hears of the desk.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Told {
    pub(crate) records: BTreeSet<String>,
    /// The ones of `records` that are Always on. An older daemon does not say.
    #[serde(default)]
    pub(crate) always_on: Option<BTreeSet<String>>,
}

impl Told {
    fn of(desk: crate::desk::DeskStore) -> Self {
        let on = desk.windows.iter().filter(|w| w.always_on);
        Self {
            always_on: Some(on.map(|w| w.id.clone()).collect()),
            records: desk.windows.into_iter().map(|w| w.id).collect(),
        }
    }

    /// Whether a peer that heard this must hear `now` at once.
    fn is_outdated_by(&self, now: &Self) -> bool {
        self.always_on != now.always_on || !self.records.is_subset(&now.records)
    }
}

pub(crate) struct Teller {
    pub(crate) desk_path: PathBuf,
    pub(crate) peers_dir: PathBuf,
    pub(crate) daemon_id: String,
}

impl Teller {
    async fn read(&self) -> Option<Told> {
        let path = self.desk_path.clone();
        match blocking_read(move || crate::desk::load_from(&path)).await? {
            Ok(desk) => Some(Told::of(desk)),
            Err(error) => {
                let error = format!("{error:#}");
                tracing::debug!(error, "the peers were not told: desk unreadable");
                None
            }
        }
    }

    async fn tell(&self, now: &Told) {
        let (peers, _) = read_peer_store(self.peers_dir.clone()).await;
        let body = serde_json::json!(DeskRecords {
            daemon_id: self.daemon_id.clone(),
            told: now.clone(),
        });
        join_all(peers.iter().map(|peer| tell_one(peer, &body))).await;
    }

    /// Tell the peers on a `round`, or when `told` is outdated.
    async fn tell_after(&self, round: bool, told: &mut Told) {
        let Some(now) = self.read().await else {
            return;
        };
        if round || told.is_outdated_by(&now) {
            self.tell(&now).await;
        }
        *told = now;
    }

    /// Tell the peers until the daemon stops. The first round runs at once.
    pub(crate) async fn run(
        self,
        mut pushes: broadcast::Receiver<Push>,
        mut shutdown: watch::Receiver<bool>,
    ) {
        let mut every = tokio::time::interval(EVERY);
        every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut told = Told::default();
        loop {
            let round = tokio::select! {
                _ = shutdown.changed() => break,
                _ = every.tick() => true,
                open = desk_changed(&mut pushes) => if open { false } else { break },
            };
            self.tell_after(round, &mut told).await;
        }
    }
}

/// Wait for a change of the desk, or for pushes that were lost. False when the
/// daemon has no push bus any more.
async fn desk_changed(pushes: &mut broadcast::Receiver<Push>) -> bool {
    loop {
        match pushes.recv().await {
            Ok(Push::Desk { .. }) | Err(RecvError::Lagged(_)) => return true,
            Ok(_) => {}
            Err(RecvError::Closed) => return false,
        }
    }
}

/// An older peer answers 404, and a peer that is off does not answer: neither is
/// a fault of this daemon.
async fn tell_one(peer: &PeerDescriptor, body: &serde_json::Value) {
    let why = match client::post_json(peer, PATH, body).await {
        Ok((200, _)) => return,
        Ok((status, _)) => format!("HTTP {status}"),
        Err(error) => format!("{error:#}"),
    };
    tracing::debug!(daemon_id = %peer.daemon_id, %why, "the peer did not take the desk records");
}
