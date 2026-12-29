//! The order of two builds, and which version a computer sends to another one
//! (ADR-0067, amendment of 2026-12-29, V2 and V6).

use std::cmp::Ordering;

use crate::{Build, Release};

/// How a build stands against another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Older,
    Same,
    Newer,
    /// The two strings do not say which one is newer.
    Unknown,
}

/// How `build` stands against `other`. Two builds of one tag are ordered by
/// their number of commits. Equal counts of two different commits, and a build
/// with changes that no commit has, are not ordered.
pub fn order(build: &Build, other: &Build) -> Order {
    if build.raw == other.raw && !build.dirty {
        return Order::Same;
    }
    let (Some(a), Some(b)) = (&build.version, &other.version) else {
        return Order::Unknown;
    };
    match a.cmp(b).then(build.commits.cmp(&other.commits)) {
        Ordering::Less => Order::Older,
        Ordering::Greater => Order::Newer,
        Ordering::Equal if build.ahead || other.ahead => Order::Unknown,
        Ordering::Equal => Order::Same,
    }
}

/// What a computer sends to update another one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sent {
    /// Its own binary, of this version.
    OwnBinary(String),
    /// The archive of the release with this tag.
    Release(String),
}

impl Sent {
    pub fn version(&self) -> &str {
        match self {
            Sent::OwnBinary(version) | Sent::Release(version) => version,
        }
    }
}

/// What the computer that runs `build` sends to one with its own target, or
/// with another one. A development build has no archive of its own, so another
/// target gets `latest`; `None` when that is not known.
pub fn version_to_send(build: &Build, own_target: bool, latest: Option<&str>) -> Option<Sent> {
    if own_target {
        return Some(Sent::OwnBinary(build.raw.clone()));
    }
    let tag = match &build.tag {
        Some(tag) if !build.ahead => tag,
        _ => latest?,
    };
    Some(Sent::Release(tag.to_owned()))
}

/// The tag of the newest published release in `releases`.
pub fn newest_tag(releases: &[Release]) -> Option<&str> {
    releases
        .iter()
        .filter(|r| !r.draft)
        .filter_map(|r| r.version().map(|v| (v, r.tag_name.as_str())))
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, tag)| tag)
}

/// The release target of an OS and a processor, in the words of
/// `std::env::consts`; `None` when no release has an archive for it.
pub fn target_for(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("windows", "x86_64") => Some("windows-x64"),
        ("linux", "x86_64") => Some("linux-x64"),
        ("linux", "aarch64") => Some("linux-arm64"),
        ("macos", "x86_64") => Some("macos-x64"),
        ("macos", "aarch64") => Some("macos-arm64"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_builds_are_ordered_by_tag_then_by_commits() {
        use Order::{Newer, Older, Same, Unknown};
        for (a, b, want) in [
            ("v0.1.0-rc.50-909-gdf987df", "v0.1.0-rc.51", Older),
            ("v0.1.0-rc.51", "v0.1.0-rc.51-473-g2aebe49a9", Older),
            (
                "v0.1.0-rc.51-473-g2aebe49a9",
                "v0.1.0-rc.51-9-gabcdef1",
                Newer,
            ),
            ("v0.1.0-rc.51", "v0.1.0-rc.51", Same),
            ("v0.1.0-rc.51-4-gaaaaaaa", "v0.1.0-rc.51-4-gaaaaaaa", Same),
            (
                "v0.1.0-rc.51-4-gaaaaaaa",
                "v0.1.0-rc.51-4-gbbbbbbb",
                Unknown,
            ),
            ("v0.1.0-rc.51-dirty", "v0.1.0-rc.51-dirty", Unknown),
            ("v0.1.0-rc.51-dirty", "v0.1.0-rc.51", Unknown),
            ("2aebe49a9", "v0.1.0-rc.51", Unknown),
            ("2aebe49a9", "2aebe49a9", Same),
        ] {
            assert_eq!(order(&Build::parse(a), &Build::parse(b)), want, "{a} {b}");
        }
    }
}
