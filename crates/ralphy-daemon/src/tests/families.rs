//! The console family (#621, ADR-0073): the modules whose text a pin reads, and the
//! test that keeps the list equal to the files on disk.

use super::*;

/// The console family (#621, ADR-0073, the 2026-10-11 amendment): every
/// module named `wb-console.ts`, `wb-console-*.ts`, `wb-stage-*.ts`,
/// `wb-desk.ts` or `wb-desk-*.ts`, as `(name, text)`. The order is fixed:
/// `wb-console.ts`, the `wb-console-*` modules, the `wb-stage-*` modules,
/// `wb-desk.ts`, then the `wb-desk-*` modules, each group sorted. A scoped
/// pin finds the first match in the joined text, and `wb-desk-sync.ts`
/// declares a second `function deskOf(`, so the console modules come first.
/// `the_console_family_lists_every_module_on_disk` keeps this list equal to
/// the files on disk.
pub(super) const CONSOLE_FAMILY: &[(&str, &str)] = &[
    (
        "wb-console.ts",
        include_str!("../../assets/ui/wb-console.ts"),
    ),
    (
        "wb-console-api.ts",
        include_str!("../../assets/ui/wb-console-api.ts"),
    ),
    (
        "wb-console-checkout.ts",
        include_str!("../../assets/ui/wb-console-checkout.ts"),
    ),
    (
        "wb-console-close.ts",
        include_str!("../../assets/ui/wb-console-close.ts"),
    ),
    (
        "wb-console-deactivate.ts",
        include_str!("../../assets/ui/wb-console-deactivate.ts"),
    ),
    (
        "wb-console-dormancy.ts",
        include_str!("../../assets/ui/wb-console-dormancy.ts"),
    ),
    (
        "wb-console-ended.ts",
        include_str!("../../assets/ui/wb-console-ended.ts"),
    ),
    (
        "wb-console-ephemeral.ts",
        include_str!("../../assets/ui/wb-console-ephemeral.ts"),
    ),
    (
        "wb-console-feeds.ts",
        include_str!("../../assets/ui/wb-console-feeds.ts"),
    ),
    (
        "wb-console-fit.ts",
        include_str!("../../assets/ui/wb-console-fit.ts"),
    ),
    (
        "wb-console-frames.ts",
        include_str!("../../assets/ui/wb-console-frames.ts"),
    ),
    (
        "wb-console-gpu.ts",
        include_str!("../../assets/ui/wb-console-gpu.ts"),
    ),
    (
        "wb-console-input.ts",
        include_str!("../../assets/ui/wb-console-input.ts"),
    ),
    (
        "wb-console-keys.ts",
        include_str!("../../assets/ui/wb-console-keys.ts"),
    ),
    (
        "wb-console-menu.ts",
        include_str!("../../assets/ui/wb-console-menu.ts"),
    ),
    (
        "wb-console-name.ts",
        include_str!("../../assets/ui/wb-console-name.ts"),
    ),
    (
        "wb-console-paste.ts",
        include_str!("../../assets/ui/wb-console-paste.ts"),
    ),
    (
        "wb-console-place.ts",
        include_str!("../../assets/ui/wb-console-place.ts"),
    ),
    (
        "wb-console-placeholder-reads.ts",
        include_str!("../../assets/ui/wb-console-placeholder-reads.ts"),
    ),
    (
        "wb-console-placeholder.ts",
        include_str!("../../assets/ui/wb-console-placeholder.ts"),
    ),
    (
        "wb-console-press.ts",
        include_str!("../../assets/ui/wb-console-press.ts"),
    ),
    (
        "wb-console-probe.ts",
        include_str!("../../assets/ui/wb-console-probe.ts"),
    ),
    (
        "wb-console-session.ts",
        include_str!("../../assets/ui/wb-console-session.ts"),
    ),
    (
        "wb-console-sleep.ts",
        include_str!("../../assets/ui/wb-console-sleep.ts"),
    ),
    (
        "wb-console-spawn-records.ts",
        include_str!("../../assets/ui/wb-console-spawn-records.ts"),
    ),
    (
        "wb-console-spawn.ts",
        include_str!("../../assets/ui/wb-console-spawn.ts"),
    ),
    (
        "wb-console-strips.ts",
        include_str!("../../assets/ui/wb-console-strips.ts"),
    ),
    (
        "wb-console-tabs.ts",
        include_str!("../../assets/ui/wb-console-tabs.ts"),
    ),
    (
        "wb-console-take-down.ts",
        include_str!("../../assets/ui/wb-console-take-down.ts"),
    ),
    (
        "wb-console-terminal-link.ts",
        include_str!("../../assets/ui/wb-console-terminal-link.ts"),
    ),
    (
        "wb-console-terminal-socket.ts",
        include_str!("../../assets/ui/wb-console-terminal-socket.ts"),
    ),
    (
        "wb-console-terminal.ts",
        include_str!("../../assets/ui/wb-console-terminal.ts"),
    ),
    (
        "wb-console-title.ts",
        include_str!("../../assets/ui/wb-console-title.ts"),
    ),
    (
        "wb-console-touch.ts",
        include_str!("../../assets/ui/wb-console-touch.ts"),
    ),
    (
        "wb-console-veil.ts",
        include_str!("../../assets/ui/wb-console-veil.ts"),
    ),
    (
        "wb-console-worktree.ts",
        include_str!("../../assets/ui/wb-console-worktree.ts"),
    ),
    (
        "wb-stage-chrome.ts",
        include_str!("../../assets/ui/wb-stage-chrome.ts"),
    ),
    (
        "wb-stage-columns.ts",
        include_str!("../../assets/ui/wb-stage-columns.ts"),
    ),
    (
        "wb-stage-fence-gestures.ts",
        include_str!("../../assets/ui/wb-stage-fence-gestures.ts"),
    ),
    (
        "wb-stage-fence-list.ts",
        include_str!("../../assets/ui/wb-stage-fence-list.ts"),
    ),
    (
        "wb-stage-fence-tile.ts",
        include_str!("../../assets/ui/wb-stage-fence-tile.ts"),
    ),
    (
        "wb-stage-fences.ts",
        include_str!("../../assets/ui/wb-stage-fences.ts"),
    ),
    (
        "wb-stage-parts.ts",
        include_str!("../../assets/ui/wb-stage-parts.ts"),
    ),
    (
        "wb-stage-stack.ts",
        include_str!("../../assets/ui/wb-stage-stack.ts"),
    ),
    (
        "wb-stage-view.ts",
        include_str!("../../assets/ui/wb-stage-view.ts"),
    ),
    (
        "wb-stage-window-gestures.ts",
        include_str!("../../assets/ui/wb-stage-window-gestures.ts"),
    ),
    (
        "wb-stage-window.ts",
        include_str!("../../assets/ui/wb-stage-window.ts"),
    ),
    ("wb-desk.ts", include_str!("../../assets/ui/wb-desk.ts")),
    (
        "wb-desk-converge.ts",
        include_str!("../../assets/ui/wb-desk-converge.ts"),
    ),
    (
        "wb-desk-detach-notes.ts",
        include_str!("../../assets/ui/wb-desk-detach-notes.ts"),
    ),
    (
        "wb-desk-detach.ts",
        include_str!("../../assets/ui/wb-desk-detach.ts"),
    ),
    (
        "wb-desk-flush.ts",
        include_str!("../../assets/ui/wb-desk-flush.ts"),
    ),
    (
        "wb-desk-folds.ts",
        include_str!("../../assets/ui/wb-desk-folds.ts"),
    ),
    (
        "wb-desk-history.ts",
        include_str!("../../assets/ui/wb-desk-history.ts"),
    ),
    (
        "wb-desk-peer.ts",
        include_str!("../../assets/ui/wb-desk-peer.ts"),
    ),
    (
        "wb-desk-popup-message.ts",
        include_str!("../../assets/ui/wb-desk-popup-message.ts"),
    ),
    (
        "wb-desk-popups.ts",
        include_str!("../../assets/ui/wb-desk-popups.ts"),
    ),
    (
        "wb-desk-records.ts",
        include_str!("../../assets/ui/wb-desk-records.ts"),
    ),
    (
        "wb-desk-restore.ts",
        include_str!("../../assets/ui/wb-desk-restore.ts"),
    ),
    (
        "wb-desk-sink.ts",
        include_str!("../../assets/ui/wb-desk-sink.ts"),
    ),
    (
        "wb-desk-sync.ts",
        include_str!("../../assets/ui/wb-desk-sync.ts"),
    ),
];

