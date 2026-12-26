//! Repo maintenance tasks run out-of-band (never at build time), establishing
//! the `cargo run -p xtask -- <cmd>` pattern for this workspace.
//!
//! `refresh-seed` keeps the offline pricing floor
//! (`assets/pricing/models-dev-seed.json`) current without hand-editing it: it
//! fetches the live models.dev catalog, and for each id already in the seed,
//! updates its cost from upstream where models.dev publishes one — preserving
//! (never dropping or adding) the id set, so vendor spellings the catalog does
//! not carry (Copilot's dotted ids, the CLI's Gemini forms, `kimi-for-coding`)
//! survive. It owns `seed.json` wholesale and never touches the human-owned
//! `slug-overlay.json` (ADR-0034 A3: one owner per file). The result is written
//! deterministically (sorted keys) so its diff is reviewable, and a scheduled CI
//! job opens a PR only when the seed actually changes.

#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a command-line tool: the gate, CI and people read what each command prints"
)]

mod asset_pins;
mod capabilities;
mod changelog;
mod complexity;
mod gate;
mod html_tags;
mod oversized;
mod release_cmds;
mod ui_copy;
mod ui_groups;
mod vendor_lock;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The providers Ralphy drives, each with the id prefix the resolver maps to
/// it. The seed holds only these providers, and only ids with the prefix.
// Writing to a String cannot fail, so a failed write is a broken invariant.
const WRITE_TO_STRING: &str = "a write to a String does not fail";

const DRIVEN_PROVIDERS: &[(&str, &str)] = &[
    ("anthropic", "claude-"),
    ("openai", "gpt-"),
    ("google", "gemini-"),
    ("moonshotai", "kimi-"),
];

/// Official models.dev catalog endpoint. Mirrors `ralphy-pricing`'s
/// `fetch::DEFAULT_MODELS_DEV_URL`; this is out-of-band tooling that would
/// otherwise take a dependency edge on the pricing crate for one string
/// constant, so it is restated rather than shared (`anti-over-abstraction`).
const MODELS_DEV_URL: &str = "https://models.dev/api.json";

// Generous, out-of-band timeouts — this is CI/maintenance, not the run hot path.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const READ_TIMEOUT: Duration = Duration::from_secs(30);

/// The models.dev-shaped seed document: `provider → { models: { id → { cost } } }`.
/// A `BTreeMap` gives sorted, deterministic key ordering on re-serialization.
type SeedDoc = BTreeMap<String, SeedProvider>;

#[derive(Deserialize, Serialize)]
struct SeedProvider {
    models: BTreeMap<String, SeedModel>,
}

#[derive(Deserialize, Serialize)]
struct SeedModel {
    cost: Cost,
}

/// A per-1M price row in the raw models.dev shape (upstream `cache_write`, not the
/// loader's normalized `cache_creation`). Absent cache fields stay absent — the
/// loader maps a missing cache field to `0.0`.
#[derive(Deserialize, Serialize, Clone, PartialEq, Debug)]
struct Cost {
    input: f64,
    output: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    cache_read: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cache_write: Option<f64>,
}

