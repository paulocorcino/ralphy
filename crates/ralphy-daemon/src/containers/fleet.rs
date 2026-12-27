//! What a page hears of the engines of this machine and of its peers (ADR-0105
//! D13). Each peer is held on the shared subscription while the page shows them.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::Value;
use tokio::sync::watch;
use tokio::time::Instant;

use super::{Containers, EngineId, News, Subscription};
use crate::peer::subscription::{Heard, PeerState, PeersWatch, SharedKind};

mod again;

pub(super) use again::PeerReads;
use again::{due_at, Again, Failed};

/// What one page follows.
pub(crate) struct PageFeed {
    own: Subscription,
    peers: Option<PeersFeed>,
}

/// News for a page.
#[derive(Debug)]
pub(crate) enum Told {
    Own(Vec<News>),
    /// By the ID of the peer.
    Peers(Vec<(String, PeerNews)>),
}

#[derive(Debug, PartialEq)]
pub(crate) enum PeerNews {
    /// The lists of this engine may have changed; `None` is any of the peer's.
    Changed(EngineId),
    /// The payload of the peer's load frame.
    Load(Value),
}

impl Containers {
    /// Follows this machine only when `own`, else every daemon of the local fleet.
    pub(crate) fn feed(self: &Arc<Self>, own: bool) -> PageFeed {
        let peers = self.peers.as_ref().filter(|_| !own);
        PageFeed {
            own: self.subscribe(),
            peers: peers.map(|peers| PeersFeed {
                watch: peers.watch(SharedKind::Containers, Value::Null),
                known: BTreeMap::new(),
                failed: self.peer_reads.follow(),
                reread: false,
            }),
        }
    }
}

impl PageFeed {
    /// Waits for news. Safe to drop before it ends.
    pub(crate) async fn news(&mut self) -> Told {
        let Some(peers) = &mut self.peers else {
            return Told::Own(self.own.news().await);
        };
        tokio::select! {
            news = self.own.news() => Told::Own(news),
            news = peers.news() => Told::Peers(news),
        }
    }
}

struct PeersFeed {
    watch: PeersWatch,
    known: BTreeMap<String, Known>,
    failed: watch::Receiver<Failed>,
    /// The store is due to be read again.
    reread: bool,
}

/// What the page heard of one peer.
#[derive(Debug, Default)]
struct Known {
    heard: Heard,
    connected: bool,
    again: Again,
}

impl PeersFeed {
    async fn news(&mut self) -> Vec<(String, PeerNews)> {
        loop {
            // The store first: news that is taken is lost when this is dropped.
            let mut news = Vec::new();
            if self.reread {
                self.watch.hold_store().await;
                self.reread = false;
                news = self.without_channel();
            }
            news.extend(self.unheard());
            news.extend(self.unread_and_due());
            if !news.is_empty() {
                return news;
            }
            let due = self
                .known
                .values()
                .filter_map(|known| known.again.due())
                .min();
            tokio::select! {
                reread = self.watch.wake() => self.reread = reread,
                Ok(()) = self.failed.changed() => {}
                () = due_at(due) => {}
            }
        }
    }

    fn unheard(&mut self) -> Vec<(String, PeerNews)> {
        let known = &mut self.known;
        let news = self.watch.read(|daemon, state| {
            let news = if let Some(known) = known.get_mut(daemon) {
                known.hear(state)
            } else {
                let (first, news) = Known::joining(state);
                known.insert(daemon.to_owned(), first);
                news
            };
            let daemon = daemon.to_owned();
            news.into_iter().map(move |one| (daemon.clone(), one))
        });
        news.into_iter().flatten().collect()
    }

    /// The peers whose last read failed while their channel is connected: such a peer
    /// has nothing to tell, so the page would never read it again.
    fn unread_and_due(&mut self) -> Vec<(String, PeerNews)> {
        let failed = self.failed.borrow_and_update();
        let now = Instant::now();
        let mut news = Vec::new();
        for (daemon, known) in &mut self.known {
            let failed = failed.of(daemon).filter(|_| known.connected);
            if known.again.is_due(failed, now) {
                news.push((daemon.clone(), PeerNews::Changed(None)));
            }
        }
        news
    }

