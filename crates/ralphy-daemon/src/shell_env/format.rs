//! The private text format of `ralphy daemon shell-env`: one JSON object of name to
//! value between two marker lines. A profile may print other text around it.

use std::collections::BTreeMap;
use std::io::Write;

use anyhow::{bail, Context, Result};

const BEGIN: &str = "RALPHY_SHELL_ENV_BEGIN";
const END: &str = "RALPHY_SHELL_ENV_END";

/// Write the environment of this process to `out`; a name or value that is not
/// Unicode is left out.
pub fn print_env(out: &mut impl Write) -> Result<()> {
    write_env(out, std::env::vars_os().filter_map(unicode_pair))
}

type OsPair = (std::ffi::OsString, std::ffi::OsString);

fn unicode_pair((name, value): OsPair) -> Option<(String, String)> {
    Some((name.into_string().ok()?, value.into_string().ok()?))
}

fn write_env(out: &mut impl Write, vars: impl Iterator<Item = (String, String)>) -> Result<()> {
    let map: BTreeMap<String, String> = vars.collect();
    let json = serde_json::to_string(&map).context("encode the environment")?;
    writeln!(out, "{BEGIN}\n{json}\n{END}").context("write the environment")?;
    out.flush().context("flush the environment")
}

/// Read the names and values between the markers of `stdout`; text before the
/// begin marker and after the end marker is ignored.
pub fn parse_env(stdout: &str) -> Result<Vec<(String, String)>> {
    let mut lines = stdout.lines().map(str::trim_end);
    if !lines.any(|line| line == BEGIN) {
        bail!("the shell did not print the begin marker");
    }
    let json = lines.next().context("the shell printed no environment")?;
    if lines.next() != Some(END) {
        bail!("the shell did not print the end marker");
    }
    let map: BTreeMap<String, String> =
        serde_json::from_str(json).context("the environment between the markers is not valid")?;
    Ok(map.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn printed(vars: &[(&str, &str)]) -> String {
        let vars = vars.iter().map(|(n, v)| ((*n).to_owned(), (*v).to_owned()));
        let mut out = Vec::new();
        write_env(&mut out, vars).expect("write to a Vec");
        String::from_utf8(out).expect("the output is text")
    }

    #[test]
    fn the_printed_env_parses_back() {
        let text = printed(&[
            ("PATH", "/bin:/usr/bin"),
            ("MULTI", "one\ntwo \"q\""),
            ("E", ""),
        ]);
        let got = parse_env(&text).expect("parses");
        let want = [
            ("E", ""),
            ("MULTI", "one\ntwo \"q\""),
            ("PATH", "/bin:/usr/bin"),
        ];
        assert_eq!(got, want.map(|(n, v)| (n.to_owned(), v.to_owned())));

        let mut real = Vec::new();
        print_env(&mut real).expect("prints");
        let real = parse_env(&String::from_utf8(real).expect("text")).expect("parses");
        let expected: Vec<_> = std::env::vars()
            .collect::<BTreeMap<_, _>>()
            .into_iter()
            .collect();
        assert_eq!(real, expected);
    }

    #[test]
    fn a_profile_banner_does_not_break_the_result() {
        let text = format!(
            "Welcome back\n{}last login: today\n",
            printed(&[("A", "1")])
        );
        assert_eq!(
            parse_env(&text).expect("parses"),
            [("A".to_owned(), "1".to_owned())]
        );
    }

    #[test]
    fn a_missing_end_marker_is_an_error() {
        let text = printed(&[("A", "1")]).replace(END, "");
        assert!(parse_env(&text).is_err());
        assert!(parse_env("nothing here").is_err());
    }
}