fn main() -> Result<ExitCode> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let outcome = match args.first().map(String::as_str) {
        Some("refresh-seed") => refresh_seed_cmd(&args[1..]),
        Some("changelog") => release_cmds::changelog_cmd(&args[1..]),
        Some("bump") => release_cmds::bump_cmd(&args[1..]),
        Some("asset-pins") => asset_pins::asset_pins_cmd(&args[1..]),
        Some("ui-copy") => ui_copy::ui_copy_cmd(&args[1..]),
        Some("ui-groups") => ui_groups::ui_groups_cmd(&args[1..]),
        Some("capabilities") => capabilities::capabilities_cmd(&args[1..]),
        Some("vendor-lock") => vendor_lock::vendor_lock_cmd(&args[1..]),
        Some("oversized") => oversized::oversized_cmd(&args[1..]),
        Some("complexity") => complexity::complexity_cmd(&args[1..]),
        Some("gate") => gate::gate_cmd(&args[1..]),
        _ => {
            eprintln!(
                "usage: cargo run -p xtask -- <cmd>\n\
                 \n  \
                 refresh-seed [--url <models.dev url>] [--seed <path>] [--live-file <path>]\n  \
                 changelog --check | --pending | --notes <version> | --release <version> \
                 [--date <ymd>] [--out <dir>] [--force]\n  \
                 bump <version>\n  \
                 asset-pins [--root <repo>] [--verbose]\n  \
                 ui-copy [--root <repo>] [--json | --check]\n  \
                 ui-groups [--root <repo>] [--verbose]\n  \
                 capabilities --base <rev> [--head <rev>] [--repo <path>] [--github] [--check]\n  \
                 vendor-lock <out>\n  \
                 oversized [--check]\n  \
                 complexity --check [--base <rev>]\n  \
                 gate [--fast]"
            );
            return Ok(ExitCode::from(2));
        }
    };
    outcome?;
    Ok(ExitCode::SUCCESS)
}

fn refresh_seed_cmd(args: &[String]) -> Result<()> {
    let mut url = MODELS_DEV_URL.to_owned();
    let mut seed_path: Option<PathBuf> = None;
    let mut live_file: Option<PathBuf> = None;

    let mut it = args.iter();
    while let Some(flag) = it.next() {
        match flag.as_str() {
            "--url" => url = next_value(&mut it, "--url")?,
            "--seed" => seed_path = Some(PathBuf::from(next_value(&mut it, "--seed")?)),
            "--live-file" => live_file = Some(PathBuf::from(next_value(&mut it, "--live-file")?)),
            other => anyhow::bail!("unknown argument: {other}"),
        }
    }

    let seed_path = seed_path.unwrap_or_else(default_seed_path);
    let live: Value = match live_file {
        Some(path) => {
            let text = std::fs::read_to_string(&path)
                .with_context(|| format!("reading live file {}", path.display()))?;
            serde_json::from_str(&text).context("parsing live models.dev file")?
        }
        None => fetch_live(&url)?,
    };

    let current = std::fs::read_to_string(&seed_path)
        .with_context(|| format!("reading seed {}", seed_path.display()))?;
    let refreshed = refresh(&current, &live)?;

    if refreshed == current {
        println!("seed unchanged: {}", seed_path.display());
    } else {
        std::fs::write(&seed_path, refreshed.as_bytes())
            .with_context(|| format!("writing seed {}", seed_path.display()))?;
        println!("seed refreshed: {}", seed_path.display());
    }
    Ok(())
}

/// Refresh each id of the seed from `live`, add the new ids of the driven
/// providers, and re-emit deterministically (sorted keys, trailing newline).
/// An id that `live` no longer has stays. Pure: the unit tests drive it with
/// in-memory fixtures.
fn refresh(seed_json: &str, live: &Value) -> Result<String> {
    let mut seed: SeedDoc = serde_json::from_str(seed_json).context("parsing seed JSON")?;

    for &(provider, prefix) in DRIVEN_PROVIDERS {
        let Some(prov) = seed.get_mut(provider) else {
            continue;
        };
        let live_models = live.get(provider).and_then(|p| p.get("models"));
        for (id, model) in &mut prov.models {
            if let Some(cost) = live_models
                .and_then(|m| m.get(id))
                .and_then(|m| m.get("cost"))
                .and_then(usable_cost)
            {
                model.cost = cost;
            }
        }
        add_new_models(prov, live_models, prefix);
    }

    let mut out = serde_json::to_string_pretty(&seed).context("serializing seed")?;
    out.push('\n');
    Ok(out)
}

/// Add each live id with `prefix` and a usable cost that the seed lacks. A
/// dated id (`-20251001`) stays out: the resolver strips the date at read time.
fn add_new_models(prov: &mut SeedProvider, live_models: Option<&Value>, prefix: &str) {
    let Some(live) = live_models.and_then(Value::as_object) else {
        return;
    };
    for (id, model) in live {
        if !id.starts_with(prefix) || is_dated(id) || prov.models.contains_key(id) {
            continue;
        }
        if let Some(cost) = model.get("cost").and_then(usable_cost) {
            prov.models.insert(id.clone(), SeedModel { cost });
        }
    }
}

