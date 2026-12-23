//! The `detail` level of the `machine` kind (ADR-0107 D10, D11): one daemon's
//! view on screen. The page names the view at the open and changes it with a
//! `view` frame, as the tree channel changes its watches; the holds of the
//! view live as long as the channel. A peer's view goes through the shared
//! peer subscription, whose upstream asks for the union of the local views.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde_json::Value;
use tokio::sync::{mpsc, watch};

use super::super::{Channel, CloseReason, Opening};
use crate::machine::{DetailFeed, Machine, MeterFeed, View};
use crate::mux::ChannelSender;
use crate::peer::subscription::{PeerState, SubscriptionHold};
use crate::protocol::{self, Frame};
use crate::routes::send_command_on;

/// The daemon id a page names this daemon by, as the meter frame does.
const LOCAL: &str = "local";

/// What a `detail` open asks for, a closed set.
#[derive(Debug, PartialEq, Eq)]
enum Ask {
    /// A main daemon's upstream: this machine's views, in its meter frames.
    Own(BTreeSet<View>),
    /// A page's view of this daemon.
    Local(View),
    /// A page's view of the peer with this daemon id.
    Peer(String, View),
}

impl Ask {
    /// The ask of an open payload; `None` refuses the open. An own open skips
    /// a view this daemon does not know, as a newer main daemon may ask for one.
    fn of(payload: &Value) -> Option<Ask> {
        if payload.get("own").and_then(Value::as_bool) == Some(true) {
            let views = payload.get("views").and_then(Value::as_array);
            let names = views.into_iter().flatten().filter_map(Value::as_str);
            return Some(Ask::Own(names.filter_map(View::named).collect()));
        }
        let view = View::named(payload.get("view")?.as_str()?)?;
        match payload.get("daemon") {
            None | Some(Value::Null) => Some(Ask::Local(view)),
            Some(Value::String(daemon)) if daemon == LOCAL => Some(Ask::Local(view)),
            Some(Value::String(daemon)) => Some(Ask::Peer(daemon.clone(), view)),
            Some(_) => None,
        }
    }
}

/// Serve a `detail` channel; an open with no view this daemon knows is refused.
pub(super) fn open(opening: Opening, machine: &Arc<Machine>) -> Result<Channel, CloseReason> {
    let ask = Ask::of(&opening.payload).ok_or(CloseReason::Refused)?;
    let machine = Arc::clone(machine);
    let out = opening.out;
    Ok(match ask {
        Ask::Own(views) => Channel::spawn(move |frames| serve_own(frames, machine, views, out)),
        Ask::Local(view) => Channel::spawn(move |frames| serve_local(frames, machine, view, out)),
        Ask::Peer(daemon, view) => {
            Channel::spawn(move |frames| serve_peer(frames, machine, daemon, view, out))
        }
    })
}

/// The view a page frame moves to: a `view` command naming a known view.
fn view_frame(bytes: &[u8]) -> Option<View> {
    let Ok(Frame::Command(command)) = protocol::decode(bytes) else {
        return None;
    };
    if command.verb != "view" {
        return None;
    }
    View::named(command.payload.get("view")?.as_str()?)
}

/// Whether the page socket still takes frames after `frame` is sent.
async fn sent(out: &ChannelSender, frame: Value) -> bool {
    send_command_on(out, 0, "machine.detail", frame)
        .await
        .is_ok()
}

/// What wakes a reader of this machine's views.
enum Wake {
    /// The page moved to another view.
    View(View),
    /// A held metric was read.
    Read,
    /// The page closed the channel, or the machine is gone.
    End,
}

/// Wait for a view frame of the page or the next read of a held metric.
async fn next_wake(frames: &mut mpsc::Receiver<Vec<u8>>, feed: &mut DetailFeed) -> Wake {
    loop {
        tokio::select! {
            frame = frames.recv() => match frame.as_deref().map(view_frame) {
                None => return Wake::End,
                Some(Some(view)) => return Wake::View(view),
                Some(None) => {}
            },
            changed = feed.changed() => return if changed { Wake::Read } else { Wake::End },
        }
    }
}

async fn serve_local(
    mut frames: mpsc::Receiver<Vec<u8>>,
    machine: Arc<Machine>,
    mut view: View,
    out: ChannelSender,
) {
    let mut feed = machine.detail(BTreeSet::from([view]));
    loop {
        if let Some(section) = feed.sections().remove(&view) {
            if !sent(&out, section).await {
                return;
            }
        }
        match next_wake(&mut frames, &mut feed).await {
            Wake::View(next) => {
                view = next;
                feed.set_views(BTreeSet::from([view]));
            }
            Wake::Read => {}
            Wake::End => return,
        }
    }
}

