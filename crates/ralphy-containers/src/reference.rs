//! The name of an image, as `[host[:port]/]path[:tag][@digest]` (ADR-0105 D15).

const LONGEST: usize = 255;
const LONGEST_TAG: usize = 128;

/// A name that fits the grammar, so it is one argument of a program and never an option
/// of it. A user name and a password in an address do not fit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageReference(String);

impl ImageReference {
    pub fn parse(text: &str) -> Option<Self> {
        let (named, digest) = match text.split_once('@') {
            Some((named, digest)) => (named, Some(digest)),
            None => (text, None),
        };
        let path_at = named.rfind('/').map_or(0, |at| at + 1);
        let tag_at = named.get(path_at..)?.find(':').map(|at| at + path_at);
        let (name, tag) = match tag_at {
            Some(at) => (named.get(..at)?, named.get(at + 1..)),
            None => (named, None),
        };
        let fits = name.len() <= LONGEST
            && is_name(name)
            && tag.is_none_or(is_tag)
            && digest.is_none_or(is_digest);
        fits.then(|| Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn is_name(name: &str) -> bool {
    let (host, path) = match name.split_once('/') {
        Some((first, rest)) if is_host_part(first) => (Some(first), rest),
        _ => (None, name),
    };
    // 64 hex digits alone are an ID, and no engine pulls one.
    let is_id = name.len() == 64 && is_hex(name);
    !is_id && host.is_none_or(is_host) && path.split('/').all(is_component)
}

/// The first part is a host when no part of a path could be it.
fn is_host_part(first: &str) -> bool {
    first == "localhost"
        || first.contains(['.', ':'])
        || first.bytes().any(|byte| byte.is_ascii_uppercase())
}

fn is_host(host: &str) -> bool {
    let (name, port) = match host.split_once(':') {
        Some((name, port)) => (name, Some(port)),
        None => (host, None),
    };
    let is_label = |label: &str| {
        let inner = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-';
        !label.is_empty()
            && label.bytes().all(inner)
            && !label.starts_with('-')
            && !label.ends_with('-')
    };
    name.split('.').all(is_label)
        && port.is_none_or(|port| port.parse::<u16>().is_ok_and(|n| n > 0))
}

/// Small letters and digits, with `.`, `_`, `__` or any number of `-` between them.
fn is_component(part: &str) -> bool {
    let is_word = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
    let ends = [part.bytes().next(), part.bytes().next_back()];
    let mut between = part.split(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit());
    ends.into_iter().all(|end| end.is_some_and(is_word))
        && between
            .all(|gap| ["", ".", "_", "__"].contains(&gap) || gap.bytes().all(|byte| byte == b'-'))
}

fn is_tag(tag: &str) -> bool {
    let is_word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    let mut bytes = tag.bytes();
    tag.len() <= LONGEST_TAG
        && bytes.next().is_some_and(is_word)
        && bytes.all(|byte| is_word(byte) || matches!(byte, b'.' | b'-'))
}

fn is_digest(digest: &str) -> bool {
    let (algorithm, value) = digest.split_once(':').unwrap_or_default();
    let length = match algorithm {
        "sha256" => 64,
        "sha512" => 128,
        _ => return false,
    };
    value.len() == length && is_hex(value)
}

fn is_hex(text: &str) -> bool {
    text.bytes()
        .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_name_of_an_image_is_a_reference() {
        let hex = "0f".repeat(32);
        let long = "a".repeat(255);
        for name in [
            "alpine",
            "node:22-slim",
            "ghcr.io/owner/app_x/a__b:v1.0",
            "localhost:5000/a--b",
            "localhost/check",
            "Registry/app",
            &format!("alpine@sha256:{hex}"),
            &format!("mcr.example.com/a:b@sha256:{hex}"),
            &long,
        ] {
            assert!(ImageReference::parse(name).is_some(), "{name}");
        }
        for name in [
            "",
            "-a",
            "--all-tags",
            "a b",
            "a;b",
            "A",
            "a/",
            "/a",
            "a//b",
            "a___b",
            "a._b",
            "a-",
            "a:",
            "a:-b",
            "a:b:c",
            "a@b",
            "https://ghcr.io/a",
            "user:pass@ghcr.io/a",
            "user:pass/a",
            "ghcr.io:0/a",
            "-h.io/a",
            "é",
            "a\n",
            &hex,
            &format!("a@sha256:{hex}0"),
            &format!("a@md5:{hex}"),
            &format!("a:{}", "b".repeat(129)),
            &format!("{long}a"),
        ] {
            assert_eq!(ImageReference::parse(name), None, "{name}");
        }
    }
}
