//! Claude authentication and usage-limit detection: signals recovered from
//! `claude` stdout and session transcripts that the process exit code alone
//! can't distinguish (auth failures vs usage limits vs a genuine stall).

use jiff::civil::{Time, Weekday};
use jiff::ZonedDateTime;
use ralphy_core::ResetAt;

/// The actionable message surfaced when a run hits a Claude Code authentication
/// failure — the account is signed out or has never been logged in.
pub(crate) const CLAUDE_AUTH_ERROR_MSG: &str =
    "Claude Code is not authenticated — run `claude login` and retry";

/// Return `true` when `text` shows a Claude Code authentication failure.
/// A logged-out headless `claude -p` prints `Not logged in · Please run /login`
/// on stdout and exits with code 1 (verified against CLI v2.1.170), so without
/// this the failure masquerades as a generic "no plan" (planning) or
/// `Outcome::Stuck` (headless execution) — both of which hide the real cause.
/// The line is a `-p`-only signal: an *interactive* logged-out session instead
/// renders the onboarding/login TUI and stalls, so the live path detects auth
/// failure only when it surfaces in the transcript (mid-session revocation).
/// That gap is benign because `plan` runs headless first and bails here before
/// `execute` is ever reached.
///
/// Detection is per-line and skips `user`/`assistant` transcript records. In
/// `--output-format stream-json` (the plan path) the log carries `tool_result`
/// records whose content is *the files the agent read* — and this adapter's own
/// source documents the `Not logged in · Please run /login` string, so a naive
/// whole-text scan self-triggers the moment a "repo diagnosis" plan reads
/// `lib.rs`. The genuine signal is never a `user`/`assistant` record: it is a
/// CLI-level message (plain text in default `-p`, a `system`/`result` record in
/// stream-json) emitted before the model loop runs. Plain output has no JSON
/// envelope, so its lines are scanned as-is.
pub(crate) fn is_claude_auth_error(text: &str) -> bool {
    text.lines().any(|line| {
        let trimmed = line.trim_start();
        if trimmed.starts_with('{') {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) {
                if matches!(
                    v.get("type").and_then(|t| t.as_str()),
                    Some("user" | "assistant")
                ) {
                    return false;
                }
            }
        }
        // One AND-group: the genuine CLI banner carries both substrings on the
        // same line, so an AND avoids matching prose that mentions only one.
        ralphy_adapter_support::auth_error(line, &[&["not logged in", "please run /login"]])
    })
}

/// Whether text looks like a subscription usage/rate-limit notice. Ports the ps1
/// `Test-LimitText` oracle. Used only on the bounded `claude -p` **stdout**
/// channels (plan / headless-exec), never on the live PTY transcript — see
/// [`transcript_limit`] for why a raw scan is unsafe there.
pub(crate) fn is_limit_text(text: &str) -> bool {
    use regex::Regex;
    let re = Regex::new(concat!(
        r"(?i)(rate[_ -]?limit|usage limit|session limit|",
        r"reached your .* limit|limit reached|resets\s+\d)"
    ))
    .expect("valid regex");
    re.is_match(text)
}

/// Detect a *genuine* usage-limit banner in a Claude session transcript JSONL,
/// returning `Some(reset_hint)` (the hint itself may be `None`) when found and
/// `None` otherwise.
///
/// This is line-oriented and **anchored on the API-error structure** — the real
/// banner is an assistant line carrying `isApiErrorMessage: true` together with
/// `error: "rate_limit"` or `apiErrorStatus: 429` (verified against a captured
/// 429), or a `rate_limit_event` whose status is `rejected`. A raw substring
/// scan ([`is_limit_text`]) over the whole transcript cannot be used here: the
/// transcript records everything the agent *read and wrote*, so it false-trips
/// the instant the agent touches source that merely mentions "usage limit" /
/// "session limit" — which is exactly what happens when ralphy runs against a
/// repo about rate limiting (its own included, where the test fixtures alone
/// carry the phrase hundreds of times). Only Claude's own injected error line is
/// a limit; prose in tool results and assistant text is not.
///
/// The reset hint is parsed from that error line's own text via
/// [`parse_reset_hhmm`] (e.g. `"You've hit your session limit · resets 8:10am"`
/// → `Some("08:10")`).
pub(crate) fn transcript_limit(jsonl: &str) -> Option<TranscriptLimit> {
    // Shares the line-delimited-JSON scan scaffold with OpenCode's limit parser
    // (`scan_json_lines`); the rate-limit *predicate* and reset-hint *format* stay
    // Claude-specific.
    ralphy_adapter_support::scan_json_lines(jsonl, |v| {
        line_is_rate_limit_error(v).then(|| TranscriptLimit {
            reset: limit_line_text(v).as_deref().and_then(claude_reset),
        })
    })
}

