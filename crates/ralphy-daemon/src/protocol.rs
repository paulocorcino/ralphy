//! The daemon↔UI wire codec: a transport-agnostic tagged framing over one
//! duplex connection (docs/adr/0032 §4/§5). Byte 0 is a channel tag; the rest
//! is the channel's payload. Four tags are multiplexed over the single
//! connection:
//!
//! - `Terminal` — high-volume raw bytes for a session's PTY: `[0x01][session
//!   u64 BE][raw bytes]`. Raw, not JSON: base64-in-JSON would bloat it.
//! - `Command` — a structured request/response verb: `[0x02][JSON]`.
//! - `Presence` — the daemon's liveness heartbeat: `[0x03][JSON]`.
//! - `Channel` — one piece of an inner frame on a numbered channel:
//!   `[0x04][channel u32 BE][flags u8][piece]` (see [`cut`] and [`Joiner`]).
//!
//! This module knows nothing about the transport carrying a frame — it turns a
//! [`Frame`] into a `Vec<u8>` and back, and the caller rides that byte string
//! on whatever duplex message channel it has. Keeping it transport-agnostic is
//! what lets the same codec be exercised by pure round-trip tests with no I/O.

use serde::{Deserialize, Serialize};

mod channel;
pub use channel::{cut, ChannelError, Joiner, MAX_PIECE};

/// Leading byte of a raw-PTY frame.
pub const TAG_TERMINAL: u8 = 0x01;
/// Leading byte of a structured command frame.
pub const TAG_COMMAND: u8 = 0x02;
/// Leading byte of a presence-heartbeat frame.
pub const TAG_PRESENCE: u8 = 0x03;
/// Leading byte of a channel frame.
pub const TAG_CHANNEL: u8 = 0x04;

/// A single multiplexed frame. `PartialEq` (not `Eq`): `Command.payload` is a
/// `serde_json::Value`, which is not `Eq`.
#[derive(Debug, Clone, PartialEq)]
pub enum Frame {
    /// Raw PTY bytes for one session, keyed by its `session` id.
    Terminal { session: u64, data: Vec<u8> },
    /// A structured request/response verb.
    Command(Command),
    /// The daemon's liveness heartbeat.
    Presence(Presence),
    /// One piece of an inner frame on channel `channel`; `more` is set when
    /// another piece of the same inner frame follows.
    Channel {
        channel: u32,
        more: bool,
        piece: Vec<u8>,
    },
}

/// A structured command with a correlation `id` for request/response pairing and
/// an opaque `payload`. The daemon grows verb executors in a later slice; this
/// slice only fixes the wire shape so it does not preclude request/response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Command {
    pub id: u64,
    pub verb: String,
    pub payload: serde_json::Value,
}

/// The daemon's presence heartbeat: who it is and how long it has been up. A
/// missing `name`/`avatar` means an un-baptized daemon.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Presence {
    pub name: Option<String>,
    pub avatar: Option<String>,
    pub uptime_secs: u64,
    /// The daemon's build id; a tab served by another build reloads
    /// (ADR-0070 D6). Absent in a frame from an older daemon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build: Option<String>,
}