    /// A peer that has no such channel tells nothing, so its list is read each
    /// time the store is.
    fn without_channel(&mut self) -> Vec<(String, PeerNews)> {
        let news = self.watch.read(|daemon, state| {
            let tells_nothing = state == Some(&PeerState::Unsupported);
            tells_nothing.then(|| (daemon.to_owned(), PeerNews::Changed(None)))
        });
        news.into_iter().flatten().collect()
    }
}

impl Known {
    /// A page that opens reads the lists itself: only what changes later is news,
    /// and the last load.
    fn joining(state: Option<&PeerState>) -> (Self, Vec<PeerNews>) {
        let mut known = Self::default();
        if let Some(Heard { changes, .. }) = state.and_then(heard) {
            known.heard.changes = changes;
            known.connected = true;
        }
        let news = known.hear(state);
        (known, news)
    }

    fn hear(&mut self, state: Option<&PeerState>) -> Vec<PeerNews> {
        if let Some(now) = state.and_then(heard) {
            self.connected = true;
            return self.compare(now);
        }
        let lost = state == Some(&PeerState::Disconnected);
        if !(lost && std::mem::take(&mut self.connected)) {
            return Vec::new();
        }
        let load = self.heard.load.take().and_then(emptied).map(PeerNews::Load);
        load.into_iter().chain([PeerNews::Changed(None)]).collect()
    }

    fn compare(&mut self, now: Heard) -> Vec<PeerNews> {
        let before = std::mem::replace(&mut self.heard, now);
        let is_new = |(engine, times): &(&String, &u64)| before.changes.get(*engine) != Some(times);
        let changed = self.heard.changes.iter().filter(is_new);
        let mut news: Vec<PeerNews> = changed
            .map(|(engine, _)| Some(engine.clone()).filter(|id| !id.is_empty()))
            .map(PeerNews::Changed)
            .collect();
        if before.load != self.heard.load {
            news.extend(self.heard.load.clone().map(PeerNews::Load));
        }
        news
    }
}

/// The load sample `load` with no container, which takes the old numbers off the page.
fn emptied(mut load: Value) -> Option<Value> {
    let fields = load.as_object_mut()?;
    fields.insert("engines".to_owned(), Value::Array(Vec::new()));
    Some(load)
}

/// What the peer said, while it is connected.
fn heard(state: &PeerState) -> Option<Heard> {
    match state {
        PeerState::Live(frame) | PeerState::MeterOnly(frame) => Heard::of(frame),
        PeerState::Disconnected | PeerState::Unsupported => None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::protocol::Command;

    fn live(changes: &Value, load: &Value) -> PeerState {
        PeerState::Live(Command {
            id: 0,
            verb: "containers.load".to_owned(),
            payload: json!({ "changes": changes, "load": load }),
        })
    }

    #[test]
    fn a_page_hears_each_change_of_a_peer_once() {
        let first = live(&json!({ "e1": 4 }), &json!({ "at_ms": 1 }));
        let (mut known, news) = Known::joining(Some(&first));
        assert_eq!(news, [PeerNews::Load(json!({ "at_ms": 1 }))], "it joins");

        let engine = |id: &str| PeerNews::Changed(Some(id.to_owned()));
        let changed = live(&json!({ "": 1, "e1": 5, "e2": 1 }), &json!({ "at_ms": 2 }));
        let load = PeerNews::Load(json!({ "at_ms": 2 }));
        let wanted = [PeerNews::Changed(None), engine("e1"), engine("e2"), load];
        assert_eq!(known.hear(Some(&changed)), wanted);
        assert_eq!(known.hear(Some(&changed)), [], "the same state again");
    }

    #[test]
    fn a_peer_that_is_lost_is_news_once() {
        let (mut known, _) = Known::joining(None);
        let lost = Some(&PeerState::Disconnected);
        assert_eq!(known.hear(lost), [], "the page has read that it is silent");
        let load = json!({ "at_ms": 7, "engines": [{ "id": "e1", "containers": [] }] });
        known.hear(Some(&live(&json!({ "e1": 1 }), &load)));
        let no_numbers = PeerNews::Load(json!({ "at_ms": 7, "engines": [] }));
        assert_eq!(known.hear(lost), [no_numbers, PeerNews::Changed(None)]);
        assert_eq!(known.hear(lost), []);
    }
}
