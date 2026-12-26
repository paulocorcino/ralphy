//! The shared peer subscriptions of the whole daemon (ADR-0107 D11): one
//! socket channel per peer and kind, shared by every local reader that holds it.
//!
//! The channel asks for the union of the holds' payloads, opens again when that
//! union changes, and ends a linger after the last hold drops. It only probes
//! and dials the peer, so a peer that sleeps stays asleep and reads as
//! disconnected.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use serde_json::{Map, Value};
use tokio::sync::watch;
use tokio::task::JoinHandle;

use super::client::{open_channel, PeerChannel, PeerEvent, SelfRef};
use super::{renew, PeerDescriptor};
use crate::machine::View;
use crate::protocol::{self, Command, Frame};

/// The reason of a `channel.closed` for a kind or an open the peer does not
/// serve (`CloseReason::Refused` of the mux).
const REFUSED: &str = "refused";

/// The levels of the `machine` kind, from the least to the most a peer sends.
const MACHINE_LEVELS: [&str; 2] = ["meter", "detail"];

/// The kinds a peer subscription serves, a closed set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum SharedKind {
    Machine,
}

impl SharedKind {
    /// The kind of the socket channel on the peer.
    fn name(self) -> &'static str {
        match self {
            SharedKind::Machine => "machine",
        }
    }

    /// The one open payload that asks for what each of `payloads` asks for.
    pub(crate) fn union(self, payloads: &[Value]) -> Value {
        match self {
            SharedKind::Machine => machine_union(payloads),
        }
    }

    /// The payload to open again with when the peer refused `payload`: the
    /// least it may serve; `None` when `payload` asks for no more than that.
    fn fallback(self, payload: &Value) -> Option<Value> {
        match self {
            SharedKind::Machine => {
                let least = MACHINE_LEVELS[0];
                let level = payload.get("level").and_then(Value::as_str);
                (level != Some(least)).then(|| serde_json::json!({ "level": least, "own": true }))
            }
        }
    }

    /// Put into `frame` what the peer sent in an earlier frame of this open
    /// only, as last kept in `kept`, so a hold that comes later reads it too.
    fn carry(self, kept: &mut Map<String, Value>, frame: &mut Value) {
        match self {
            SharedKind::Machine => carry_parts(kept, frame),
        }
    }
}

/// The performance view's history comes in the first frame of an open only,
/// and the top and ports views only after their reads changed.
fn carry_parts(kept: &mut Map<String, Value>, frame: &mut Value) {
    let parts = [
        (format!("/views/{}", View::Performance.name()), "history"),
        ("/views".to_owned(), View::Top.name()),
        ("/views".to_owned(), View::Ports.name()),
    ];
    for (path, key) in parts {
        let Some(object) = frame.pointer_mut(&path).and_then(Value::as_object_mut) else {
            continue;
        };
        let id = format!("{path}/{key}");
        match (object.get(key), kept.get(&id)) {
            (Some(part), _) => {
                kept.insert(id, part.clone());
            }
            (None, Some(part)) => {
                object.insert(key.to_owned(), part.clone());
            }
            (None, None) => {}
        }
    }
}

/// The deepest level any hold asks for, its own machine only, and every view.
fn machine_union(payloads: &[Value]) -> Value {
    let level = MACHINE_LEVELS
        .iter()
        .rev()
        .find(|known| {
            payloads
                .iter()
                .any(|p| p.get("level").and_then(Value::as_str) == Some(**known))
        })
        .copied()
        .unwrap_or("meter");
    let views: BTreeSet<&str> = payloads
        .iter()
        .filter_map(|p| p.get("views").and_then(Value::as_array))
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let mut union = Map::new();
    union.insert("level".to_owned(), level.into());
    union.insert("own".to_owned(), true.into());
    if !views.is_empty() {
        union.insert("views".to_owned(), serde_json::json!(views));
    }
    Value::Object(union)
}

/// What a hold reads of its peer.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PeerState {
    /// The last frame the peer sent on the channel.
    Live(Command),
    /// The last frame of a peer that refused the union and serves only the
    /// least of the kind, such as a peer older than the `detail` level.
    MeterOnly(Command),
    /// The peer could not be probed or dialed, or its socket ended.
    Disconnected,
    /// The peer refused the open: it does not serve the kind.
    Unsupported,
}

/// How long an unheld subscription lives on, how often a lost peer is
/// dialed again while held, and how long a silent upstream counts as live.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Timing {
    pub(crate) linger: Duration,
    pub(crate) retry: Duration,
    /// A peer's page socket beats every 2 s, so this long with no message
    /// at all is a peer gone without closing its socket (sleep, lost network).
    pub(crate) silence: Duration,
}

impl Timing {
    pub(crate) const PRODUCTION: Timing = Timing {
        linger: Duration::from_secs(30),
        retry: Duration::from_secs(15),
        silence: Duration::from_secs(10),
    };
}

/// This daemon, as the peer's handshake checks it.
#[derive(Debug, Clone)]
struct Me {
    port: u16,
    daemon_id: String,
}

