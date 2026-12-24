use std::time::Duration;

use serde_json::Value;

use super::*;

const ONE_SECOND: Duration = Duration::from_secs(1);

/// The name and the two speeds of each interface, in the order read.
fn summary(interfaces: &[Interface]) -> Vec<(&str, Option<u64>, Option<u64>)> {
    interfaces
        .iter()
        .map(|interface| {
            (
                interface.name.as_str(),
                interface.received_per_second,
                interface.sent_per_second,
            )
        })
        .collect()
}

#[test]
fn two_net_dev_readings_give_send_and_receive_rates() {
    let first = linux::net_dev(include_str!("../../tests/fixtures/network/net-dev-a.txt"));
    let second = linux::net_dev(include_str!("../../tests/fixtures/network/net-dev-b.txt"));
    let interfaces = between(&first, &second, ONE_SECOND);
    assert_eq!(
        summary(&interfaces),
        [
            ("eth0", Some(1_250_000), Some(250_000)),
            ("wlan0", Some(0), Some(4_096)),
        ]
    );
}

#[test]
fn the_windows_interface_list_keeps_hardware_interfaces() {
    let rows: Vec<Value> = serde_json::from_str(include_str!(
        "../../tests/fixtures/network/windows-if-rows.json"
    ))
    .expect("the fixture is a JSON list");
    let kept: Vec<&str> = rows
        .iter()
        .filter(|row| {
            let number = |key: &str| row[key].as_u64().expect("each row has its numbers");
            windows::keeps(
                u32::try_from(number("type")).expect("a small type"),
                u8::try_from(number("flags")).expect("one byte of flags"),
            )
        })
        .map(|row| row["alias"].as_str().expect("each row has its alias"))
        .collect();
    assert_eq!(kept, ["Ethernet", "Wi-Fi"]);
}

#[test]
fn two_iflist2_readings_give_send_and_receive_rates() {
    let first_buffer = include_bytes!("../../tests/fixtures/network/macos-iflist2-a.bin");
    let first = macos::iflist2(first_buffer);
    let second = macos::iflist2(include_bytes!(
        "../../tests/fixtures/network/macos-iflist2-b.bin"
    ));
    let interfaces = between(&first, &second, ONE_SECOND);
    assert_eq!(
        summary(&interfaces),
        [
            ("en0", Some(2_500_000), Some(500_000)),
            ("en1", Some(0), Some(0)),
        ]
    );

    for end in 0..first_buffer.len() {
        let cut = first_buffer.get(..end).expect("a cut inside the buffer");
        assert!(macos::iflist2(cut).len() <= first.len(), "a cut at {end}");
    }
    let mut short = first_buffer.to_vec();
    short.splice(..2, 2u16.to_ne_bytes());
    assert!(
        macos::iflist2(&short).is_empty(),
        "a record shorter than its header ends the parse"
    );
}