/// A usage limit found in a transcript, with the reset its error line names.
#[derive(Debug, PartialEq)]
pub(crate) struct TranscriptLimit {
    pub(crate) reset: Option<ResetAt>,
}

/// Whether a parsed transcript line is Claude's own rate-limit error — either an
/// `isApiErrorMessage` line whose `error`/`apiErrorStatus` marks a rate limit, or
/// a rejected `rate_limit_event`.
fn line_is_rate_limit_error(v: &serde_json::Value) -> bool {
    let api_rate_limited = v
        .get("isApiErrorMessage")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
        && (v.get("error").and_then(|e| e.as_str()) == Some("rate_limit")
            || v.get("apiErrorStatus").and_then(serde_json::Value::as_u64) == Some(429));
    let rate_limit_event = v.get("type").and_then(|t| t.as_str()) == Some("rate_limit_event")
        && v.get("rate_limit_info")
            .and_then(|i| i.get("status"))
            .and_then(|s| s.as_str())
            == Some("rejected");
    api_rate_limited || rate_limit_event
}

/// Concatenate the `text` blocks of a transcript line's `message.content`, so the
/// reset hint can be parsed from the banner Claude rendered into it. `None` when
/// no text is present.
fn limit_line_text(v: &serde_json::Value) -> Option<String> {
    let blocks = v.get("message")?.get("content")?.as_array()?;
    let text: String = blocks
        .iter()
        .filter_map(|b| b.get("text").and_then(|t| t.as_str()))
        .collect();
    (!text.is_empty()).then_some(text)
}

/// The reset of a Claude limit text: the parsed hint and the instant it names,
/// or `None` when the text names no reset.
pub fn claude_reset(text: &str) -> Option<ResetAt> {
    let hint = parse_reset_hhmm(text)?;
    let at = reset_instant(text, &hint, &ZonedDateTime::now());
    Some(ResetAt { text: hint, at })
}

/// The instant of `hint` in the zone the text names, as in
/// `resets 12pm (America/Bahia)`, else in the zone of `now`.
fn reset_instant(text: &str, hint: &str, now: &ZonedDateTime) -> Option<jiff::Timestamp> {
    let named = named_zone(text).map(|zone| now.with_time_zone(zone));
    next_local_instant(hint, named.as_ref().unwrap_or(now)).map(|t| t.timestamp())
}

/// The zone in the parentheses after the reset time, when it is a known name.
fn named_zone(text: &str) -> Option<jiff::tz::TimeZone> {
    let re = regex::Regex::new(r"(?i)resets\s[^(\n]*\(([a-z_]+(?:/[a-z0-9_+-]+)*)\)")
        .expect("valid regex");
    jiff::tz::TimeZone::get(&re.captures(text)?[1]).ok()
}

