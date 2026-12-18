//! The refusal of a batch command line that cmd.exe would not read as text.

use std::ffi::{OsStr, OsString};

/// Whether Windows may start `program` through cmd.exe: true unless its
/// extension is `exe` or `com`. A bare name counts, because `portable-pty`
/// searches `PATHEXT` and can turn `gemini` into `gemini.cmd`.
pub(crate) fn may_run_through_cmd(program: &OsStr) -> bool {
    let program = program.to_string_lossy();
    let file = program.rsplit(['/', '\\']).next().unwrap_or(&program);
    match file.rsplit_once('.') {
        Some((_, ext)) => !ext.eq_ignore_ascii_case("exe") && !ext.eq_ignore_ascii_case("com"),
        None => true,
    }
}

// `portable-pty` 0.9 quotes an argument only when it is empty or holds a space,
// tab, `\n`, `\x0b` or `"`, and it escapes `"` as `\"`. cmd.exe re-reads the
// whole line of a batch program (and its `%*`) with its own rules: `%` (and `!`
// with delayed expansion) expands even inside quotes, `\"` is not an escape so
// it breaks quote pairing, and `& | < > ^ ( )` are text only inside quotes.
// Windows starts a batch program as `cmd.exe /c <line>`, and `/c` keeps the
// quotes of a quoted program path only when they are the line's only two quotes
// and hold none of `& < > ( ) @ ^ |`; otherwise it removes the first and last
// quote of the line, and a quoted `&` becomes a command (measured on Windows 11
// 26200 with `tests/pty.rs`'s `.cmd` shim).
/// Why cmd.exe would not read `program` and `args` as text, once
/// `portable-pty` has written them into a command line.
pub(crate) fn batch_refusal(program: &OsStr, args: &[OsString]) -> Option<String> {
    let tokens = std::iter::once(program).chain(args.iter().map(OsString::as_os_str));
    if let Some((i, ch)) = tokens
        .enumerate()
        .find_map(|(i, arg)| cmd_hazard(arg).map(|ch| (i, ch)))
    {
        let token = match i {
            0 => "the program path".to_owned(),
            i => format!("argument {i}"),
        };
        return Some(format!(
            "{token} contains {ch:?}, which cmd.exe reads as a command character, not as text"
        ));
    }
    if !is_quoted(program) {
        return None;
    }
    if let Some(ch) = program
        .to_string_lossy()
        .chars()
        .find(|c| matches!(c, '&' | '<' | '>' | '(' | ')' | '@' | '^' | '|'))
    {
        return Some(format!(
            "the program path holds a space and {ch:?}, so cmd.exe removes its quotes"
        ));
    }
    let i = args.iter().position(|arg| is_quoted(arg))?;
    Some(format!(
        "the program path holds a space and argument {} is quoted, so cmd.exe removes \
         the outer quotes of the line",
        i + 1
    ))
}

/// Whether `portable-pty` writes `arg` between quotes.
fn is_quoted(arg: &OsStr) -> bool {
    let arg = arg.to_string_lossy();
    arg.is_empty()
        || arg
            .chars()
            .any(|c| matches!(c, ' ' | '\t' | '\n' | '\x0b' | '"'))
}

/// The first character of `arg` that cmd.exe would read as a command character
/// once `portable-pty` has written `arg` into a command line.
fn cmd_hazard(arg: &OsStr) -> Option<char> {
    if let Some(ch) = arg
        .to_string_lossy()
        .chars()
        .find(|c| matches!(c, '%' | '!' | '"' | '\r' | '\n'))
    {
        return Some(ch);
    }
    if is_quoted(arg) {
        return None;
    }
    arg.to_string_lossy()
        .chars()
        .find(|c| matches!(c, '&' | '|' | '<' | '>' | '^' | '(' | ')'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hazard(arg: &str) -> Option<char> {
        cmd_hazard(OsStr::new(arg))
    }

    fn through_cmd(program: &str) -> bool {
        may_run_through_cmd(OsStr::new(program))
    }

    #[test]
    fn cmd_hazard_names_the_first_character_cmd_would_read() {
        // (case, argument, expected hazard)
        let rows: [(&str, &str, Option<char>); 14] = [
            ("bare ampersand", "R&D", Some('&')),
            ("quoted ampersand", "R &D", None),
            ("percent even quoted", "a b%PATH%", Some('%')),
            ("exclamation even quoted", "a b!x!", Some('!')),
            ("double quote", "a\"b", Some('"')),
            ("line break", "a\r\nb", Some('\r')),
            ("bare pipe", "a|b", Some('|')),
            ("bare input redirect", "a<b", Some('<')),
            ("bare output redirect", "a>b", Some('>')),
            ("bare caret", "a^b", Some('^')),
            ("bare paren", "f(x)", Some('(')),
            ("quoted parens", r"C:\Program Files (x86)\x.json", None),
            (
                "plain path",
                r"C:\Dev\repo\.ralphy\runs\1\ralphy.settings.json",
                None,
            ),
            (
                "exec charter shape",
                "Read .ralphy/exec.md and follow it. Emit RALPHY_DONE_EXIT when finished.",
                None,
            ),
        ];
        for (case, arg, want) in rows {
            assert_eq!(hazard(arg), want, "{case}: {arg:?}");
        }
    }

    fn refusal(program: &str, args: &[&str]) -> Option<String> {
        let args: Vec<OsString> = args.iter().map(OsString::from).collect();
        batch_refusal(OsStr::new(program), &args)
    }

    #[test]
    fn batch_refusal_table() {
        // (name, program, args, text the refusal contains; "" = accepted)
        let rows: [(&str, &str, &[&str], &str); 6] = [
            (
                "arg index",
                r"C:\npm\x.cmd",
                &["ok", "R&D"],
                "argument 2 contains '&'",
            ),
            (
                "path",
                r"C:\R&D\x.cmd",
                &[],
                "the program path contains '&'",
            ),
            ("bare args", r"C:\a b\x.cmd", &["R", "--name", "wb-x-1"], ""),
            (
                "quoted arg",
                r"C:\a b\x.cmd",
                &["R", "a b"],
                "argument 2 is quoted",
            ),
            ("special", r"C:\Program Files (x86)\x.cmd", &[], "'('"),
            ("bare program", r"C:\npm\x.cmd", &["a b&c", r"C:\x y\"], ""),
        ];
        for (name, program, args, want) in rows {
            let got = refusal(program, args);
            if want.is_empty() {
                assert_eq!(got, None, "{name}");
            } else {
                let reason = got.unwrap_or_default();
                assert!(reason.contains(want), "{name}: {reason}");
            }
        }
    }

    #[test]
    fn may_run_through_cmd_for_batch_and_bare_names() {
        assert!(through_cmd("gemini.CMD"));
        assert!(through_cmd("x.bat"));
        assert!(through_cmd("gemini"));
        assert!(through_cmd(r"C:\tools.v2\gemini"));
    }

    #[test]
    fn may_run_through_cmd_not_for_native_programs() {
        assert!(!through_cmd(r"C:\x\cmd.exe"));
        assert!(!through_cmd("PWSH.EXE"));
        assert!(!through_cmd("tool.com"));
    }
}