impl Me {
    fn as_ref(&self) -> SelfRef<'_> {
        SelfRef {
            port: self.port,
            daemon_id: &self.daemon_id,
        }
    }
}

type Key = (String, SharedKind);

/// What goes upstream: the peer as the store names it and the union of the holds.
#[derive(Debug, Clone, PartialEq)]
struct Ask {
    peer: PeerDescriptor,
    payload: Value,
}

/// One subscription and its holds.
#[derive(Debug)]
struct Shared {
    holds: BTreeMap<u64, Value>,
    ask: watch::Sender<Ask>,
    state: Arc<watch::Sender<Option<PeerState>>>,
    linger: Option<JoinHandle<()>>,
}

impl Shared {
    /// Ask for the union of the holds; the upstream opens again when it changed.
    fn ask_for(&self, peer: &PeerDescriptor, kind: SharedKind) {
        let payloads: Vec<Value> = self.holds.values().cloned().collect();
        let next = Ask {
            peer: peer.clone(),
            payload: kind.union(&payloads),
        };
        self.ask.send_if_modified(|ask| {
            let changed = *ask != next;
            *ask = next;
            changed
        });
    }
}

/// The running peer subscriptions, one per peer and kind.
#[derive(Debug)]
pub(crate) struct PeerSubscriptions {
    me: Me,
    timing: Timing,
    shared: Mutex<BTreeMap<Key, Shared>>,
    next_hold: AtomicU64,
    upstreams: Arc<AtomicUsize>,
}