/// Why a byte string failed to decode into a [`Frame`].
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum FrameError {
    /// Zero bytes — no tag to dispatch on.
    #[error("empty frame: no channel tag")]
    Empty,
    /// The leading tag byte matches no known channel.
    #[error("unknown channel tag {0:#04x}")]
    UnknownTag(u8),
    /// A terminal frame with fewer than 8 payload bytes (no room for the
    /// session id).
    #[error("terminal frame too short for an 8-byte session id")]
    ShortTerminal,
    /// A structured frame whose JSON payload did not parse.
    #[error("malformed frame JSON: {0}")]
    BadJson(String),
    /// A channel frame with fewer than 5 bytes after the tag (no room for the
    /// channel id and the flags).
    #[error("channel frame too short for a channel id and flags")]
    ShortChannel,
    /// A channel frame the channel layer refuses.
    #[error("{0}")]
    Channel(#[source] ChannelError),
}

/// Encode a [`Frame`] into its wire byte string.
pub fn encode(frame: &Frame) -> Vec<u8> {
    match frame {
        Frame::Terminal { session, data } => encode_terminal(*session, data),
        Frame::Command(cmd) => encode_json(TAG_COMMAND, cmd),
        Frame::Presence(p) => encode_json(TAG_PRESENCE, p),
        Frame::Channel {
            channel,
            more,
            piece,
        } => channel::encode(*channel, *more, piece),
    }
}

/// Encode a `Terminal` frame from a borrowed slice: the bytes of
/// `encode(&Frame::Terminal { session, data })` without an owned copy of `data`.
pub fn encode_terminal(session: u64, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(1 + 8 + data.len());
    out.push(TAG_TERMINAL);
    out.extend_from_slice(&session.to_be_bytes());
    out.extend_from_slice(data);
    out
}

fn encode_json<T: Serialize>(tag: u8, value: &T) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(tag);
    out.extend_from_slice(&serde_json::to_vec(value).expect("frame value serializes"));
    out
}

