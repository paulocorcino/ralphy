//! `ralphy update` — what is published, and where this build stands against it
//! (ADR-0056 §8).
//!
//! The read lives in `ralphy-release`; this module is the operator's view of it.
//! Nothing here reports a version the binary did not embed: `RALPHY_VERSION` is
//! the git-published string, and a build that has moved past its tag says so
//! rather than offering itself an update.

pub(crate) mod apply;
pub(crate) mod checklist;
mod hand_over;
mod handoff;
mod log;
mod staged;
mod take_place;
// The peers only a Windows host reaches through `wsl.exe`; the pure parts are
// tested everywhere.
#[cfg(any(windows, test))]
mod wsl;

use crate::WRITE_TO_STRING;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{anyhow, bail, Context, Result};
use clap::builder::{PossibleValuesParser, TypedValueParser};
use clap::Args;
use ralphy_release::fetch::{self, RefreshOpts};
use ralphy_release::{standing, Build, Channel, Release, Standing};
use staged::Staged;

#[derive(Args, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one independent flag of `ralphy update`, not a state"
)]
pub(crate) struct UpdateArgs {
    /// Only show what is published; change nothing.
    #[arg(long)]
    pub(crate) check: bool,

    /// Which releases to follow: `rc` (includes release candidates; the default
    /// for now) or `stable`.
    #[arg(long, default_value = "rc", value_parser = channel_parser(), ignore_case = true)]
    pub(crate) channel: Channel,

    /// Check online now, even when the saved answer is recent.
    #[arg(long)]
    pub(crate) force: bool,

    /// Take over from the daemon with this pid: the ADE started this
    /// update, and the daemon shuts down when the new binary is in place.
    #[arg(long, value_name = "PID", hide = true)]
    pub(crate) handoff: Option<u32>,

    /// Put this binary in place of the one at this path and start the daemon again. The
    /// update of another version runs it, so it changes only by addition.
    #[arg(long, value_name = "PATH", hide = true)]
    pub(crate) apply: Option<PathBuf>,

    /// Print, as one line of JSON, what another computer must know before it updates this one.
    #[arg(long, hide = true)]
    pub(crate) checklist: bool,

    /// Put this binary, the part file beside the installed one, in its place.
    #[arg(long, hide = true)]
    pub(crate) take_place: bool,

    /// Print the record of the last update of this computer as one line of JSON.
    #[arg(long, hide = true)]
    pub(crate) last: bool,

    /// With `--apply`: wait for the daemon with this pid to stop by itself.
    #[arg(long, value_name = "PID", hide = true, requires = "apply")]
    pub(crate) after: Option<u32>,

    /// Do not ask before closing the open consoles of the daemon.
    #[arg(long)]
    pub(crate) yes: bool,
}

/// The channels `--help` lists, read into a [`Channel`] when the line is parsed.
fn channel_parser() -> impl TypedValueParser<Value = Channel> {
    PossibleValuesParser::new(["rc", "stable"]).try_map(|name| name.parse::<Channel>())
}

pub(crate) fn run(args: &UpdateArgs) -> Result<ExitCode> {
    let channel = args.channel;
    if args.checklist {
        return checklist::print().map(|()| ExitCode::SUCCESS);
    }
    if args.last {
        return take_place::print_last().map(|()| ExitCode::SUCCESS);
    }
    if args.take_place {
        return take_place::run(channel).map(|()| ExitCode::SUCCESS);
    }
    if let Some(dest) = &args.apply {
        return hand_over::run(dest, args.after, channel);
    }
    if let Some(daemon_pid) = args.handoff {
        return handoff::run(daemon_pid, channel, args.force);
    }
    report_and_take(args, channel).map(|()| ExitCode::SUCCESS)
}

/// Report where this build stands on `channel`, and take the next release
/// unless `--check` or the operator says no.
fn report_and_take(args: &UpdateArgs, channel: Channel) -> Result<()> {
    let (build, standing) = read_standing(channel, args.force)?;
    out!("{}", report(&build, channel, &standing));

    match standing {
        Standing::Behind(gap) if !args.check => {
            // Before the download, so a "no" costs nothing.
            if !crate::daemon::confirm::confirm_recorded_daemon(args.yes)? {
                return Ok(());
            }
            gap.first().map_or(Ok(()), |release| take(release, channel))
        }
        Standing::Behind(_) | Standing::Level | Standing::Ahead | Standing::Unknown => Ok(()),
    }
}