impl PeerSubscriptions {
    pub(crate) fn new(me: SelfRef<'_>, timing: Timing) -> Arc<Self> {
        Arc::new(Self {
            me: Me {
                port: me.port,
                daemon_id: me.daemon_id.to_owned(),
            },
            timing,
            shared: Mutex::default(),
            next_hold: AtomicU64::new(0),
            upstreams: Arc::default(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<Key, Shared>> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Hold the subscription of `kind` on `peer` with `payload`, starting it
    /// when nothing holds it yet. Dropping the hold releases it.
    pub(crate) fn hold(
        self: &Arc<Self>,
        peer: &PeerDescriptor,
        kind: SharedKind,
        payload: Value,
    ) -> SubscriptionHold {
        let id = self.next_hold.fetch_add(1, Ordering::Relaxed);
        let key = (peer.daemon_id.clone(), kind);
        let mut shared = self.lock();
        let entry = shared
            .entry(key.clone())
            .or_insert_with(|| self.start(peer, kind, &payload));
        if let Some(linger) = entry.linger.take() {
            linger.abort();
        }
        entry.holds.insert(id, payload);
        entry.ask_for(peer, kind);
        let state = entry.state.subscribe();
        SubscriptionHold {
            subscriptions: Arc::clone(self),
            key,
            id,
            state,
        }
    }

    fn start(&self, peer: &PeerDescriptor, kind: SharedKind, payload: &Value) -> Shared {
        let first = Ask {
            peer: peer.clone(),
            payload: kind.union(std::slice::from_ref(payload)),
        };
        let (ask, asked) = watch::channel(first);
        let state = Arc::new(watch::channel(None).0);
        let upstream = Upstream {
            me: self.me.clone(),
            kind,
            retry: self.timing.retry,
            silence: self.timing.silence,
            state: Arc::clone(&state),
            upstreams: Arc::clone(&self.upstreams),
            kept: Map::new(),
            least_only: false,
        };
        tokio::spawn(upstream.run(asked));
        Shared {
            holds: BTreeMap::new(),
            ask,
            state,
            linger: None,
        }
    }

    /// Drop the hold `id` of `key`. The last hold starts the linger.
    fn release(self: &Arc<Self>, key: &Key, id: u64) {
        let mut shared = self.lock();
        let Some(entry) = shared.get_mut(key) else {
            return;
        };
        entry.holds.remove(&id);
        if !entry.holds.is_empty() {
            let peer = entry.ask.borrow().peer.clone();
            entry.ask_for(&peer, key.1);
            return;
        }
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => {
                let linger = self.timing.linger;
                let ended = Self::end_after(Arc::downgrade(self), key.clone(), linger);
                entry.linger = Some(runtime.spawn(ended));
            }
            Err(_) => {
                shared.remove(key);
            }
        }
    }

    /// End the subscription of `key` after `linger`, unless a hold came back.
    async fn end_after(subscriptions: Weak<Self>, key: Key, linger: Duration) {
        tokio::time::sleep(linger).await;
        let Some(subscriptions) = subscriptions.upgrade() else {
            return;
        };
        let mut shared = subscriptions.lock();
        if shared.get(&key).is_some_and(|entry| entry.holds.is_empty()) {
            shared.remove(&key);
        }
    }

    /// How many upstream channels are open now.
    #[cfg(test)]
    pub(crate) fn upstreams(&self) -> usize {
        self.upstreams.load(Ordering::SeqCst)
    }
}

/// One local reader's hold of a subscription, and what it reads of the peer:
/// `None` until the first answer.
#[derive(Debug)]
pub(crate) struct SubscriptionHold {
    subscriptions: Arc<PeerSubscriptions>,
    key: Key,
    id: u64,
    state: watch::Receiver<Option<PeerState>>,
}

impl SubscriptionHold {
    pub(crate) fn state(&self) -> watch::Receiver<Option<PeerState>> {
        self.state.clone()
    }
}

impl Drop for SubscriptionHold {
    fn drop(&mut self) {
        self.subscriptions.release(&self.key, self.id);
    }
}

/// Why one upstream channel ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    /// The subscription ended: its last hold is gone.
    Stopped,
    /// The union changed: open again at once.
    Changed,
    /// The peer refused the open.
    Refused,
    /// The probe, the dial or the socket failed, or the socket fell silent.
    Lost,
}

/// The task that keeps one subscription's channel on its peer.
struct Upstream {
    me: Me,
    kind: SharedKind,
    retry: Duration,
    silence: Duration,
    state: Arc<watch::Sender<Option<PeerState>>>,
    upstreams: Arc<AtomicUsize>,
    /// What the peer sent in some frames of this open, put back into each later frame.
    kept: Map<String, Value>,
    /// Whether the peer refused the union, so the upstream asks for the least.
    least_only: bool,
}

impl Upstream {
    async fn run(mut self, mut ask: watch::Receiver<Ask>) {
        loop {
            match self.attempt(&mut ask).await {
                End::Stopped => return,
                End::Changed => {}
                End::Refused => {
                    if !self.fall_back(&ask) {
                        self.state.send_replace(Some(PeerState::Unsupported));
                        return;
                    }
                }
                End::Lost => {
                    self.least_only = false;
                    self.state.send_replace(Some(PeerState::Disconnected));
                    if !self.wait(&mut ask).await {
                        return;
                    }
                }
            }
        }
    }

    /// After a refused open, ask for the least of the kind, so the holds of
    /// that least keep reading. False when the open asked for it already.
    fn fall_back(&mut self, ask: &watch::Receiver<Ask>) -> bool {
        let deeper = self.kind.fallback(&ask.borrow().payload).is_some();
        let fell_back = deeper && !self.least_only;
        self.least_only |= fell_back;
        fell_back
    }

    /// Open the channel with the union asked now, and serve it until it ends.
    async fn attempt(&mut self, ask: &mut watch::Receiver<Ask>) -> End {
        let wanted = ask.borrow_and_update().clone();
        let payload = if self.least_only {
            self.kind
                .fallback(&wanted.payload)
                .unwrap_or(wanted.payload)
        } else {
            wanted.payload
        };
        let me = self.me.as_ref();
        // The token can be a new one since the hold began (ADR-0109 D6).
        let peer = renew::as_stored(wanted.peer).await;
        match open_channel(&peer, me, self.kind.name(), payload).await {
            Ok(channel) => self.serve(channel, ask).await,
            Err(error) => {
                let peer = &peer.daemon_id;
                tracing::debug!(?error, %peer, "a peer subscription did not open");
                End::Lost
            }
        }
    }

    /// Read the channel until it ends or the union changes, then close it.
    async fn serve(&mut self, mut channel: PeerChannel, ask: &mut watch::Receiver<Ask>) -> End {
        self.upstreams.fetch_add(1, Ordering::SeqCst);
        self.kept.clear();
        tracing::debug!(kind = self.kind.name(), "a peer subscription opened");
        let end = self.read(&mut channel, ask).await;
        self.upstreams.fetch_sub(1, Ordering::SeqCst);
        channel.close().await;
        tracing::debug!(kind = self.kind.name(), ?end, "a peer subscription ended");
        end
    }

    /// Take the channel's frames until it ends or the union changes.
    async fn read(&mut self, channel: &mut PeerChannel, ask: &mut watch::Receiver<Ask>) -> End {
        loop {
            tokio::select! {
                changed = ask.changed() => {
                    return if changed.is_ok() { End::Changed } else { End::Stopped };
                }
                event = channel.next_within(self.silence) => {
                    if let Some(end) = self.take(event) {
                        return end;
                    }
                }
            }
        }
    }

    /// What one event of the channel means: a frame is the peer's new state.
    fn take(&mut self, event: PeerEvent) -> Option<End> {
        match event {
            PeerEvent::Frame(bytes) => {
                if let Ok(Frame::Command(mut command)) = protocol::decode(&bytes) {
                    self.kind.carry(&mut self.kept, &mut command.payload);
                    let state = if self.least_only {
                        PeerState::MeterOnly(command)
                    } else {
                        PeerState::Live(command)
                    };
                    self.state.send_replace(Some(state));
                }
                None
            }
            PeerEvent::Closed { reason } if reason == REFUSED => Some(End::Refused),
            PeerEvent::Closed { .. } | PeerEvent::Gone => Some(End::Lost),
        }
    }

    /// Wait the retry delay, or less when the union changes. False when the
    /// subscription ended meanwhile.
    async fn wait(&self, ask: &mut watch::Receiver<Ask>) -> bool {
        tokio::select! {
            () = tokio::time::sleep(self.retry) => true,
            changed = ask.changed() => changed.is_ok(),
        }
    }
}

#[cfg(test)]
mod tests;
