//! `llms.txt`, the guide `ralphy guide` prints: its shape, its size, and that
//! it names every visible command and links only to files that exist.

use std::path::Path;

use crate::guide::GUIDE;

/// Every visible command under the root, as its path (`vault run`) and its
/// clap command. `help` and hidden commands are left out.
pub(super) fn visible_commands() -> Vec<(String, clap::Command)> {
    fn walk(cmd: &clap::Command, path: &str, out: &mut Vec<(String, clap::Command)>) {
        for sub in cmd.get_subcommands() {
            if sub.is_hide_set() || sub.get_name() == "help" {
                continue;
            }
            let path = format!("{path} {}", sub.get_name()).trim().to_owned();
            out.push((path.clone(), sub.clone()));
            walk(sub, &path, out);
        }
    }
    let mut root = super::command();
    root.build();
    let mut out = Vec::new();
    walk(&root, "", &mut out);
    out
}

/// The lines of `text` outside fenced code blocks.
fn prose_lines(text: &str) -> Vec<&str> {
    let mut in_code = false;
    let mut lines = Vec::new();
    for line in text.lines() {
        if line.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if !in_code {
            lines.push(line);
        }
    }
    lines
}

/// The `(title, target)` of a list line `- [title](target)` or
/// `- [title](target): note`.
fn link_line(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix("- [")?;
    let (title, rest) = rest.split_once("](")?;
    let (target, _) = rest.split_once(')')?;
    Some((title, target))
}

/// llmstxt.org: one H1 first, then a blockquote; under each H2 only a short
/// summary and a list of links. The guide itself is under H3, before the
/// first H2.
#[test]
fn llms_txt_follows_the_llmstxt_order() {
    let lines: Vec<&str> = prose_lines(GUIDE)
        .into_iter()
        .filter(|l| !l.trim().is_empty())
        .collect();
    assert_eq!(lines.first(), Some(&"# Ralphy"), "the first line is the H1");
    assert!(
        lines.get(1).is_some_and(|l| l.starts_with("> ")),
        "a blockquote follows the H1"
    );
    let h1 = lines.iter().filter(|l| l.starts_with("# ")).count();
    assert_eq!(h1, 1, "one H1");
    let first_h2 = lines
        .iter()
        .position(|l| l.starts_with("## "))
        .expect("the guide has H2 sections of links");
    let (_, link_part) = GUIDE.split_once("\n## ").expect("an H2");
    assert!(
        !link_part.contains("```"),
        "no code block after the first H2"
    );
    let mut links_started = false;
    for line in &lines[first_h2..] {
        if line.starts_with("## ") {
            links_started = false;
            continue;
        }
        assert!(!line.starts_with('#'), "only H2 after the first H2: {line}");
        match link_line(line) {
            Some(_) => links_started = true,
            None => assert!(
                !links_started && !line.starts_with('-'),
                "under an H2, a summary and then only links: {line}"
            ),
        }
    }
}

/// An agent reads the whole guide at once, so its size is a cost in tokens.
#[test]
fn llms_txt_is_at_most_16_kb() {
    assert!(
        GUIDE.len() <= 16 * 1024,
        "llms.txt has {} bytes",
        GUIDE.len()
    );
}

#[test]
fn llms_txt_names_every_visible_command() {
    let named = |path: &str| {
        let needle = format!("ralphy {path}");
        GUIDE.match_indices(&needle).any(|(at, _)| {
            let next = GUIDE
                .get(at + needle.len()..)
                .and_then(|s| s.chars().next());
            !next.is_some_and(|c| c.is_ascii_alphanumeric() || c == '-')
        })
    };
    let missing: Vec<String> = visible_commands()
        .into_iter()
        .map(|(path, _)| path)
        .filter(|path| !named(path))
        .collect();
    assert!(missing.is_empty(), "llms.txt does not name: {missing:?}");
}

#[test]
fn every_relative_link_of_llms_txt_is_a_file_in_docs() {
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    let mut links = 0;
    let mut broken = Vec::new();
    for line in prose_lines(GUIDE) {
        let Some((_, target)) = link_line(line) else {
            continue;
        };
        if target.contains("://") {
            continue;
        }
        links += 1;
        if target.contains("..") || !docs.join(target).is_file() {
            broken.push(target.to_owned());
        }
    }
    assert!(links > 0, "llms.txt links to the user guides");
    assert!(broken.is_empty(), "links to no file in docs/: {broken:?}");
}

#[test]
fn llms_txt_cites_no_adr() {
    let cites = regex::Regex::new(r"ADR-\d|docs/adr").expect("a valid regex literal");
    let found: Vec<&str> = GUIDE.lines().filter(|l| cites.is_match(l)).collect();
    assert!(found.is_empty(), "llms.txt cites an ADR: {found:?}");
}

/// The line that sends an agent to the guide is in both `-h` and `--help`.
#[test]
fn both_helps_of_ralphy_name_the_guide() {
    let mut cmd = super::command();
    let short = cmd.render_help().to_string();
    let long = cmd.render_long_help().to_string();
    for help in [short, long] {
        assert!(help.contains("`ralphy guide`"), "{help}");
    }
}