/// The next local instant a reset hint names after `now`: a bare 24-hour
/// `"HH:mm"` or a weekday-qualified `"Wkd HH:mm"`, the forms
/// [`parse_reset_hhmm`] writes. A bare time is today when still ahead, else
/// tomorrow. A weekday-qualified time is the next date on that weekday (today
/// only when the time is still ahead, else next week). `None` when the hint is
/// neither form. Pure over its inputs, so the rollover cases test without a clock.
fn next_local_instant(hint: &str, now: &ZonedDateTime) -> Option<ZonedDateTime> {
    let trimmed = hint.trim().trim_end_matches('.').trim();
    let (weekday, hhmm) = match trimmed.split_once(char::is_whitespace) {
        Some((wd, rest)) => (Some(parse_weekday(wd.trim())?), rest.trim()),
        None => (None, trimmed),
    };
    let (h, m) = hhmm.split_once(':')?;
    let time = Time::new(h.parse().ok()?, m.parse().ok()?, 0, 0).ok()?;
    let today = now.date();
    let days = match weekday {
        None => i64::from(now.time() >= time),
        Some(wd) => {
            let cur = i64::from(today.weekday().to_monday_zero_offset());
            let tgt = i64::from(wd.to_monday_zero_offset());
            let days = (tgt - cur).rem_euclid(7);
            // Same weekday today: keep today only if the time is still ahead.
            if days == 0 && now.time() >= time {
                7
            } else {
                days
            }
        }
    };
    // An ambiguous or skipped local time names no instant, as before.
    let date = today.checked_add(jiff::Span::new().days(days)).ok()?;
    now.time_zone()
        .to_ambiguous_zoned_datetime(date.to_datetime(time))
        .unambiguous()
        .ok()
}

/// Parse a three-letter weekday abbreviation (case-insensitive). `None` for
/// anything else.
fn parse_weekday(s: &str) -> Option<Weekday> {
    match s.to_lowercase().as_str() {
        "mon" => Some(Weekday::Monday),
        "tue" => Some(Weekday::Tuesday),
        "wed" => Some(Weekday::Wednesday),
        "thu" => Some(Weekday::Thursday),
        "fri" => Some(Weekday::Friday),
        "sat" => Some(Weekday::Saturday),
        "sun" => Some(Weekday::Sunday),
        _ => None,
    }
}

/// Parse a reset time from a usage-limit transcript. Looks for a pattern like
/// "resets 3pm", "resets 3:00pm", or "resets Tue 12:30am" and converts it to 24h
/// `HH:mm` (minutes default to `00` when absent). When a day-of-week prefixes the
/// time it is captured, Title-cased, and prepended (`"Tue 00:30"`); a bare time
/// stays bare (`"15:00"`). Returns `None` when no match is found. Ports
/// `Get-ResetDateTime`; the optional weekday lets [`next_local_instant`] find the
/// next correct occurrence rather than assuming "today".
pub(crate) fn parse_reset_hhmm(text: &str) -> Option<String> {
    use regex::Regex;
    let re = Regex::new(r"(?i)resets\s+(?:([a-z]{3})\s+)?(\d{1,2})(?::(\d{2}))?\s*([ap]m)")
        .expect("valid regex");
    let caps = re.captures(text)?;
    let hour: u32 = caps[2].parse().ok()?;
    let min: u32 = caps.get(3).map_or(Ok(0), |m| m.as_str().parse()).ok()?;
    let ampm = caps[4].to_lowercase();
    let hour24 = match ampm.as_str() {
        "am" => hour % 12,
        _ => (hour % 12) + 12,
    };
    let hhmm = format!("{hour24:02}:{min:02}");
    match caps.get(1) {
        Some(wd) => Some(format!("{} {}", title_case_weekday(wd.as_str()), hhmm)),
        None => Some(hhmm),
    }
}

