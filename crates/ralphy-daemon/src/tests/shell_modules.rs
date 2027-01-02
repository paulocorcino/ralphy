//! The shell family (#621, ADR-0073): the modules whose text a pin reads, and the
//! test that keeps the list equal to `main.ts`.

use super::*;

/// The shell family (#621, ADR-0073, the amendment of 2026-10-11): `app.ts`,
/// then `wb-wire.ts` and `wb-icon.ts` once they exist, then every module that
/// `main.ts` imports a registered Alpine component or Alpine store from,
/// sorted, as `(name, text)`. `app.ts` comes first: a scoped pin finds the
/// first match in the joined text, and every slice the pins take was measured
/// inside `app.ts` when the family was made.
/// `the_shell_family_lists_every_module_on_disk` keeps this list equal to
/// `main.ts`.
pub(super) const SHELL_FAMILY: &[(&str, &str)] = &[
    ("app.ts", include_str!("../../assets/ui/app.ts")),
    ("wb-wire.ts", include_str!("../../assets/ui/wb-wire.ts")),
    ("wb-icon.ts", include_str!("../../assets/ui/wb-icon.ts")),
    (
        "wb-account.ts",
        include_str!("../../assets/ui/wb-account.ts"),
    ),
    (
        "wb-add-project-dialog.ts",
        include_str!("../../assets/ui/wb-add-project-dialog.ts"),
    ),
    (
        "wb-attention.ts",
        include_str!("../../assets/ui/wb-attention.ts"),
    ),
    (
        "wb-automatic-sleep.ts",
        include_str!("../../assets/ui/wb-automatic-sleep.ts"),
    ),
    (
        "wb-automatic-start.ts",
        include_str!("../../assets/ui/wb-automatic-start.ts"),
    ),
    (
        "wb-board-store.ts",
        include_str!("../../assets/ui/wb-board-store.ts"),
    ),
    ("wb-board.ts", include_str!("../../assets/ui/wb-board.ts")),
    (
        "wb-branch-dialog.ts",
        include_str!("../../assets/ui/wb-branch-dialog.ts"),
    ),
    (
        "wb-changes-panel.ts",
        include_str!("../../assets/ui/wb-changes-panel.ts"),
    ),
    (
        "wb-checkouts-store.ts",
        include_str!("../../assets/ui/wb-checkouts-store.ts"),
    ),
    (
        "wb-cloud-restore.ts",
        include_str!("../../assets/ui/wb-cloud-restore.ts"),
    ),
    (
        "wb-cloud-storage.ts",
        include_str!("../../assets/ui/wb-cloud-storage.ts"),
    ),
    (
        "wb-connection-store.ts",
        include_str!("../../assets/ui/wb-connection-store.ts"),
    ),
    (
        "wb-console-menu.ts",
        include_str!("../../assets/ui/wb-console-menu.ts"),
    ),
    (
        "wb-console-tabs.ts",
        include_str!("../../assets/ui/wb-console-tabs.ts"),
    ),
    (
        "wb-consoles-tab-menus.ts",
        include_str!("../../assets/ui/wb-consoles-tab-menus.ts"),
    ),
    (
        "wb-consoles-tab.ts",
        include_str!("../../assets/ui/wb-consoles-tab.ts"),
    ),
    (
        "wb-consoles-view.ts",
        include_str!("../../assets/ui/wb-consoles-view.ts"),
    ),
    (
        "wb-containers-detail.ts",
        include_str!("../../assets/ui/wb-containers-detail.ts"),
    ),
    (
        "wb-containers-logs.ts",
        include_str!("../../assets/ui/wb-containers-logs.ts"),
    ),
    (
        "wb-containers-object-detail.ts",
        include_str!("../../assets/ui/wb-containers-object-detail.ts"),
    ),
    (
        "wb-containers-objects.ts",
        include_str!("../../assets/ui/wb-containers-objects.ts"),
    ),
    (
        "wb-containers-origin.ts",
        include_str!("../../assets/ui/wb-containers-origin.ts"),
    ),
    (
        "wb-containers-pull.ts",
        include_str!("../../assets/ui/wb-containers-pull.ts"),
    ),
    (
        "wb-containers-rail.ts",
        include_str!("../../assets/ui/wb-containers-rail.ts"),
    ),
    (
        "wb-containers-removal.ts",
        include_str!("../../assets/ui/wb-containers-removal.ts"),
    ),
    (
        "wb-containers-removing.ts",
        include_str!("../../assets/ui/wb-containers-removing.ts"),
    ),
    (
        "wb-containers-setting.ts",
        include_str!("../../assets/ui/wb-containers-setting.ts"),
    ),
    (
        "wb-containers-several.ts",
        include_str!("../../assets/ui/wb-containers-several.ts"),
    ),
    (
        "wb-containers-stats.ts",
        include_str!("../../assets/ui/wb-containers-stats.ts"),
    ),
    (
        "wb-containers-ticks-store.ts",
        include_str!("../../assets/ui/wb-containers-ticks-store.ts"),
    ),
    (
        "wb-containers.ts",
        include_str!("../../assets/ui/wb-containers.ts"),
    ),
    (
        "wb-devices.ts",
        include_str!("../../assets/ui/wb-devices.ts"),
    ),
    (
        "wb-files-upload.ts",
        include_str!("../../assets/ui/wb-files-upload.ts"),
    ),
    ("wb-files.ts", include_str!("../../assets/ui/wb-files.ts")),
    ("wb-help.ts", include_str!("../../assets/ui/wb-help.ts")),
    (
        "wb-host-updates-store.ts",
        include_str!("../../assets/ui/wb-host-updates-store.ts"),
    ),
    (
        "wb-hosts-dialog.ts",
        include_str!("../../assets/ui/wb-hosts-dialog.ts"),
    ),
    (
        "wb-idle-agents.ts",
        include_str!("../../assets/ui/wb-idle-agents.ts"),
    ),
    (
        "wb-login-neighbors.ts",
        include_str!("../../assets/ui/wb-login-neighbors.ts"),
    ),
    (
        "wb-login-notice.ts",
        include_str!("../../assets/ui/wb-login-notice.ts"),
    ),
    ("wb-login.ts", include_str!("../../assets/ui/wb-login.ts")),
    (
        "wb-machine-store.ts",
        include_str!("../../assets/ui/wb-machine-store.ts"),
    ),
    (
        "wb-modals-store.ts",
        include_str!("../../assets/ui/wb-modals-store.ts"),
    ),
    (
        "wb-move-dialog.ts",
        include_str!("../../assets/ui/wb-move-dialog.ts"),
    ),
    (
        "wb-neighbor-bar.ts",
        include_str!("../../assets/ui/wb-neighbor-bar.ts"),
    ),
    (
        "wb-palette.ts",
        include_str!("../../assets/ui/wb-palette.ts"),
    ),
    (
        "wb-projects-store.ts",
        include_str!("../../assets/ui/wb-projects-store.ts"),
    ),
    (
        "wb-properties-dialog.ts",
        include_str!("../../assets/ui/wb-properties-dialog.ts"),
    ),
    (
        "wb-quota-setting.ts",
        include_str!("../../assets/ui/wb-quota-setting.ts"),
    ),
    (
        "wb-release-dialogs.ts",
        include_str!("../../assets/ui/wb-release-dialogs.ts"),
    ),
    (
        "wb-release-store.ts",
        include_str!("../../assets/ui/wb-release-store.ts"),
    ),
    (
        "wb-resources-ports.ts",
        include_str!("../../assets/ui/wb-resources-ports.ts"),
    ),
    (
        "wb-resources-top.ts",
        include_str!("../../assets/ui/wb-resources-top.ts"),
    ),
    (
        "wb-resources.ts",
        include_str!("../../assets/ui/wb-resources.ts"),
    ),
    (
        "wb-runs-panel.ts",
        include_str!("../../assets/ui/wb-runs-panel.ts"),
    ),
    (
        "wb-runs-store.ts",
        include_str!("../../assets/ui/wb-runs-store.ts"),
    ),
    (
        "wb-security-dialog.ts",
        include_str!("../../assets/ui/wb-security-dialog.ts"),
    ),
    (
        "wb-settings-dialog.ts",
        include_str!("../../assets/ui/wb-settings-dialog.ts"),
    ),
    (
        "wb-setup-bar.ts",
        include_str!("../../assets/ui/wb-setup-bar.ts"),
    ),
    ("wb-setup.ts", include_str!("../../assets/ui/wb-setup.ts")),
    (
        "wb-spend-panel.ts",
        include_str!("../../assets/ui/wb-spend-panel.ts"),
    ),
    (
        "wb-tabs-store.ts",
        include_str!("../../assets/ui/wb-tabs-store.ts"),
    ),
    (
        "wb-telegram-setup.ts",
        include_str!("../../assets/ui/wb-telegram-setup.ts"),
    ),
    (
        "wb-uploads-store.ts",
        include_str!("../../assets/ui/wb-uploads-store.ts"),
    ),
    (
        "wb-vault-cloud-conflict.ts",
        include_str!("../../assets/ui/wb-vault-cloud-conflict.ts"),
    ),
    (
        "wb-vault-cloud.ts",
        include_str!("../../assets/ui/wb-vault-cloud.ts"),
    ),
    (
        "wb-vault-command.ts",
        include_str!("../../assets/ui/wb-vault-command.ts"),
    ),
    (
        "wb-vault-conflict.ts",
        include_str!("../../assets/ui/wb-vault-conflict.ts"),
    ),
    (
        "wb-vault-dialog.ts",
        include_str!("../../assets/ui/wb-vault-dialog.ts"),
    ),
    (
        "wb-vault-entries.ts",
        include_str!("../../assets/ui/wb-vault-entries.ts"),
    ),
    (
        "wb-vault-outside.ts",
        include_str!("../../assets/ui/wb-vault-outside.ts"),
    ),
    (
        "wb-vault-password.ts",
        include_str!("../../assets/ui/wb-vault-password.ts"),
    ),
    (
        "wb-vault-profiles.ts",
        include_str!("../../assets/ui/wb-vault-profiles.ts"),
    ),
    (
        "wb-vault-restore.ts",
        include_str!("../../assets/ui/wb-vault-restore.ts"),
    ),
    (
        "wb-vault-secrets.ts",
        include_str!("../../assets/ui/wb-vault-secrets.ts"),
    ),
    (
        "wb-vault-store.ts",
        include_str!("../../assets/ui/wb-vault-store.ts"),
    ),
    (
        "wb-vault-uses.ts",
        include_str!("../../assets/ui/wb-vault-uses.ts"),
    ),
    (
        "wb-vault-view.ts",
        include_str!("../../assets/ui/wb-vault-view.ts"),
    ),
    (
        "wb-worktrees-dialog.ts",
        include_str!("../../assets/ui/wb-worktrees-dialog.ts"),
    ),
];