/// This build, and where it stands against what is published on `channel`.
fn read_standing(channel: Channel, force: bool) -> Result<(Build, Standing)> {
    let build = Build::parse(env!("RALPHY_VERSION"));
    let cache = ralphy_release::cache_file()
        .ok_or_else(|| anyhow!("no home directory to hold the release cache"))?;
    let opts = RefreshOpts {
        force,
        ..RefreshOpts::new(&cache)
    };
    // Best-effort by construction: a failed fetch leaves the prior cache alone,
    // so the report below is "what we last knew" rather than an error.
    fetch::refresh_if_stale(&opts);
    let releases = fetch::load(&cache);
    let standing = standing(&build, &releases, channel);
    Ok((build, standing))
}

/// Download `release`, refuse it unless it matches the published checksum, and unpack it next
/// to this binary (ADR-0056 §8). `say` receives each line of progress.
fn stage_release(release: &Release, say: &mut dyn FnMut(&str)) -> Result<Staged> {
    let Some(target) = apply::host_target() else {
        bail!(
            "no release is published for {}/{}",
            std::env::consts::OS,
            std::env::consts::ARCH
        );
    };
    let Some((archive, checksum)) = release.archive_for(target) else {
        bail!(
            "{} publishes no {target} archive with a checksum",
            release.tag_name
        );
    };

    say(&format!("taking {} ({})", release.tag_name, archive.name));
    let bytes = apply::download(&archive.browser_download_url, Some(archive.size))?;
    // No size for the checksum: it is one short line, and the unsized cap covers it.
    let sums = apply::download(&checksum.browser_download_url, None)?;
    let expected = apply::parse_checksum(&String::from_utf8_lossy(&sums))
        .with_context(|| format!("reading {}", checksum.name))?;
    apply::verify(&bytes, &expected)?;
    say("checksum ok");

    let dest = ralphy_proc_util::exe::running_exe()?;
    let program = apply::unpack(&bytes, &archive.name, &staged::empty_folder(&dest)?)?;
    Ok(Staged { program, dest })
}

/// Take `release` from a terminal: the new binary does the rest, also when this terminal
/// closes, and this process shows what it does.
fn take(release: &Release, channel: Channel) -> Result<()> {
    outln!();
    let store = ralphy_daemon::auth::store_dir()?;
    staged::refuse_a_second(&store)?;
    let staged = stage_release(release, &mut |line| outln!("{line}"))?;
    let mut hand_over = staged.start(&store, channel, None)?;
    hand_over.follow(staged::Until::TheResult, &mut |line| outln!("{line}"))?;
    crate::install::put_on_path_after_update(&staged.dest);
    Ok(())
}

/// Render the whole report. Pure, so the wording is testable without a network,
/// a cache, or a binary of a particular version.
fn report(build: &Build, channel: Channel, standing: &Standing) -> String {
    let mut out = format!("ralphy {} · channel {channel}\n", build.raw);
    match standing {
        Standing::Behind(gap) => {
            let plural = if gap.len() == 1 { "" } else { "s" };
            writeln!(out, "{} newer release{plural}, newest first:", gap.len())
                .expect(WRITE_TO_STRING);
            for release in gap {
                writeln!(out, "  {:<16} {}", release.tag_name, published(release))
                    .expect(WRITE_TO_STRING);
            }
        }
        Standing::Level => out.push_str("up to date\n"),
        Standing::Ahead => {
            out.push_str("a development build, ahead of its tag — nothing to take");
            match build.tag.as_deref() {
                Some(tag) => writeln!(out, " (tagged {tag})").expect(WRITE_TO_STRING),
                None => out.push('\n'),
            }
        }
        Standing::Unknown => {
            out.push_str("nothing to compare against");
            if fetch::offline_env() {
                out.push_str(" (RALPHY_RELEASE_OFFLINE=1)");
            }
            out.push('\n');
        }
    }
    out
}

