//! The line of a new peer key in the keys file of a host: the old line, options
//! included, with the new key in the place of the old one. The operator can have
//! limited the old key there (`from=`, `restrict`, `command=`), and the new key
//! gets the same limits.

/// One line of `new_line`'s key for each line that `text` has of the key `old`; the
/// plain `new_line` when it has none.
pub(super) fn like_the_old_ones(text: &str, old: Option<&str>, new_line: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for options in text.lines().filter_map(|line| options_of(line, old?)) {
        let line = format!("{options}{new_line}\n");
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
    if lines.is_empty() {
        lines.push(format!("{new_line}\n"));
    }
    lines.concat()
}

/// What `line` has before the type of its key, when the body of this key is `body`.
fn options_of<'a>(line: &'a str, body: &str) -> Option<&'a str> {
    let line = line.trim_start();
    if line.starts_with('#') {
        return None;
    }
    let is_the_key = |rest: &str| rest.split_whitespace().nth(1) == Some(body);
    if is_the_key(line) {
        return Some("");
    }
    let (options, rest) = line.split_at(end_of_options(line));
    let space = rest.len() - rest.trim_start().len();
    is_the_key(rest).then(|| line.split_at(options.len() + space).0)
}

/// Where the first field of `line` ends, as `sshd` reads it: a space inside quotes is
/// part of the field, and `\"` is not a quote.
fn end_of_options(line: &str) -> usize {
    let mut quoted = false;
    let mut before = None;
    for (at, c) in line.char_indices() {
        match c {
            '"' if before != Some('\\') => quoted = !quoted,
            ' ' | '\t' if !quoted => return at,
            _ => {}
        }
        before = Some(c);
    }
    line.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: &str = "ssh-ed25519 NEW1 ralphy";

    #[test]
    fn each_old_line_gives_a_new_one() {
        let limited =
            r#"from="10.0.0.0/8,!10.0.0.7",restrict,command="echo \" ssh-ed25519 BODY\"""#;
        let text = format!(
            "# ssh-ed25519 BODY off\r\n{limited} \tssh-ed25519 BODY old\r\n\
             restrict ssh-ed25519 BODY2 other\r\nssh-rsa MINE ssh-ed25519 BODY\r\n\
             ssh-ed25519 BODY old\r\n  ssh-ed25519 BODY again\r\n"
        );
        assert_eq!(
            like_the_old_ones(&text, Some("BODY"), PLAIN),
            format!("{limited} \t{PLAIN}\n{PLAIN}\n")
        );
        for (text, old) in [
            (text.as_str(), Some("BOD")),
            ("", Some("BODY")),
            (&text, None),
        ] {
            assert_eq!(like_the_old_ones(text, old, PLAIN), format!("{PLAIN}\n"));
        }
    }
}