/// The texts of `CONSOLE_FAMILY`, joined in its order. A pin on console text
/// reads this, so a move between family modules does not move the pin
/// (#621).
pub(super) fn console_family() -> String {
    CONSOLE_FAMILY.iter().map(|(_, text)| *text).collect()
}

/// The group of a console family module in the order of `CONSOLE_FAMILY`, or
/// `None` for a module outside the family. `wb-consoles-tab.ts` is outside:
/// the rule needs the hyphen after `wb-console`.
fn console_family_group(name: &str) -> Option<u8> {
    if !has_extension(name, "ts") || name.ends_with(".d.ts") {
        return None;
    }
    if name == "wb-console.ts" {
        Some(0)
    } else if name.starts_with("wb-console-") {
        Some(1)
    } else if name.starts_with("wb-stage-") {
        Some(2)
    } else if name == "wb-desk.ts" {
        Some(3)
    } else if name.starts_with("wb-desk-") {
        Some(4)
    } else {
        None
    }
}

/// #621: a new console family module cannot be left out of the pins that
/// read the family, because this test compares the list with the disk.
// pin: the console family holds every console module —
// include_str! needs each path written.
#[test]
fn the_console_family_lists_every_module_on_disk() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/ui");
    let mut on_disk: Vec<(u8, String)> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("reading {}: {e}", dir.display()))
        .map(|entry| {
            entry
                .unwrap_or_else(|e| panic!("reading an entry of {}: {e}", dir.display()))
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter_map(|name| console_family_group(&name).map(|group| (group, name)))
        .collect();
    on_disk.sort();
    let on_disk: Vec<&str> = on_disk.iter().map(|(_, name)| name.as_str()).collect();
    let listed: Vec<&str> = CONSOLE_FAMILY.iter().map(|(name, _)| *name).collect();
    assert_eq!(
        listed, on_disk,
        "CONSOLE_FAMILY in crates/ralphy-daemon/src/tests/families.rs must list every \
         console family module under assets/ui, in its order: add it to CONSOLE_FAMILY"
    );
}
