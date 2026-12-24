use super::*;

#[test]
fn a_local_name_is_one_dns_label() {
    for good in ["mac", "mac-mini", "Pauls-MacBook", "pi4", &"a".repeat(63)] {
        assert!(LocalName::parse(good).is_some(), "{good:?} is one label");
    }
    let long = "a".repeat(64);
    for bad in [
        "",
        "-mac",
        "mac-",
        "mac.local",
        "mac mini",
        "mac_mini",
        "mäc",
        &long,
    ] {
        assert!(LocalName::parse(bad).is_none(), "{bad:?} is not one label");
    }
    assert_eq!(first_label("Pauls-MacBook.local\n"), "Pauls-MacBook");
    assert_eq!(first_label("DESKTOP-7Q"), "DESKTOP-7Q");
}

#[test]
fn only_a_private_ipv4_destination_is_found_by_name() {
    let cases = [
        ("192.168.1.20", Some(("192.168.1.20", 22))),
        ("paulo@10.0.0.7", Some(("10.0.0.7", 22))),
        ("ssh://paulo@172.16.4.2:2222", Some(("172.16.4.2", 2222))),
        ("ssh://172.31.0.9", Some(("172.31.0.9", 22))),
        ("paulo@8.8.8.8", None),
        ("paulo@172.32.0.1", None),
        ("paulo@mac-mini", None),
        ("mac-mini.local", None),
        ("lab", None),
        ("paulo@192.168.1.20:2222", None),
        ("ssh://paulo@192.168.1.20:notaport", None),
        ("ssh://paulo@[fd00::1]:22", None),
    ];
    for (destination, want) in cases {
        let want = want.map(|(addr, port): (&str, u16)| (addr.parse().unwrap(), port));
        assert_eq!(saved_private_address(destination), want, "{destination}");
    }
}

#[test]
fn the_attempt_by_name_pins_the_key_of_the_saved_address() {
    let options = by_name_options("paulo@192.168.1.20", Some("mac-mini")).unwrap();
    assert_eq!(
        options,
        [
            "-o",
            "HostName=mac-mini.local",
            "-o",
            "HostKeyAlias=192.168.1.20",
            "-o",
            "StrictHostKeyChecking=yes",
        ]
    );
    let options = by_name_options("ssh://paulo@192.168.1.20:2222", Some("mac")).unwrap();
    assert_eq!(options[3], "HostKeyAlias=[192.168.1.20]:2222");
}

#[test]
fn no_attempt_by_name_without_a_private_address_or_a_valid_name() {
    assert_eq!(by_name_options("paulo@mac-mini", Some("mac-mini")), None);
    assert_eq!(
        by_name_options("paulo@192.168.1.20", Some("Mac Mini")),
        None
    );
    assert_eq!(by_name_options("paulo@192.168.1.20", None), None);
    assert_eq!(Attempt::Saved.other(), Attempt::ByName);
    assert_eq!(Attempt::ByName.other(), Attempt::Saved);
}