/// The texts of `SHELL_FAMILY`, joined in its order. A pin on shell text reads
/// this, so a move from `app.ts` to a component or a store of the family does
/// not move the pin (#621).
pub(super) fn shell_family() -> String {
    SHELL_FAMILY.iter().map(|(_, text)| *text).collect()
}

/// #621: a module that `main.ts` registers with Alpine cannot be left out of
/// the pins that read the shell family, because this test builds the list
/// from `main.ts` and the disk.
// pin: the shell family holds every module main.ts registers —
// include_str! needs each path written.
#[test]
fn the_shell_family_lists_every_module_on_disk() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/ui");
    let main_path = dir.join("main.ts");
    let main = std::fs::read_to_string(&main_path)
        .unwrap_or_else(|e| panic!("reading {}: {e}", main_path.display()));
    // The module of each name a one-line import of `main.ts` gives
    // (`static_imports` reads only one-line imports too).
    let import =
        regex::Regex::new(r#"(?m)^import \{([^}]*)\} from "\./([^"]+)";"#).expect("valid regex");
    let mut module_of = std::collections::HashMap::new();
    for cap in import.captures_iter(&main) {
        for part in cap[1].split(',') {
            if let Some(name) = part.split_whitespace().last() {
                module_of.insert(name.to_owned(), cap[2].to_string());
            }
        }
    }
    let register =
        regex::Regex::new(r#"Alpine\.(?:data|store)\(\s*"[^"]+"\s*,\s*([A-Za-z_$][\w$]*)"#)
            .expect("valid regex");
    let mut registered = std::collections::BTreeSet::new();
    for cap in register.captures_iter(&main) {
        let factory = &cap[1];
        let module = module_of.get(factory).unwrap_or_else(|| {
            panic!("main.ts registers {factory}, and no one-line import of main.ts gives it")
        });
        registered.insert(module.clone());
    }
    assert!(
        registered.contains("app.ts"),
        "main.ts must register the shell from app.ts"
    );
    let mut expected = vec!["app.ts".to_owned()];
    for front in ["wb-wire.ts", "wb-icon.ts"] {
        if dir.join(front).is_file() {
            expected.push(front.to_owned());
        }
    }
    let rest: Vec<String> = registered
        .into_iter()
        .filter(|module| !expected.contains(module))
        .collect();
    expected.extend(rest);
    let listed: Vec<&str> = SHELL_FAMILY.iter().map(|(name, _)| *name).collect();
    assert_eq!(
        listed, expected,
        "SHELL_FAMILY in crates/ralphy-daemon/src/tests/shell_modules.rs must list app.ts, \
         then wb-wire.ts \
         and wb-icon.ts when they exist, then every module main.ts registers an Alpine \
         component or Alpine store from, sorted: add the module to SHELL_FAMILY"
    );
    for (name, text) in SHELL_FAMILY {
        let path = dir.join(name);
        let on_disk = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
        assert_eq!(
            *text, on_disk,
            "the SHELL_FAMILY entry {name} must include the text of {name}"
        );
    }
}
