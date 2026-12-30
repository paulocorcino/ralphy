use super::*;

// format of `whoami /groups` on an account that is not an administrator
const PROBE: &str = "--- host\r\nwinbox\r\n--- user\r\npaulo\r\n--- groups \r\n\
Everyone                               Well-known group S-1-1-0      Mandatory group\r\n\
BUILTIN\\Users                        Alias            S-1-5-32-545 Mandatory group\r\n\
--- arch\r\nAMD64\r\n";

#[test]
fn add_to_a_windows_host_writes_the_port_describe_reports() {
    let store = tempfile::tempdir().unwrap();
    let mut first = description("windows");
    first.port = 7259;
    let mut second = first.clone();
    second.token = Some("host-tok".to_owned());
    let mut fake = FakeHost::before_doctor()
        .answer(
            "uname -s",
            out(
                9009,
                "",
                "'uname' is not recognized as an internal command,\r\n",
            ),
        )
        .answer(
            "cmd.exe /c ver",
            out(0, "\r\nMicrosoft Windows [Version 10.0.26200.1]\r\n", ""),
        )
        .answer("--- groups", out(0, PROBE, ""))
        .answer("describe --with-token", out(0, &json(&second), ""))
        .answer("describe", out(0, &json(&first), ""));
    let d = add(
        &mut fake,
        &local(store.path()),
        "svrapp",
        None,
        None,
        no_keygen,
        |_| true,
        &as_the_host,
        &mut Report::text(Vec::new()),
    )
    .unwrap();
    let tunnel = d.tunnel.as_ref().expect("a tunnel section");
    assert_eq!(tunnel.peer_port, 7259);
    assert_eq!(tunnel.peer_socket, None);
}
