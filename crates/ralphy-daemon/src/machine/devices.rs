//! The disks, the volumes and the network interfaces of a `detail` frame, as
//! the page reads them.

use ralphy_machine::{Disk, Interface, InterfaceFacts, Volumes};
use serde_json::{json, Value};

use super::views::{object, FIRST_READING};
use super::wire::reason;

/// A rate, or the reason word of its `null`.
fn rate(value: Option<u64>) -> (Value, Option<&'static str>) {
    (json!(value), value.is_none().then_some(FIRST_READING))
}

pub(super) fn disk_value(disk: &Disk) -> Value {
    let (busy, busy_why) = match disk.busy {
        Ok(Some(share)) => (json!(share), None),
        Ok(None) => (Value::Null, Some(FIRST_READING)),
        Err(why) => (Value::Null, Some(reason(why))),
    };
    let (read, read_why) = rate(disk.read_per_second);
    let (write, write_why) = rate(disk.written_per_second);
    object(
        vec![
            ("name", disk.name.clone().into()),
            ("model", json!(disk.model)),
            ("size", json!(disk.size)),
            ("busy", busy),
            ("read", read),
            ("write", write),
        ],
        vec![("busy", busy_why), ("read", read_why), ("write", write_why)],
    )
}

pub(super) fn interface_value(interface: &Interface) -> Value {
    let (received, received_why) = rate(interface.received_per_second);
    let (sent, sent_why) = rate(interface.sent_per_second);
    object(
        vec![
            ("name", interface.name.clone().into()),
            ("received", received),
            ("sent", sent),
            ("facts", json!(interface.facts.as_ref().map(facts_value))),
        ],
        vec![("received", received_why), ("sent", sent_why)],
    )
}

fn facts_value(facts: &InterfaceFacts) -> Value {
    let ipv4 = facts.ipv4.iter().map(|ip| {
        json!({
            "address": ip.address,
            "mask": ip.mask,
            "prefix": ip.prefix,
        })
    });
    json!({
        "connected": facts.connected,
        "ipv4": ipv4.collect::<Vec<_>>(),
        "ipv6": facts.ipv6,
        "gateway": facts.gateway,
        "mac": facts.mac,
        "bits_per_second": facts.bits_per_second,
    })
}

/// The local fixed volumes with their space; a volume whose space the system
/// did not give has `null` sizes.
pub(super) fn volumes_value(volumes: &Volumes) -> Value {
    let read = volumes.volumes.iter().map(|v| {
        json!({
            "mount": v.mount,
            "total": v.total,
            "free": v.free,
            "disks": v.disks,
            "unknown": {},
        })
    });
    let unread = volumes.unreadable.iter().map(|mount| {
        json!({
            "mount": mount,
            "total": null,
            "free": null,
            "unknown": { "total": "failed", "free": "failed" },
        })
    });
    Value::Array(read.chain(unread).collect())
}
