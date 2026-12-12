//! The setup cookie (ADR-0102 D5):
//! `ralphy_setup_<daemon id>=1.<epoch>.<exp>.<mac>`, where `<mac>` is the hex
//! HMAC-SHA1, as in `crate::cookie`, of `setup|<daemon id>|<epoch>|<exp>`. The
//! key is 32 random bytes made when the router is built and kept in process
//! memory only, so a restart, an epoch bump or the end of `exp` ends the cookie.

use std::sync::Arc;

use hmac::{Hmac, Mac};
use sha1::Sha1;

/// The name of the setup cookie of a daemon with no identity.
const BARE_NAME: &str = "ralphy_setup";

/// How long a setup cookie is valid after the trade.
const TTL_SECS: u64 = 2 * 3600;

/// The key that signs this process's setup cookies.
#[derive(Clone)]
pub(crate) struct SetupKey(Arc<[u8; 32]>);

impl SetupKey {
    /// A new random key.
    pub(crate) fn mint() -> SetupKey {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).expect("the OS CSPRNG must be available to key setup cookies");
        SetupKey(Arc::new(bytes))
    }

    fn mac_hex(&self, daemon_id: &str, epoch: u64, exp: u64) -> String {
        let mut mac = Hmac::<Sha1>::new_from_slice(self.0.as_slice())
            .expect("HMAC accepts a key of any length");
        mac.update(format!("setup|{daemon_id}|{epoch}|{exp}").as_bytes());
        crate::lower_hex(&mac.finalize().into_bytes())
    }

    /// A cookie value for `daemon_id` at `epoch`, valid for two hours from `now`.
    pub(crate) fn sign(&self, daemon_id: &str, epoch: u64, now: u64) -> String {
        let exp = now.saturating_add(TTL_SECS);
        format!("1.{epoch}.{exp}.{}", self.mac_hex(daemon_id, epoch, exp))
    }

    /// Whether `value` is a setup cookie of this key for `daemon_id` at
    /// `epoch`, unexpired at `now`.
    pub(crate) fn verify(&self, daemon_id: &str, epoch: u64, value: &str, now: u64) -> bool {
        let fields: Vec<&str> = value.splitn(4, '.').collect();
        let ["1", cookie_epoch, exp, mac] = fields.as_slice() else {
            return false;
        };
        let (Ok(cookie_epoch), Ok(exp)) = (cookie_epoch.parse::<u64>(), exp.parse::<u64>()) else {
            return false;
        };
        if cookie_epoch != epoch || exp <= now {
            return false;
        }
        let expected = self.mac_hex(daemon_id, epoch, exp);
        crate::auth::ct_eq(mac.as_bytes(), expected.as_bytes())
    }

    /// Whether the `Cookie` header `cookies` holds a valid setup cookie of the
    /// daemon `daemon_id` at `epoch`. The guard and the setup routes both ask.
    pub(crate) fn admits(
        &self,
        daemon_id: Option<&str>,
        epoch: u64,
        cookies: Option<&str>,
        now: u64,
    ) -> bool {
        crate::cookie::named_value(cookies, &name(daemon_id))
            .is_some_and(|value| self.verify(daemon_id.unwrap_or_default(), epoch, value, now))
    }
}

/// Prints no key bytes.
impl std::fmt::Debug for SetupKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SetupKey(..)")
    }
}

/// The setup cookie name of the daemon `daemon_id`, by the rule of
/// `CookieNames::for_daemon`.
pub(crate) fn name(daemon_id: Option<&str>) -> String {
    daemon_id.map_or_else(|| BARE_NAME.to_owned(), |id| format!("{BARE_NAME}_{id}"))
}

/// The `Set-Cookie` value of a new setup cookie: `Secure` when the request
/// came over https.
pub(crate) fn set_cookie_value(name: &str, value: &str, secure: bool) -> String {
    let secure = if secure { "; Secure" } else { "" };
    format!("{name}={value}; HttpOnly; SameSite=Strict; Path=/; Max-Age={TTL_SECS}{secure}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "d-1";
    const EPOCH: u64 = 3;
    const NOW: u64 = 1_000_000;

    #[test]
    fn a_value_it_signed_passes_until_it_expires() {
        let key = SetupKey::mint();
        let value = key.sign(ID, EPOCH, NOW);
        assert!(key.verify(ID, EPOCH, &value, NOW));
        assert!(key.verify(ID, EPOCH, &value, NOW + TTL_SECS - 1));
    }

    #[test]
    fn a_value_whose_mac_does_not_match_is_refused() {
        let key = SetupKey::mint();
        let value = key.sign(ID, EPOCH, NOW);
        let (head, mac) = value
            .rsplit_once('.')
            .expect("a signed value ends with its MAC");
        let flipped: String = mac
            .chars()
            .map(|c| if c == '0' { '1' } else { '0' })
            .collect();
        let changed = format!("{head}.{flipped}");
        assert!(!key.verify(ID, EPOCH, &changed, NOW), "a changed MAC");
        let other_key = SetupKey::mint();
        assert!(!other_key.verify(ID, EPOCH, &value, NOW), "another key");
        assert!(!key.verify("d-2", EPOCH, &value, NOW), "another daemon id");
    }

    #[test]
    fn a_value_of_another_epoch_is_refused() {
        let key = SetupKey::mint();
        let value = key.sign(ID, EPOCH, NOW);
        assert!(!key.verify(ID, EPOCH + 1, &value, NOW));
    }

    #[test]
    fn an_expired_value_is_refused() {
        let key = SetupKey::mint();
        let value = key.sign(ID, EPOCH, NOW);
        assert!(
            !key.verify(ID, EPOCH, &value, NOW + TTL_SECS),
            "exp equals now"
        );
        assert!(
            !key.verify(ID, EPOCH, &value, NOW + TTL_SECS + 1),
            "exp before now"
        );
    }

    #[test]
    fn a_cookie_over_https_is_secure_for_the_whole_site_and_two_hours() {
        let line = set_cookie_value("ralphy_setup_d-1", "v", true);
        let attrs: Vec<&str> = line.split("; ").collect();
        for want in [
            "HttpOnly",
            "SameSite=Strict",
            "Path=/",
            "Max-Age=7200",
            "Secure",
        ] {
            assert!(attrs.contains(&want), "{want} in {line}");
        }
        let plain = set_cookie_value("ralphy_setup_d-1", "v", false);
        assert!(!plain.contains("Secure"), "{plain}");
    }
}
