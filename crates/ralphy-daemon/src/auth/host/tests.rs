use std::net::IpAddr;

use super::super::tests::state_for;
use super::Front;

/// The browser sends the session cookie to every port of a host name, so a page of another
/// service on that name must not pass as the page of the daemon.
#[test]
fn another_port_of_a_declared_host_is_another_origin() {
    let state = state_for(IpAddr::from([127, 0, 0, 1]), 7257, &["desk.test"]);
    let own = |origin, host, https| {
        let host = Some(host);
        state.own_origin(Some(origin), &Front { host, https })
    };
    // Reached directly, through a front that keeps `Host`, and through one that hides it.
    assert!(own("http://desk.test:7257", "desk.test:7257", false));
    assert!(own("https://desk.test", "desk.test", true));
    assert!(own("https://desk.test:8443", "desk.test:8443", true));
    assert!(own("https://desk.test", "desk.test:443", true));
    assert!(own("https://desk.test", "127.0.0.1:7257", true));
    assert!(own("http://127.0.0.1:7257", "127.0.0.1:7257", false));
    assert!(state.own_origin(
        None,
        &Front {
            host: None,
            https: false
        }
    ));
    // Dev tunnels: loopback in `Origin`, the public name in `X-Forwarded-Host`.
    let public = "x-7257.brs.devtunnels.ms";
    assert!(own("http://localhost:7257", public, true));
    // Another service on the same name.
    assert!(!own("https://desk.test:8443", "desk.test", true));
    assert!(!own("http://desk.test:9999", "desk.test:7257", false));
    assert!(!own("http://desk.test", "desk.test:7257", false));
    assert!(!own("https://desk.test:8443", "127.0.0.1:7257", true));
    // A page over http is not the page the front serves over https.
    assert!(!own("http://desk.test", "desk.test", true));
}