fn is_dated(id: &str) -> bool {
    id.rsplit('-')
        .next()
        .is_some_and(|last| last.len() == 8 && last.bytes().all(|b| b.is_ascii_digit()))
}

/// A live cost object → `Cost`, or `None` when unusable: a missing/non-numeric
/// input or output, or a `$0` input+output (the subscription trap). Mirrors the
/// loader's `ingest_models_dev` drop rule so the floor never lists a free major.
fn usable_cost(cost: &Value) -> Option<Cost> {
    let input = num(cost.get("input"))?;
    let output = num(cost.get("output"))?;
    if input == 0.0 && output == 0.0 {
        return None;
    }
    Some(Cost {
        input,
        output,
        cache_read: num(cost.get("cache_read")),
        cache_write: num(cost.get("cache_write")),
    })
}

fn num(v: Option<&Value>) -> Option<f64> {
    v?.as_f64()
}

pub(crate) fn next_value<'a>(
    it: &mut impl Iterator<Item = &'a String>,
    flag: &str,
) -> Result<String> {
    it.next()
        .cloned()
        .with_context(|| format!("missing value for {flag}"))
}

/// `<workspace root>/assets/pricing/models-dev-seed.json`, located from this
/// crate's compile-time manifest dir (`<root>/crates/xtask`).
fn default_seed_path() -> PathBuf {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = manifest
        .parent()
        .and_then(Path::parent)
        .expect("xtask crate lives at <root>/crates/xtask");
    root.join("assets/pricing/models-dev-seed.json")
}