/// Decode a wire byte string back into a [`Frame`].
///
/// # Panics
///
/// Never: the id is split at 8 bytes, which is the length of a `u64`.
pub fn decode(bytes: &[u8]) -> Result<Frame, FrameError> {
    let (&tag, rest) = bytes.split_first().ok_or(FrameError::Empty)?;
    match tag {
        TAG_TERMINAL => {
            if rest.len() < 8 {
                return Err(FrameError::ShortTerminal);
            }
            let (id_bytes, data) = rest.split_at(8);
            let session = u64::from_be_bytes(id_bytes.try_into().expect("split_at(8) yields 8"));
            Ok(Frame::Terminal {
                session,
                data: data.to_vec(),
            })
        }
        TAG_COMMAND => serde_json::from_slice(rest)
            .map(Frame::Command)
            .map_err(|e| FrameError::BadJson(e.to_string())),
        TAG_PRESENCE => serde_json::from_slice(rest)
            .map(Frame::Presence)
            .map_err(|e| FrameError::BadJson(e.to_string())),
        TAG_CHANNEL => channel::decode(rest),
        other => Err(FrameError::UnknownTag(other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command() -> Command {
        Command {
            id: 99,
            verb: "forge.list".into(),
            payload: serde_json::json!({ "repo": "owner/name" }),
        }
    }

    #[test]
    fn a_terminal_frame_encodes_the_same_from_a_slice() {
        let large: Vec<u8> = (0..=250u8).cycle().take(200_000).collect();
        let chunks: [(&str, &[u8]); 4] = [
            ("empty", &[]),
            ("ascii", b"hello\r\n"),
            ("invalid utf-8", &[0xff, 0xfe, 0xc3, 0x28, 0x00]),
            ("large", &large),
        ];
        for (case, data) in chunks {
            let owned = Frame::Terminal {
                session: 0x0102_0304_0506_0708,
                data: data.to_vec(),
            };
            let encoded = encode_terminal(0x0102_0304_0506_0708, data);
            assert_eq!(encoded, encode(&owned), "{case}");
            let by_hand = [&[1u8, 1, 2, 3, 4, 5, 6, 7, 8][..], data].concat();
            assert_eq!(encoded, by_hand, "{case}");
        }
    }

    #[test]
    fn every_frame_round_trips() {
        let presence = |name: Option<&str>| {
            Frame::Presence(Presence {
                name: name.map(str::to_owned),
                avatar: Some("🐙".into()),
                uptime_secs: 42,
                build: Some("v1+abc".into()),
            })
        };
        // (case, frame)
        let rows = [
            (
                "empty terminal",
                Frame::Terminal {
                    session: 7,
                    data: vec![],
                },
            ),
            (
                "terminal bytes",
                Frame::Terminal {
                    session: 7,
                    data: vec![0u8, 255, 1, 2],
                },
            ),
            ("command", Frame::Command(command())),
            ("named presence", presence(Some("anvil"))),
            ("unnamed presence", presence(None)),
        ];
        for (case, f) in rows {
            assert_eq!(decode(&encode(&f)), Ok(f), "{case}");
        }
    }

    /// A heartbeat from a daemon older than the build id still decodes.
    #[test]
    fn a_presence_without_a_build_decodes_as_none() {
        let mut bytes = vec![TAG_PRESENCE];
        bytes.extend_from_slice(br#"{"name":null,"avatar":null,"uptime_secs":3}"#);
        match decode(&bytes) {
            Ok(Frame::Presence(p)) => assert_eq!(p.build, None),
            other => panic!("expected a presence frame, got {other:?}"),
        }
    }

    #[test]
    fn channels_are_distinct() {
        let terminal = Frame::Terminal {
            session: 7,
            data: vec![],
        };
        let command = Frame::Command(command());
        let presence = Frame::Presence(Presence {
            name: None,
            avatar: None,
            uptime_secs: 0,
            build: None,
        });
        assert_eq!(encode(&terminal)[0], TAG_TERMINAL);
        assert_eq!(encode(&command)[0], TAG_COMMAND);
        assert_eq!(encode(&presence)[0], TAG_PRESENCE);

        let a = Frame::Terminal {
            session: 7,
            data: vec![],
        };
        let b = Frame::Terminal {
            session: 42,
            data: vec![],
        };
        match (decode(&encode(&a)).unwrap(), decode(&encode(&b)).unwrap()) {
            (Frame::Terminal { session: sa, .. }, Frame::Terminal { session: sb, .. }) => {
                assert_eq!(sa, 7);
                assert_eq!(sb, 42);
            }
            other => panic!("expected two terminal frames, got {other:?}"),
        }
    }

    #[test]
    fn a_malformed_frame_is_refused_by_kind() {
        // (case, bytes, the refusal it must get)
        type Refusal = fn(&FrameError) -> bool;
        let rows: [(&str, &[u8], Refusal); 4] = [
            ("empty", &[], |e| *e == FrameError::Empty),
            ("unknown tag", &[0x09], |e| *e == FrameError::UnknownTag(9)),
            ("short terminal", &[0x01, 0, 0, 0], |e| {
                *e == FrameError::ShortTerminal
            }),
            ("bad json", &[0x03, b'{'], |e| {
                matches!(e, FrameError::BadJson(_))
            }),
        ];
        for (case, bytes, refusal) in rows {
            match decode(bytes) {
                Err(e) => assert!(refusal(&e), "{case}: got {e:?}"),
                Ok(f) => panic!("{case}: decoded {f:?}"),
            }
        }
    }

    #[test]
    fn wire_errors_keep_their_text() {
        let rows: [(FrameError, &str); 6] = [
            (FrameError::Empty, "empty frame: no channel tag"),
            (FrameError::UnknownTag(9), "unknown channel tag 0x09"),
            (
                FrameError::ShortTerminal,
                "terminal frame too short for an 8-byte session id",
            ),
            (
                FrameError::BadJson("eof".to_owned()),
                "malformed frame JSON: eof",
            ),
            (
                FrameError::ShortChannel,
                "channel frame too short for a channel id and flags",
            ),
            (
                FrameError::Channel(ChannelError::UnknownFlags(0x02)),
                "channel frame with unknown flags 0x02",
            ),
        ];
        for (err, text) in rows {
            assert_eq!(err.to_string(), text);
        }
    }

    #[test]
    fn a_channel_frame_error_names_its_cause() {
        let err = FrameError::Channel(ChannelError::OverCap);
        let cause = std::error::Error::source(&err).expect("a channel frame error has a cause");
        assert_eq!(
            cause.downcast_ref::<ChannelError>(),
            Some(&ChannelError::OverCap)
        );
    }
}