/// Title-case a three-letter weekday abbreviation (`"tue"` → `"Tue"`).
fn title_case_weekday(wd: &str) -> String {
    let mut chars = wd.chars();
    match chars.next() {
        Some(first) => first
            .to_uppercase()
            .chain(chars.flat_map(char::to_lowercase))
            .collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reset is in the zone the text names; a name jiff does not know
    /// leaves the zone of the machine.
    #[test]
    fn a_reset_is_read_in_the_zone_the_text_names() {
        let now: ZonedDateTime = "2026-12-21T08:00:00+09:00[Asia/Tokyo]".parse().unwrap();
        let at = |text: &str| reset_instant(text, "12:00", &now).unwrap().to_string();
        let named = "You've hit your weekly limit \u{b7} resets 12pm (America/Bahia)";
        assert_eq!(at(named), "2026-12-21T15:00:00Z");
        assert_eq!(at("resets 12pm (Mars/Base)"), "2026-12-21T03:00:00Z");
        assert_eq!(at("resets 12pm"), "2026-12-21T03:00:00Z");
    }

    /// A reset can fall on any day: each of the seven abbreviations is read,
    /// in any case, and nothing else is.
    #[test]
    fn every_weekday_abbreviation_is_read_in_any_case() {
        for (text, day) in [
            ("mon", Weekday::Monday),
            ("Tue", Weekday::Tuesday),
            ("WED", Weekday::Wednesday),
            ("thu", Weekday::Thursday),
            ("Fri", Weekday::Friday),
            ("sat", Weekday::Saturday),
            ("SUN", Weekday::Sunday),
        ] {
            assert_eq!(parse_weekday(text), Some(day), "{text}");
        }
        assert_eq!(parse_weekday("tues"), None);
        assert_eq!(parse_weekday(""), None);
    }

    /// One real transcript api-error line carrying the limit banner `text`, in the
    /// exact shape Claude Code writes (`isApiErrorMessage`+`error`+`apiErrorStatus`).
    fn limit_jsonl(text: &str) -> String {
        serde_json::json!({
            "type": "assistant",
            "isApiErrorMessage": true,
            "error": "rate_limit",
            "apiErrorStatus": 429,
            "message": { "role": "assistant", "content": [ { "type": "text", "text": text } ] }
        })
        .to_string()
    }

    #[test]
    fn transcript_limit_detects_real_429_error_line() {
        let t = limit_jsonl("You've hit your session limit · resets 8:10am (America/Bahia)");
        // The instant comes from the clock, so only its presence is asserted.
        let reset = transcript_limit(&t)
            .expect("the transcript holds a limit")
            .reset
            .expect("the limit text names a reset");
        assert_eq!(reset.text, "08:10");
        assert!(reset.at.is_some(), "the reset names an instant");
    }

    /// A reset time in a DST gap or fold names no instant.
    #[test]
    fn a_reset_time_in_a_dst_gap_or_fold_names_no_instant() {
        let zone = jiff::tz::TimeZone::get("America/New_York").expect("a bundled zone");
        let at_midnight = |y, mo, d| {
            jiff::civil::date(y, mo, d)
                .at(0, 0, 0, 0)
                .to_zoned_datetime(zone.clone())
                .expect("a valid time")
        };
        assert_eq!(next_local_instant("02:30", &at_midnight(2026, 3, 8)), None);
        assert_eq!(next_local_instant("01:30", &at_midnight(2026, 11, 1)), None);
        assert!(next_local_instant("04:30", &at_midnight(2026, 3, 8)).is_some());
    }

    /// Build a fixed local date-time for the deterministic parse table.
    fn local(y: i16, mo: i8, d: i8, h: i8, mi: i8) -> ZonedDateTime {
        jiff::civil::date(y, mo, d)
            .at(h, mi, 0, 0)
            .to_zoned_datetime(jiff::tz::TimeZone::system())
            .unwrap()
    }

    /// 2026-06-09 is a Tuesday.
    #[test]
    fn reset_text_parses_to_the_next_local_instant() {
        let cases = [
            // (hint, now, expected)
            (
                "15:00",
                local(2026, 6, 9, 16, 0),
                Some(local(2026, 6, 10, 15, 0)),
            ),
            (
                "15:00",
                local(2026, 6, 9, 10, 0),
                Some(local(2026, 6, 9, 15, 0)),
            ),
            (
                "15:00.",
                local(2026, 6, 9, 10, 0),
                Some(local(2026, 6, 9, 15, 0)),
            ),
            (
                "18:13",
                local(2026, 6, 9, 10, 0),
                Some(local(2026, 6, 9, 18, 13)),
            ),
            (
                "Fri 09:00",
                local(2026, 6, 9, 10, 0),
                Some(local(2026, 6, 12, 9, 0)),
            ),
            (
                "Tue 15:00",
                local(2026, 6, 9, 16, 0),
                Some(local(2026, 6, 16, 15, 0)),
            ),
            (
                "Tue 15:00",
                local(2026, 6, 9, 10, 0),
                Some(local(2026, 6, 9, 15, 0)),
            ),
            ("not a time", local(2026, 6, 9, 10, 0), None),
        ];
        for (hint, now, expected) in cases {
            assert_eq!(next_local_instant(hint, &now), expected, "hint {hint:?}");
        }
    }

    #[test]
    fn transcript_limit_detects_rejected_rate_limit_event() {
        let t = r#"{"type":"rate_limit_event","rate_limit_info":{"status":"rejected"}}"#;
        assert_eq!(transcript_limit(t), Some(TranscriptLimit { reset: None }));
    }

    #[test]
    fn limit_text_matches_claude_rate_limit_event() {
        let log = r#"{"type":"rate_limit_event","rate_limit_info":{"status":"rejected"}}"#;
        assert!(is_limit_text(log));
    }

    #[test]
    fn limit_text_matches_session_limit_message() {
        let log = "You've hit your session limit · resets 8:10am (America/Bahia)";
        assert!(is_limit_text(log));
        assert_eq!(parse_reset_hhmm(log), Some("08:10".into()));
    }

    #[test]
    fn parse_reset_hhmm_reads_the_reset_time() {
        // (case, text, expected 24-hour reset)
        let rows = [
            ("pm", "resets 3:00pm", Some("15:00")),
            ("midnight", "resets 12:30am", Some("00:30")),
            ("pm without minutes", "resets 3pm", Some("15:00")),
            ("midnight without minutes", "resets 12am", Some("00:00")),
            ("no match", "no time here", None),
            (
                // A weekday-qualified reset is captured and prefixed, Title-cased.
                "weekday",
                "You've reached your usage limit; resets Tue 12:30am",
                Some("Tue 00:30"),
            ),
        ];
        for (case, text, want) in rows {
            assert_eq!(parse_reset_hhmm(text).as_deref(), want, "{case}");
        }
    }

    // ── is_claude_auth_error ────────────────────────────────────────────────

    #[test]
    fn is_claude_auth_error_needs_both_signals_in_any_case() {
        // (case, output, expected)
        let rows = [
            (
                "logged-out output",
                "Not logged in \u{00b7} Please run /login",
                true,
            ),
            (
                "upper case",
                "NOT LOGGED IN \u{00b7} PLEASE RUN /LOGIN",
                true,
            ),
            ("first signal only", "Not logged in", false),
            ("second signal only", "Please run /login", false),
            (
                "healthy output",
                "all steps green\nRALPHY_DONE_EXIT\n",
                false,
            ),
        ];
        for (case, text, want) in rows {
            assert_eq!(is_claude_auth_error(text), want, "{case}");
        }
    }

    #[test]
    fn is_claude_auth_error_ignores_file_content_in_tool_results() {
        // A "repo diagnosis" plan reads this adapter's own source, whose doc
        // comment quotes `Not logged in · Please run /login`. In stream-json the
        // read lands in a `type":"user"` tool_result — it must NOT be read as a
        // real auth failure (regression: run 20260625-145058).
        let line = serde_json::json!({
            "type": "user",
            "message": {"role": "user", "content": [{
                "type": "tool_result",
                "content": "//! prints `Not logged in \u{00b7} Please run /login` on stdout",
            }]},
        })
        .to_string();
        assert!(!is_claude_auth_error(&line));
    }

    #[test]
    fn is_claude_auth_error_ignores_assistant_prose() {
        // The planning agent may *describe* the auth detector in its own message;
        // an assistant record is never the genuine CLI signal.
        let line = serde_json::json!({
            "type": "assistant",
            "message": {"role": "assistant", "content": [{
                "type": "text",
                "text": "It checks for `Not logged in \u{00b7} Please run /login`.",
            }]},
        })
        .to_string();
        assert!(!is_claude_auth_error(&line));
    }

    #[test]
    fn is_claude_auth_error_detects_real_signal_amid_tool_results() {
        // The genuine CLI message (plain line in default `-p`, or a non-user
        // record in stream-json) still fires even when file-content noise
        // precedes it.
        let log = format!(
            "{}\nNot logged in \u{00b7} Please run /login\n",
            serde_json::json!({
                "type": "user",
                "message": {"content": [{"type": "tool_result", "content": "harmless file body"}]},
            })
        );
        assert!(is_claude_auth_error(&log));
    }
}