#[expect(
    deprecated,
    reason = "rustls marks ring so because it has no post-quantum key exchange; aws-lc-rs has \
              one, and adds a large C library to every binary"
)]
fn fetch_live(url: &str) -> Result<Value> {
    // ureq is built without a TLS provider and panics on HTTPS when there is none.
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        rustls::crypto::ring::default_provider()
            .install_default()
            .expect("no other thread installs a TLS provider");
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_recv_response(Some(READ_TIMEOUT))
        .timeout_recv_body(Some(READ_TIMEOUT))
        // ureq 3 reads HTTPS_PROXY and friends by default; Ralphy never has
        // (#443).
        .proxy(None)
        .build()
        .into();
    let body = agent
        .get(url)
        .call()
        .with_context(|| format!("fetching {url}"))?
        .body_mut()
        .read_to_string()
        .context("reading models.dev body")?;
    serde_json::from_str(&body).context("parsing models.dev JSON")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SEED: &str = r#"{
      "anthropic": {
        "models": {
          "claude-opus-4-8": { "cost": {
            "input": 15.0, "output": 75.0, "cache_read": 1.5, "cache_write": 18.75
          } },
          "claude-4.6-opus": { "cost": {
            "input": 5.0, "output": 25.0, "cache_read": 0.5, "cache_write": 6.25
          } }
        }
      },
      "openai": {
        "models": {
          "gpt-5.5": { "cost": {
            "input": 5.0, "output": 30.0, "cache_read": 0.5, "cache_write": 5.0
          } }
        }
      }
    }"#;

    fn parse(s: &str) -> SeedDoc {
        serde_json::from_str(s).expect("valid seed")
    }

    #[test]
    fn refreshes_present_ids_and_preserves_absent_ones() {
        // Live re-prices opus lower and omits the Copilot dotted form entirely.
        let live = json!({
            "anthropic": { "models": {
                "claude-opus-4-8": { "cost": {
                  "input": 5, "output": 25, "cache_read": 0.5, "cache_write": 6.25
                } }
            }},
            "openai": { "models": {
                "gpt-5.5": { "cost": {
                  "input": 5, "output": 30, "cache_read": 0.5, "cache_write": 5.0
                } }
            }}
        });
        let out = parse(&refresh(SEED, &live).unwrap());

        // Present upstream → updated from live.
        let opus = &out["anthropic"].models["claude-opus-4-8"].cost;
        assert_eq!(opus.input, 5.0);
        assert_eq!(opus.output, 25.0);
        // Absent upstream → kept verbatim (the id survives the refresh).
        let dotted = &out["anthropic"].models["claude-4.6-opus"].cost;
        assert_eq!(dotted.input, 5.0);
        assert_eq!(dotted.output, 25.0);
        assert!(out["anthropic"].models.contains_key("claude-4.6-opus"));
    }

    #[test]
    fn adds_the_new_ids_of_a_driven_provider() {
        let live = json!({
            "anthropic": { "models": {
                "claude-brand-new": { "cost": { "input": 1, "output": 2 } },
                "claude-brand-new-20270101": { "cost": { "input": 1, "output": 2 } },
                "claude-free": { "cost": { "input": 0, "output": 0 } },
                "embed-large": { "cost": { "input": 1, "output": 2 } }
            }},
            "someothervendor": { "models": {
                "claude-elsewhere": { "cost": { "input": 1, "output": 2 } }
            }}
        });
        let out = parse(&refresh(SEED, &live).unwrap());
        let ids: Vec<&str> = out["anthropic"].models.keys().map(String::as_str).collect();
        assert_eq!(
            ids,
            ["claude-4.6-opus", "claude-brand-new", "claude-opus-4-8"]
        );
        assert_eq!(out["anthropic"].models["claude-brand-new"].cost.output, 2.0);
        assert!(!out.contains_key("someothervendor"));
    }

    #[test]
    fn zero_cost_live_row_does_not_overwrite_the_seed() {
        // A subscription-billed ($0) upstream row must not zero out a priced major.
        let live = json!({
            "openai": { "models": {
                "gpt-5.5": { "cost": { "input": 0, "output": 0 } }
            }}
        });
        let out = parse(&refresh(SEED, &live).unwrap());
        let gpt = &out["openai"].models["gpt-5.5"].cost;
        assert_eq!(gpt.input, 5.0, "$0 upstream is treated as unpriced, kept");
    }

    #[test]
    fn output_is_deterministic_and_idempotent() {
        let live = json!({ "anthropic": { "models": {} } });
        // SEED with its providers in reverse order, so a sorted output is not
        // the input order.
        let shuffled = r#"{
          "openai": { "models": {
            "gpt-5.5": { "cost": {
              "input": 5.0, "output": 30.0, "cache_read": 0.5, "cache_write": 5.0
            } }
          }},
          "anthropic": { "models": {
            "claude-opus-4-8": { "cost": {
              "input": 15.0, "output": 75.0, "cache_read": 1.5, "cache_write": 18.75
            } },
            "claude-4.6-opus": { "cost": {
              "input": 5.0, "output": 25.0, "cache_read": 0.5, "cache_write": 6.25
            } }
          }}
        }"#;
        let once = refresh(shuffled, &live).unwrap();
        assert_eq!(
            once,
            refresh(SEED, &live).unwrap(),
            "input order is not output"
        );
        let twice = refresh(&once, &live).unwrap();
        assert_eq!(once, twice, "a re-run over unchanged data is a no-op");
        assert!(once.ends_with('\n'), "trailing newline for a clean diff");
        // Sorted keys: providers come out alphabetically regardless of input order.
        assert!(
            once.find("\"anthropic\"").unwrap() < once.find("\"openai\"").unwrap(),
            "provider keys must be sorted"
        );
    }

    #[test]
    fn non_driven_provider_in_live_is_ignored() {
        let live = json!({
            "someothervendor": { "models": {
                "gpt-5.5": { "cost": { "input": 1, "output": 1 } }
            }}
        });
        // gpt-5.5 lives under openai in the seed; a same-named model under an
        // unrelated provider must not leak into it.
        let out = parse(&refresh(SEED, &live).unwrap());
        assert_eq!(out["openai"].models["gpt-5.5"].cost.input, 5.0);
    }
}
