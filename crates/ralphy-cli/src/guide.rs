//! `ralphy guide`: prints `llms.txt`, the guide for an agent that runs `ralphy`.
//! The file is compiled in, so the text matches the installed version and the
//! command needs no repo, no settings and no network.

/// The text of `llms.txt` at the root of the repo.
pub(crate) const GUIDE: &str = include_str!("../../../llms.txt");

pub(crate) fn run() {
    out!("{GUIDE}");
}