/// A main daemon's upstream: the meter frame of this machine, with the
/// frame of each view it asked for, each time either changes.
async fn serve_own(
    mut frames: mpsc::Receiver<Vec<u8>>,
    machine: Arc<Machine>,
    views: BTreeSet<View>,
    out: ChannelSender,
) {
    let mut meter = machine.feed(true);
    let mut feed = machine.detail(views);
    let mut shown = Value::Null;
    loop {
        let frame = own_frame(&meter.entries(), feed.sections());
        if frame != shown {
            let meter_frame = send_command_on(&out, 0, "machine.meter", frame.clone());
            if meter_frame.await.is_err() {
                return;
            }
            shown = frame;
        }
        if !own_changed(&mut frames, &mut meter, &mut feed).await {
            return;
        }
    }
}

/// Wait until the meter entry or a view may have changed. False once the
/// main daemon closed the channel or the machine is gone. An upstream reads
/// nothing the main daemon sends: it opens again when its union changes. The
/// frames are taken so the socket's reader never waits.
async fn own_changed(
    frames: &mut mpsc::Receiver<Vec<u8>>,
    meter: &mut MeterFeed,
    feed: &mut DetailFeed,
) -> bool {
    tokio::select! {
        frame = frames.recv() => frame.is_some(),
        changed = meter.changed() => changed,
        changed = feed.changed() => changed,
    }
}

/// The meter payload of an own channel, with each view's frame by its name.
fn own_frame(entries: &[crate::machine::Entry], sections: BTreeMap<View, Value>) -> Value {
    let views: serde_json::Map<String, Value> = sections
        .into_iter()
        .map(|(view, section)| (view.name().to_owned(), section))
        .collect();
    serde_json::json!({ "daemons": entries, "views": views })
}

async fn serve_peer(
    mut frames: mpsc::Receiver<Vec<u8>>,
    machine: Arc<Machine>,
    daemon: String,
    view: View,
    out: ChannelSender,
) {
    let mut relay = Relay::new(daemon, view);
    let mut held = PeerHold::take(&machine, &relay).await;
    loop {
        let read = held.state.as_mut().map(|s| s.borrow_and_update().clone());
        if let Some(frame) = relay.frame(read.as_ref()) {
            if !sent(&out, frame).await {
                return;
            }
        }
        tokio::select! {
            frame = frames.recv() => {
                let Some(bytes) = frame else { return };
                let Some(next) = view_frame(&bytes) else { continue };
                relay.move_to(next);
                // The new hold comes before the old one drops, so the
                // subscription changes its union and does not end.
                held = PeerHold::take(&machine, &relay).await;
            }
            () = state_changed(held.state.as_mut()) => {}
        }
    }
}

/// A page's hold of one peer's view; no state when the store does not name the peer.
struct PeerHold {
    state: Option<watch::Receiver<Option<PeerState>>>,
    _hold: Option<SubscriptionHold>,
}

impl PeerHold {
    async fn take(machine: &Machine, relay: &Relay) -> Self {
        let hold = machine.hold_peer(&relay.daemon, relay.view).await;
        Self {
            state: hold.as_ref().map(SubscriptionHold::state),
            _hold: hold,
        }
    }
}

/// Wait for the peer's next state. With no peer, or a subscription gone,
/// this waits forever: the page closes the channel.
async fn state_changed(state: Option<&mut watch::Receiver<Option<PeerState>>>) {
    let changed = match state {
        Some(state) => state.changed().await.is_ok(),
        None => false,
    };
    if !changed {
        std::future::pending::<()>().await;
    }
}

/// What a page reads of one peer's view.
struct Relay {
    daemon: String,
    view: View,
    /// Whether the history has gone to the page since performance opened.
    history_sent: bool,
    shown: Value,
}

impl Relay {
    fn new(daemon: String, view: View) -> Self {
        Self {
            daemon,
            view,
            history_sent: false,
            shown: Value::Null,
        }
    }

    fn move_to(&mut self, view: View) {
        if view != self.view {
            self.history_sent = false;
        }
        self.view = view;
    }

    /// The page frame of `read`, when it differs from the last one sent. A
    /// store that does not name the peer reads as disconnected.
    fn frame(&mut self, read: Option<&Option<PeerState>>) -> Option<Value> {
        let frame = match read {
            Some(None) => return None,
            Some(Some(PeerState::Live(command))) => self.live(&command.payload)?,
            None | Some(Some(PeerState::Disconnected)) => self.without_numbers("disconnected"),
            Some(Some(PeerState::Unsupported | PeerState::MeterOnly(_))) => {
                self.without_numbers("unsupported")
            }
        };
        if frame == self.shown {
            return None;
        }
        self.shown = frame.clone();
        Some(frame)
    }

    /// The peer's frame of this view, named by the peer's daemon id. The
    /// history passes once.
    fn live(&mut self, payload: &Value) -> Option<Value> {
        let mut section = payload.get("views")?.get(self.view.name())?.clone();
        let fields = section.as_object_mut()?;
        fields.insert("daemon".to_owned(), self.daemon.clone().into());
        if fields.contains_key("history") {
            if self.history_sent {
                fields.remove("history");
            }
            self.history_sent = true;
        }
        Some(section)
    }

    fn without_numbers(&self, state: &str) -> Value {
        serde_json::json!({ "daemon": self.daemon, "state": state, "view": self.view.name() })
    }
}

#[cfg(test)]
mod tests;