/// The publication date, day-precision — the timestamp's time half says nothing
/// an operator acts on.
fn published(release: &Release) -> &str {
    release
        .published_at
        .as_deref()
        .and_then(|ts| ts.split('T').next())
        .unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, published: &str) -> Release {
        Release {
            tag_name: tag.to_owned(),
            name: None,
            published_at: Some(published.to_owned()),
            html_url: format!("https://example.invalid/{tag}"),
            prerelease: true,
            draft: false,
            body: None,
            assets: Vec::new(),
        }
    }

    fn asset(name: &str) -> ralphy_release::Asset {
        ralphy_release::Asset {
            name: name.to_owned(),
            browser_download_url: format!("https://example.invalid/{name}"),
            size: 0,
        }
    }

    fn gap() -> Standing {
        Standing::Behind(vec![
            release("v0.1.0-rc.21", "2026-09-08T10:00:00Z"),
            release("v0.1.0-rc.20", "2026-09-07T10:00:00Z"),
        ])
    }

    #[test]
    fn an_unknown_channel_is_refused_by_name() {
        let argv = ["ralphy", "update", "--check", "--channel", "nightly"];
        let err = crate::cli::command()
            .try_get_matches_from(argv)
            .expect_err("nightly is not a channel");
        assert!(
            err.to_string().contains("nightly") && err.to_string().contains("stable"),
            "the refusal must name what was asked for: {err}"
        );
    }

    #[test]
    fn a_channel_is_read_in_any_case() {
        let argv = ["ralphy", "update", "--check", "--channel", "Stable"];
        let matches = crate::cli::command()
            .try_get_matches_from(argv)
            .expect("Stable is the channel stable");
        let update = matches
            .subcommand_matches("update")
            .expect("the update subcommand");
        assert_eq!(update.get_one::<Channel>("channel"), Some(&Channel::Stable));
    }

    #[test]
    fn the_whole_gap_is_reported_newest_first_by_day() {
        let text = report(&Build::parse("v0.1.0-rc19"), Channel::Rc, &gap());
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "ralphy v0.1.0-rc19 · channel rc");
        assert_eq!(lines[1], "2 newer releases, newest first:");
        assert!(lines[2].starts_with("  v0.1.0-rc.21"), "{:?}", lines[2]);
        assert!(lines[2].ends_with(" 2026-09-08"), "{:?}", lines[2]);
        assert!(lines[3].starts_with("  v0.1.0-rc.20"), "{:?}", lines[3]);
    }

    #[test]
    fn a_release_with_no_archive_for_this_host_is_refused_by_name() {
        // A tag published before this platform was built for: the refusal must
        // name what is missing rather than download something else.
        let err = take(
            &release("v0.1.0-rc.21", "2026-09-08T10:00:00Z"),
            Channel::Rc,
        )
        .expect_err("a release with no assets cannot be taken");
        assert!(err.to_string().contains("v0.1.0-rc.21"), "{err}");
        assert!(err.to_string().contains("archive"), "{err}");
    }

    #[test]
    fn an_archive_is_only_taken_with_its_checksum() {
        let target = apply::host_target().expect("a published host");
        let mut r = release("v0.1.0-rc.21", "2026-09-08T10:00:00Z");
        let archive = format!("ralphy-v0.1.0-rc.21-{target}.tar.gz");
        r.assets = vec![asset(&archive)];
        assert!(
            r.archive_for(target).is_none(),
            "an archive with no published checksum is not takeable"
        );

        r.assets.push(asset(&format!("{archive}.sha256")));
        let (found, sum) = r.archive_for(target).expect("archive and checksum");
        assert_eq!(found.name, archive);
        assert_eq!(sum.name, format!("{archive}.sha256"));
    }

    #[test]
    fn a_development_build_is_told_its_tag_not_offered_a_release() {
        let build = Build::parse("v0.1.0-rc19-18-gb2cc208");
        let text = report(&build, Channel::Rc, &Standing::Ahead);
        assert!(text.contains("development build"));
        assert!(
            text.contains("(tagged v0.1.0-rc19)"),
            "the operator's own tag spelling, not the normalized one: {text}"
        );
    }

    #[test]
    fn being_level_says_so_in_one_line() {
        let text = report(&Build::parse("v0.1.0-rc19"), Channel::Rc, &Standing::Level);
        assert_eq!(text.lines().count(), 2);
        assert!(text.ends_with("up to date\n"));
    }
}
