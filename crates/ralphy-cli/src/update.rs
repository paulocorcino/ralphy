//! `ralphy update` — what is published, and where this build stands against it
//! (ADR-0056 §8).
//!
//! The read lives in `ralphy-release`; this module is the operator's view of it.
//! Nothing here reports a version the binary did not embed: `RALPHY_VERSION` is
//! the git-published string, and a build that has moved past its tag says so
//! rather than offering itself an update.

pub(crate) mod apply;
mod handoff;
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

#[derive(Args, Debug)]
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
            take(&gap[0])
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

/// What a taken release left on disk.
struct Installed {
    /// The path the new binary now occupies — this executable's path.
    dest: PathBuf,
    /// Where the previous binary was moved, when there was one.
    parked: Option<PathBuf>,
}

/// Take `release`: download it, refuse it unless it matches the published
/// checksum, and put it where this binary is (ADR-0056 §8). `say` receives each
/// line of progress, so the terminal and the hand-over report the same steps.
fn install_release(release: &Release, say: &mut dyn FnMut(&str)) -> Result<Installed> {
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

    let staging = std::env::temp_dir().join(format!("ralphy-update-{}", std::process::id()));
    // the scratch directory may be gone
    if let Err(rm_err) = std::fs::remove_dir_all(&staging) {
        tracing::debug!(
            "could not remove the directory {}: {rm_err}",
            staging.display()
        );
    }
    let staged = apply::unpack(&bytes, &archive.name, &staging)?;

    let dest = ralphy_proc_util::exe::running_exe()?;
    // The same primitive `ralphy install` places through, so both replace a
    // running image the same way.
    let parked = crate::install::replace_binary(&dest, &staged)?;
    if let (Some(from), Some(to)) = (staged.parent(), dest.parent()) {
        crate::install::place_companions(from, to)?;
    }
    // the scratch directory may be gone
    if let Err(rm_err) = std::fs::remove_dir_all(&staging) {
        tracing::debug!(
            "could not remove the directory {}: {rm_err}",
            staging.display()
        );
    }
    say(&format!("replaced {}", dest.display()));
    Ok(Installed { dest, parked })
}

/// Take `release` from a terminal, then restart the daemon if one is running.
fn take(release: &Release) -> Result<()> {
    outln!();
    let Installed { dest, parked } = install_release(release, &mut |line| outln!("{line}"))?;
    if let Some(parked) = parked {
        // On Windows the parked file is the image this very process is running
        // from, so it cannot go until the next run. Removing it is best-effort
        // by nature, never a failure of the update.
        if std::fs::remove_file(&parked).is_err() {
            outln!("the previous binary is parked at {}", parked.display());
        }
    }

    // `dest`, not a fresh `current_exe()`: on Linux that reads /proc/self/exe,
    // which follows the rename `replace_binary` performed and the unlink above,
    // so it would name `ralphy.old (deleted)` — and the old daemon has already
    // been killed by the time the spawn fails.
    match crate::daemon::restart::restart_if_running(&dest) {
        Ok(true) => outln!("restarted the daemon on the new build"),
        Ok(false) => outln!("no daemon was running"),
        // The binary is already replaced; a daemon that would not come back is
        // worth reporting loudly, but it does not un-take the release.
        Err(e) => outln!("the daemon did not restart: {e:#}"),
    }
    crate::install::put_on_path_after_update(&dest);
    outln!("now on {}", release.tag_name);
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
        let err = take(&release("v0.1.0-rc.21", "2026-09-08T10:00:00Z"))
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
