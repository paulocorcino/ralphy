//! The clicks that ask first, the removed relaunch setting and the settings keys the CLI accepts.

use super::*;

/// The three clicks that ask first. Tiling a fence moves every console in
/// it, removing a fence takes the region out from under them, and a
/// console's × ends a live session — all one pixel from something harmless
/// on the same title bar. The dialog is built in `wb-console.ts` rather
/// than borrowed from the shell's Alpine one, because the module also runs
/// in the detached-fence popup, which has neither; `window.confirm` is
/// pinned OUT because an automated browser dismisses it by default, which
/// would turn every guarded click into a silently cancelled one.
// pin: a destructive console click asks first —
// no test runs this wiring, so only the source text shows it.
#[test]
fn the_destructive_console_clicks_confirm_first() {
    // The whole console family and the door for operator messages, as one
    // text: the console's ×, the fence's tile and remove buttons, the remove
    // verb and the two restarts live in the family, and the dialog in the
    // door. The exact counts below hold over every family module.
    let js = &(console_family() + include_str!("../../assets/ui/wb-messages.ts"));
    assert!(
        js.contains("function askConfirm({"),
        "wb-messages.ts must own a confirmation dialog of its own"
    );
    assert!(
        !js.contains("window.confirm("),
        "the native confirm is not the seam — an automated browser dismisses it"
    );
    // Each call site acts on the answer: the statement right after the
    // `askConfirm({ … });` call is the one that reads `ok`. A site that
    // ignored the answer would still show the dialog.
    for (title, sites, then) in [
        (
            r#"title: "Tile this fence?""#,
            1,
            "if (ok === true) arrangeFence(f.id);",
        ),
        (
            r#"title: "Remove this fence?""#,
            1,
            "if (ok === true) removeFence(f.id);",
        ),
        ("title: `Restart in ${", 1, "if (ok !== true) return;"),
        // On a running console, and on an inactive one.
        ("title: `Start a new ${", 2, "if (ok !== true) return;"),
        // The live console's ×, and the dormant one's.
        (
            r#"title: "Close this console?""#,
            2,
            "if (ok !== true) return;",
        ),
    ] {
        let found: Vec<&str> = js
            .match_indices(title)
            .map(|(at, _)| {
                assert!(
                    js.split_at(at).0.trim_end().ends_with("askConfirm({"),
                    "{title} must be the first key of an askConfirm call"
                );
                js.split_at(at)
                    .1
                    .split_once("});")
                    .expect("the askConfirm call must close")
                    .1
                    .trim_start()
                    .lines()
                    .next()
                    .unwrap_or("")
                    .trim()
            })
            .collect();
        assert_eq!(
            found,
            vec![then; sites],
            "each {title} dialog must be followed by {then}"
        );
    }
    // The EXPORTED verbs stay unguarded: a caller that names `arrangeFence`
    // has already decided, and the dialog belongs to the accidental click.
    let verb = js
        .split_once("\n  function removeFence(id: string) {")
        .expect("wb-console.ts must keep removeFence")
        .1;
    assert!(
        !verb
            .split_once("\n  }")
            .expect("removeFence must close")
            .0
            .contains("askConfirm"),
        "the verb must not ask — only the button does"
    );
    // The dialog wears the shell's own modal classes, so the popup (which
    // loads the same stylesheet and no Alpine) shows the same dialog.
    assert!(
        js.contains(r#"scrim.className = "modal-scrim wb-confirm""#),
        "the dialog must reuse the shared modal chrome"
    );
}

/// A page load starts no console (ADR-0083 D13): the setting that let it
/// start agent consoles is gone from the built page, and the restore fold
/// has no verdict that launches.
// pin: the relaunch-on-load setting is gone —
// the built page is the text the browser runs.
#[test]
fn the_relaunch_setting_is_gone() {
    // The settings schema as the page serves it.
    let schema = include_str!(concat!(env!("OUT_DIR"), "/ui/wb-settings.js"));
    assert!(
        !schema.contains("consoles.relaunch_on_load"),
        "the built page must not offer the relaunch-on-load setting"
    );
    let folds = squeeze(include_str!("../../assets/ui/wb-desk-folds.ts"));
    assert!(
        !folds.contains(r#"action:"relaunch""#),
        "the restore fold must have no verdict that launches a console"
    );
    // A client-scoped key still returns before the config.set path.
    let dialog = squeeze(include_str!("../../assets/ui/wb-settings-dialog.ts"));
    assert!(
        dialog.contains("if(this.CLIENT_KEYS.has(key)){"),
        "a client-scoped key must return before the config.set path"
    );
    let html = squeeze(INDEX_HTML);
    assert!(
        html.contains(r"it.type==='toggle'"),
        "index.html must render the toggle control"
    );
}

/// A project-scoped key in the settings schema is an INTENT ON THE CLI: the
/// panel persists it with `config.set`, the daemon relays that to
/// `ralphy config set` verbatim (ADR-0036 — the daemon shape-checks the key
/// and keeps no value allowlist of its own), and the CLI refuses anything
/// outside `SUPPORTED_KEYS`. So a key the UI offers and the CLI does not
/// know is a control that cannot be operated: it renders, it accepts a
/// click, and the save comes back refused.
///
/// Nothing else notices. The daemon may not depend on `ralphy-cli` (the
/// arrow points inward), so the two lists are joined the only way that seam
/// allows — by reading the CLI's source as text, the precedent
/// `session.rs` sets for the adapters' settings schemas.
///
/// This gate found three such controls when it was written: a Schedule
/// section backed by the `ralphy schedule` SUBCOMMAND rather than by any
/// persisted key, and an "Eligible labels" field backed by nothing at all —
/// no `SUPPORTED_KEYS` entry, no field in `ralphy-core`'s `Settings`. All
/// three are gone from the schema; this is what keeps the fourth out.
// pin: every key the panel saves is one the CLI accepts —
// the daemon may not run the CLI's code.
#[test]
fn every_settable_key_the_panel_offers_is_a_key_the_cli_accepts() {
    let schema = concat!(
        include_str!("../../assets/ui/wb-settings.ts"),
        include_str!("../../assets/ui/wb-settings-worktree.ts"),
        include_str!("../../assets/ui/wb-settings-agents.ts"),
    );
    let cli = include_str!("../../../ralphy-cli/src/config.rs");
    let supported = cli
        .split_once("const SUPPORTED_KEYS: &[&str] = &[")
        .expect("the CLI renamed the key registry the panel is written against")
        .1
        .split_once("];")
        .expect("unterminated SUPPORTED_KEYS")
        .0;

    // A section's `scope` precedes its `items`, so one linear pass over the
    // two literals attributes every key to the section it was declared in,
    // and each item's own text carries its `readonly` flag.
    let mut checked = 0;
    for (i, _) in schema.match_indices("scope: \"") {
        let rest = schema.split_at(i + "scope: \"".len()).1;
        let scope = rest.split_once('"').expect("unterminated scope").0;
        // Everything up to the NEXT section's scope belongs to this one.
        let section = rest
            .split_once("scope: \"")
            .map_or(rest, |(section, _)| section);
        if scope != "project" {
            continue;
        }
        for (j, _) in section.match_indices("key: \"") {
            let tail = section.split_at(j + "key: \"".len()).1;
            let key = tail.split_once('"').expect("unterminated key").0;
            // The item runs to the next key, or to the end of the section.
            let item = tail.split_once("key: \"").map_or(tail, |(item, _)| item);
            assert!(
                supported.contains(&format!("\"{key}\"")),
                "the panel offers {key} but `ralphy config set` refuses it — \
                 a control that renders, takes an edit and answers 'refused'. \
                 Add the key to SUPPORTED_KEYS, or take the item out of the schema."
            );
            // The other half: a key the CLI knows but the DAEMON denies is
            // just as inert from a browser, and the schema is where that has
            // to be admitted.
            assert_eq!(
                dispatch::LOCAL_ONLY_KEYS.contains(&key),
                item.contains("readonly: true"),
                "{key}: a key denied at the daemon boundary must be declared \
                 `readonly: true`, and only such a key may be"
            );
            checked += 1;
        }
    }
    // Events stands in the daemon group, so its project keys are not
    // cross-checked above (the CLI's contract test does that) — but a
    // LOCAL-ONLY key offered there (`events.token`, audit F12) must still be
    // declared `readonly`, wherever it sits.
    for key in dispatch::LOCAL_ONLY_KEYS {
        let Some(at) = schema.find(&format!("key: \"{key}\"")) else {
            continue;
        };
        let tail = schema.split_at(at).1;
        let item = tail
            .split_at(1)
            .1
            .find("key: \"")
            .map_or(tail, |end| tail.split_at(end + 1).0);
        assert!(
            item.contains("readonly: true"),
            "{key} is denied at the daemon boundary but the panel offers it editable"
        );
    }
    // The declaration is worth nothing if the markup ignores it: an
    // `it.readonly` the input never reads is a field that still takes an
    // edit and still comes back refused.
    // One binding per control of the schema: select, text, toggle, number. A
    // secret has no control.
    assert_eq!(
        INDEX_HTML
            .matches(r#":disabled="fieldDisabled(sec, it)""#)
            .count(),
        4,
        "index.html must disable each control that a readonly item can declare"
    );
    // A click on a label, and a screen reader, reach the control by its `for`.
    let labels: Vec<&str> = include_str!("../../assets/ui/wb-settings-dialog.part.html")
        .split(r#"<label class="set-label""#)
        .skip(1)
        .map(|rest| rest.split_once('>').expect("unterminated label").0)
        .collect();
    assert!(
        !labels.is_empty()
            && labels
                .iter()
                .all(|attributes| attributes.contains("for=\"")),
        "each settings label must name its control with `for`: {labels:?}"
    );
    // Non-vacuous: a scan that stopped recognizing the schema's shape would
    // otherwise pass by checking nothing at all.
    assert!(
        checked > 10,
        "only {checked} project keys were cross-checked — the scan stopped seeing the schema"
    );
}
