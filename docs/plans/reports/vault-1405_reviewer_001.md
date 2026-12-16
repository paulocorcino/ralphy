# pass-with-fixes

## Reviewer verdict


Diff range: ab0839a3d..f996aad0a (branch feat/vault-1405, PR #1414).

## Verdict: pass-with-notes

Every check C1.1–C7.8 has a green proof (verify-all stamps at 7f86a1324; HEAD f996aad0a only changes
the Linux timing of `vault_cli_shell.rs`) and a located assertion. No hidden value leaks through any
reply or CLI output that I found (`--dry-run` and `vault shell` included). Fault injection killed 2 of
5 mutants; the 3 survivors are test gaps, not wrong behaviour today. One older defect that D2a makes
visible (agent worktrees still listed as vault checkouts) affects the Stage 3 request. Nothing blocks
the merge.

## Check table

| Check | Proof run | Evidence: `file:line` and assertion | Result |
|---|---|---|---|
| C1.1 | stamp stage-1 | `crates/ralphy-daemon/ui-tests/wb-vault-secrets.test.mjs:340` `assert.equal(valueIn(kept, placeholderBinding()), "••••••••")`; `:341` eye `x-show` true; `:344` `"Value"`; `:345` eye `x-show` false | proven |
| C1.2 | stamp | `wb-vault-secrets.test.mjs:354` `assert.deepEqual(payload.fields[1], { name: "value", kind: "hidden" })` (no `value` key) | proven |
| C1.3 | stamp | `wb-vault-secrets.test.mjs:364` reveal payload `{ repo, secret: "api", field: "value" }`; `:365` `row.value === REVEALED`; `:369` saved `value: \`${REVEALED}-edited\`` | proven |
| C1.4 | stamp | `wb-vault-secrets.test.mjs:380` and `:385` `JSON.stringify(secrets.form).includes(REVEALED) === false` after cancel and after close | proven |
| C1.5 | grep | `changelog.d/1404.md:2` `kind: internal` | proven |
| C2.1 | stamp stage-2 | `crates/ralphy-daemon/src/vault/tests/out_of_git.rs:86` `exclude_lines() == 1`; `:89` still 1 after open; `:90` `status() == ""`; `:97` ignoring repo `== 0`; `:98` status empty | proven |
| C2.2 | stamp | `out_of_git.rs:157` list from the worktree contains `config/app.env`; `:159` primary's `entries[0].path == "config/app.env"`; `:160` `!worktree.join(FILE_NAME).exists()` | proven |
| C2.3 | stamp | `vault/tests/locate.rs:55` `assert_eq!(found, canonical(project.path()))` | proven |
| C2.4 | stamp | `vault/tests/changed.rs:126,129,133` `scene.kept() == scene.root()` after create, add, secret save; `:127` owner-only | proven |
| C2.5 | stamp | `changed.rs:143` `state == "changed"`; `:146` `assert_code(&added, "vault-changed")`; `:147` `root() == older` | proven |
| C2.6 | stamp | `changed.rs:159` `root() == older`; `:160` `kept() == older`; `:161` state `"open"` | proven |
| C2.7 | stamp | `changed.rs:171` `pick("other")` → `vault-bad-options`; `:172` root unchanged; `:176` `root() == saved` | proven |
| C2.8 | stamp | `changed.rs:187` `state == "gone"`; `:190` `root() == saved` after `pick("saved")` | proven |
| C2.9 | stamp | `changed.rs:203` `assert_eq!(scene.root(), older, "the capture wrote nothing")` (the capture finds the checkout through the key store, so the test is not vacuous) | proven |
| C2.10 | stamp | `changed.rs:220` both `modified` strings; `:223` disk counts `(0,0)`; `:235` `opens == false`; `:237` no `entries`/`secrets` keys | proven |
| C2.11 | stamp | `changed.rs:247` state `"open"`; `:248` `kept() == root()` | proven |
| C2.12 | stamp | `out_of_git.rs:105,107,109` `tracked` false, true after `git add -f`, false after `git rm --cached` | proven |
| C2.13 | stamp | `vault/tests/conflict.rs:240` `contents(&body, ENV) == [BASE, THEIRS, ON_DISK]` and `:235` shared fixture `vault.pick.json` | proven |
| C3.1 | stamp stage-3 | `vault/cloud/pending/only_here_tests.rs:48–49` request `vault-only-here:<id>` found, `kind == Kind::VaultOnlyHere` | proven |
| C3.2 | stamp | `only_here_tests.rs:63` none before; `:74` `only_here_request(...).is_some()` after exclude | proven |
| C3.3 | stamp | `only_here_tests.rs:82` some before send; `:88` `is_none()` after send | proven (no `red:` line, see findings) |
| C3.4 | stamp | `only_here_tests.rs:118` `listed(...) == none()` after dismiss; `:121` same with a new `Dismissals` from the store | proven (no `red:` line; `open[0]` kind not asserted) |
| C3.5 | stamp | `only_here_tests.rs:130` `is_none()`; `:137` `found.is_empty()` | proven (no `red:` line) |
| C3.6 | stamp | `attention/telegram/tests.rs:285` `what(&only_here, &Context::default()) == None` | proven (no `red:` line) |
| C3.7 | stamp | `ui-tests/wb-attention-cloud.test.mjs:63` `nameOf == "plain"`; `:64` `kindOf == "This vault is only on this computer."`; `:67` act sends `workbench:vault-check` | proven |
| C4.1 | stamp stage-4 | `vault/tests/cli_profiles.rs:91` profiles `["dev","prod"]`; `:93` no `profiles` key; `:95` round trip; `:99` version-1 body reads empty | proven |
| C4.2 | stamp | `src/tests/vault_profiles_access.rs:37` failure `vault-operator-only`; `:44` profiles still `["dev"]` | proven |
| C4.3 | stamp | `cli_profiles.rs:108` `["dev","prod"]` in `vault.secrets`; `:111` save to `["dev"]` | proven |
| C4.4 | stamp | `cli_profiles.rs:122,124` `vault-bad-profile` for `Prod`, `a b`, 33 chars (save and env); `:127` unchanged; `:130` 32 chars accepted | proven |
| C4.5 | stamp | `cli_profiles.rs:139` `names(&reply) == ["WEB_TOKEN"]` | proven |
| C4.6 | stamp | `cli_profiles.rs:151` `["MISC_TOKEN","PAY_TOKEN"]`; `:155` `["PAY_TOKEN"]` once | proven |
| C4.7 | stamp | `cli_profiles.rs:164` `vault-same-variable`; `:165` `!uses_path().exists()` | proven |
| C4.8 | stamp | `cli_profiles.rs:180` no `value` key; `:188` `(name, secret)` pairs; `:189` no `correct-horse`; `:190` no record | proven |
| C4.9 | stamp | `cli_profiles.rs:204–212` `verb "run"`, `profile "prod"`, `cwd`, `in` | proven |
| C4.10 | stamp | `cli_profiles.rs:222` own folder `vault-missing`; `:232` secrets `["web","pay","misc"]` via `in` | proven |
| C4.11 | stamp | `cli_profiles.rs:246` `vault-in-from-worktree` | proven |
| C4.12 | stamp | `cli_profiles.rs:258` `assert_eq!(by_in, by_cwd)` (`vault-folder-outside-projects` at `:255`) | proven |
| C4.13 | stamp | `crates/ralphy-cli/tests/verbs/vault_cli_run.rs:121` `DEV_ONLY=dev-text-c413`; `:122` no `PROD_ONLY` | proven |
| C4.14 | stamp | `vault_cli_run.rs:147` non-zero; `:149` `!marker.exists()` | proven |
| C4.15 | stamp | `vault_cli_run.rs:162–163` `WEB_TOKEN  from web`, `SITE_URL  from site`; `:167` neither value in stdout or stderr | proven |
| C5.1 | stamp stage-5 | `ui-tests/wb-vault-conflict.test.mjs:51` labels `["File on disk","Last saved by Ralphy"]`; `:55` `vault.pick` `{ side: "saved" }` | proven |
| C5.2 | stamp | `wb-vault-conflict.test.mjs:71` notice `⚠ The vault file was deleted.`; `:74` `vault.pick` `{ side: "saved" }` | proven |
| C5.3 | stamp | `wb-vault-conflict.test.mjs:82` two `Keep this`; `:84` `["This branch","Merged branch"]` | proven |
| C5.4 | stamp | `ui-tests/wb-vault-dialog.test.mjs:138` `⚠ This vault is saved in git.`; `:142` `changes.untrack` `paths: [".ralphy.vault"]`; `:147` `✓ Removed from git. Commit to finish.` | proven |
| C5.5 | stamp | `wb-vault-dialog.test.mjs:154` `shown(dialog, "vault-git") === false` | proven |
| C5.6 | grep (re-run) | no match in `crates/ralphy-daemon` or `crates/xtask/tests` | proven |
| C5.7 | grep | `docs/DESIGN-SYSTEM.md:331` `.vault-choice` | proven |
| C6.1 | stamp stage-6 | `crates/ralphy-cli/tests/verbs/vault_cli_shell.rs:150` non-zero; `:151` stderr has `ralphy vault run`; `:153` no record of uses | proven |
| C6.2 | stamp | `vault_cli_shell.rs:163` `DEV_ONLY={DEV_VALUE}`; `:165` `RALPHY_VAULT={SLUG}/dev` | proven |
| C6.3 | stamp | `vault_cli_shell.rs:181` the line before the helper's output equals `Vault {SLUG} · profile dev · DEV_ONLY` (exact, so no value) | proven |
| C6.4 | stamp | `vault/tests/cli_profiles.rs:275` `verb == "shell"`; `:276` `profile == "prod"` | proven |
| C6.5 | stamp | `ui-tests/wb-vault-uses.test.mjs:85` `pwsh · profile prod` | proven |
| C6.6 | grep (re-run) | no `fn default_shell` in `session/spec/console.rs` | proven |
| C7.1 | stamp stage-7 | `ui-tests/wb-vault-profiles.test.mjs:125` chips `["dev","prod"]`; `:128` `[{ text: "No profile", cls: { none: true } }]` | proven |
| C7.2 | stamp | `wb-vault-profiles.test.mjs:139` save `profiles: ["dev","prod"]`; `:146` `["dev","prod","qa"]` | proven |
| C7.3 | stamp | `wb-vault-profiles.test.mjs:153` menu `["dev"]` | proven |
| C7.4 | stamp | `wb-vault-profiles.test.mjs:163` first not shown; `:164` second shows `⚠ DATABASE_URL is also in "Database" for dev.` | proven (see surviving mutant M3) |
| C7.5 | stamp | `ui-tests/wb-vault-command.test.mjs:87,89` the two commands; `:97` clipboard `["ralphy vault run --profile prod -- "]` | proven |
| C7.6 | stamp | `wb-vault-command.test.mjs:102,104` variable lines per profile | proven |
| C7.7 | stamp | `wb-vault-command.test.mjs:113` `{ repo: "o/r", plain: true, command: "ralphy vault shell --profile prod" }` | proven |
| C7.8 | grep | `docs/DESIGN-SYSTEM.md:370` `.vault-profile-chip`; `:384` `.vault-command` | proven |

All nine fragments (`changelog.d/1404,1406–1413.md`) say `kind: internal`.

## Fault injection table

Scratch tree `.claude/worktrees/vault-1405-review` at f996aad0a, own `target/`; each mutation was
reverted, the tree's `target/` deleted and the tree removed.

| file:line | mutation | proof run | failed? |
|---|---|---|---|
| `crates/ralphy-daemon/src/vault/capture/vault_file.rs:183` | `keep_root` on a gone vault keeps the copy: `None => keys.forget_last(checkout)` → `None => Ok(())` | `nextest -p ralphy-daemon` changed, conflict, out_of_git, keystore, cloud_sender, only_here (52 tests) | yes, but only `peer::cloud_sender::pending_tests::a_vault_created_on_a_peer_after_start_is_sent`, through its helper. No vault test pins "pick disk on a gone vault" |
| `crates/ralphy-daemon/src/vault/verbs/cli.rs:162` | no flag means `dev` also when `secrets` are named: `named.is_empty().then(..)` → `Some(DEV_PROFILE)` | `nextest -p ralphy-daemon` `vault::tests::cli*`, access tests (33); `-p ralphy-cli` `vault_cli*` (15) | yes, in the daemon (`cli::the_replies_of_the_cli_verbs_are_their_shared_fixtures`, `cli_env::each_env_and_set_is_recorded_without_the_environment`). The CLI suite missed it |
| `crates/ralphy-daemon/assets/ui/wb-vault-profiles.ts:80` | the collision ignores the profile: `(s) => isIn(s, profile) && variablesOf(s)…` → `(s) => variablesOf(s)…` | `node --test --test-name-pattern="collision\|profile\|command panel"` (9 tests) | **no** (survived) |
| `crates/ralphy-cli/src/vault/run.rs:147` | the dry-run marker is inverted: `var_os(..).is_some()` → `.is_none()` | `nextest -p ralphy-cli -E 'test(/vault_cli/)'` (15 tests); no other test has the text | **no** (survived) |
| `crates/ralphy-daemon/src/vault/verbs/open.rs:77–78` | `vault.create` accepted over a gone vault: `Gone` moved into the `Missing` arm | `nextest -p ralphy-daemon -E 'test(/vault/) \| test(/cloud/)'` (274 tests) | **no** (survived) |

## Findings

| file:line | severity | description | suggested fix |
|---|---|---|---|
| `crates/ralphy-daemon/src/vault/verbs/open.rs:76–82` | medium | Surviving mutant M5. Nothing tests that `vault.create` is refused on a `gone` vault. If this refusal goes, `write_first` → `keep_last` writes over the kept copy, which is the only remaining copy of the deleted vault (data loss). Stage 2 recorded the rule as a decision but did not test it. | Add to `vault/tests/changed.rs`: delete the root file, `vault.create` → `vault-changed`, kept copy bytes unchanged. Mechanical. |
| `crates/ralphy-daemon/assets/ui/wb-vault-profiles.ts:80` | low | Surviving mutant M3. C7.4 only uses two secrets that are both in `dev`. Nothing pins that a variable name shared across two *different* profiles gives no line, so a regression would show false warnings. | Extend C7.4 (or add a test) with a third secret in `prod` that has the same variable, and assert that its line is hidden. Mechanical. |
| `crates/ralphy-cli/src/vault/run.rs:145–152` | low | Surviving mutant M4. The `(replaces the environment)` marker of `--dry-run` (plan Stage 4 order step 6) has no test. An inverted check would label every variable wrongly. | In C4.15, set one variable (for example `SITE_URL`) in the child environment and assert that only its line ends with `(replaces the environment)`. Mechanical. |
| `crates/ralphy-daemon/src/vault/capture/vault_file.rs:178–185`, `vault/changed.rs:86–97` | low | Only an incidental peer test helper covers `vault.pick` `disk` on a gone vault, which deletes the kept copy (this is the parent's flagged point). This is deliberate: the ADE offers only Restore for `gone` (C5.2 asserts `choosing() === false`), the verb is operator-only, and the ADE pick asks to confirm. Also, unlike the D16 pick (`<id>.other.ralphy.vault`), a D2c pick keeps no copy of the side it discards, so `saved` overwrites the outside file and `disk` overwrites the kept copy. | Add a direct test of `pick("disk")` on `gone` (state becomes `none`, no kept copy). Whether the discarded side should be kept like D16's other side is a design choice. |
| `crates/ralphy-daemon/src/vault/cloud/for_main.rs:105–110` (used by `cloud/pending.rs` `only_here`) | medium | `vault_checkouts` still lists agent worktrees (the point the stages noticed). Under D2a a `.ralphy.vault` in an agent worktree is an ordinary file, for example the checked-out copy of a vault that git used to track. It is still listed in the cloud list and fed to `only_here`, so the Stage 3 request can be raised for a worktree copy, or twice under one `vault-only-here:<id>` (the id comes from the file header and equals the primary's). It can also be offered to the cloud sender. | Drop `worktrees(slug, &primary)` from `vault_checkouts` (and the `checkout` column's worktree case), and add a test with a stray vault file in a worktree. Needs a small design choice: the cloud list's worktree rows go away. |
| `crates/ralphy-daemon/src/vault/cloud/pending/only_here_tests.rs` (commit 3497ef662) | low | C3.3–C3.7 have no `red:` line in the commit body (only C3.1 and C3.2), against the global rule "every new test is seen red alone". C3.4 also asserts `open.len() == 1` but not `open[0].kind == Kind::VaultOnlyHere`. | Add the kind assertion. Red lines cannot be added after the fact without rewriting history; record it in the reviewer file. Mechanical for the assertion. |
| `crates/ralphy-daemon/assets/ui/wb-vault-entries.ts:29,58,90` | info | The `vault-ignored` warning kind is dead: Stage 2 stopped sending it, by a recorded decision that I agree with (every vault is now excluded). | Remove the case in a later clean-up. Mechanical. Outside the plan's file lists. |
| `crates/ralphy-daemon/src/vault/verbs.rs:318–333` (`cli_folder`) | info | The refusal of `--in` from an agent worktree depends on the `cwd` the client sends. A bearer can send another `cwd` and skip it. This does not widen reach: a bearer could already name any registered folder through `cwd`, and the bearer verb set (`list/show/env/set/add`) is unchanged. `vault.pick`, `vault.secret.save` (profiles) and `vault.sides` stay operator-only (C4.2, `access.rs:92–122`). So the refusal guides agents and is not a security boundary. | None needed. Optionally say so in `docs/vault.md`. |
| `crates/ralphy-cli/src/vault/shell.rs:30–35` | low | The daemon records the `shell` use before the reply, and only then does the CLI fail when the reply has no `repo` (the registry did not read). This leaves a recorded shell use for a shell that never started. | Fall back to the folder name, or omit `RALPHY_VAULT`, instead of failing. Small design choice. |
| `crates/ralphy-cli/src/vault/shell.rs:20` | info | The guard checks only stdin. A caller with a terminal stdin and piped stdout gets clear values in its captured output. This is accepted by D18 (`vault shell` is not masked) and documented. The opening line prints names only (C6.3 asserts the exact line). | None. |
| `crates/ralphy-daemon/src/vault/capture/vault_file.rs:65–71` | info | One `info` line is logged on *every* read of a changed or gone vault, not once per change. The ADE polling `vault.state` repeats it. It holds the vault id only, never bytes. | Optionally log at `debug` after the first line. Design choice, very low priority. |
| `crates/ralphy-proc-util/src/shell.rs:27–40` | info | On Windows the CLI swallows Ctrl+C and Ctrl+Break while the shell runs (parent's point). This is deliberate and documented; the handler is not inherited, so the shell still gets them. `CTRL_CLOSE_EVENT` still ends the process, which is correct. The manual Ctrl+C check on Windows and Linux is still open (human-required, Stage 6 report). | None. Run the manual check. |

Parent's other points, verified:
- Stage 4 `Use.cwd` beside `profile`/`in`: serde default, written only with `in` (`cli.rs:382–385`). It is recorded as a decision, and its shape adds to the door without breaking it. OK.
- A valid profile that no secret uses gives no variables and is not refused. The CLI warns (`run.rs` "the vault gives this command no variable"). OK.
- Stage 6 `vault.env` reply adds `repo` and `profile` only with `shell: true`, so the `run` fixture is unchanged. The lowercase error text follows `err-lowercase-msg`. OK.
- Stage 7 `variableName` (`wb-vault-profiles.ts:63–67`) matches `variable_name` (`cli.rs:282–296`) today: own `env`, else `<secret>_<field>`, ASCII alphanumerics upper-cased, the rest `_`. The rule now lives in two places (maintainability). The fix the stage noticed, a `variable` field in the `vault.secrets` reply, is right for a later change. The form save not sending `profiles` is safe because `profile_payload` absent keeps the secret's own (`verbs/secrets.rs:165–172`).
- `peer_reply_pin.rs`: the ratchet ran green in the e2e `gate --fast` and xtask suite. Nothing more checked.

Security summary: no reply or output carries a hidden value. `--dry-run` replies with `{name, secret}` only (`cli.rs` `source_view`, C4.8/C4.15). Log lines carry counts and vault ids. The kept copy is written owner-only (`keystore.rs` `keep_last` → `write_owner_only`, C2.4 asserts `is_owner_only`). The profile name rule is ASCII-only, so `len()` in bytes is the right bound. The ADE console command carries only daemon-checked profile names.

## Arbiter classification

The parent ran the arbiter's decision tree over the findings.

| file:line | Severity | Class | Defect? | Mechanical + in scope? | Reason |
|---|---|---|---|---|---|
| `vault/verbs/open.rs:76-82` | medium | must-fix | yes (data integrity: no test keeps create from writing over the only copy) | yes (one test, `vault/tests/changed.rs`) | a surviving mutant on a data-loss path |
| `vault/cloud/for_main.rs:105-110` | medium | open | yes (D2a: one vault per repo) | no (the worktree rows of the cloud list go away) | resolved by the parent, below |
| `wb-vault-profiles.ts:80` | low | must-fix | yes (C7.4 claim: a collision is per profile; the mutant survived) | yes (`wb-vault-profiles.test.mjs`) | a surviving mutant |
| `ralphy-cli/src/vault/run.rs:145-152` | low | must-fix | yes (the `--dry-run` contract of D11; the mutant survived) | yes (`vault_cli_run.rs`) | a surviving mutant |
| `vault_file.rs:178-185`, `changed.rs:86-97` | low | must-fix | yes (data lifecycle of the kept copy had no direct test) | yes (`vault/tests/changed.rs`) | covered only through a peer test |
| Stage 3 commit, C3.4 | low | must-fix (the kind assertion) | yes (C3.4 did not check the kind) | yes (`only_here_tests.rs`) | the missing `red:` lines of C3.3-C3.7 are history; not rewritten |
| `ralphy-cli/src/vault/shell.rs:30-35` | low | nice-to-have | no (a reply without `repo` is a daemon bug, not a path today) | - | the record of uses could show a shell that did not start |
| `wb-vault-entries.ts:29,58,90` | info | nice-to-have | no | - | dead `vault-ignored` case |
| `vault/verbs.rs:318-333` | info | nice-to-have | no | - | the `--in` refusal is guidance, not a boundary; bearer reach unchanged |
| `vault_file.rs:65-71` | info | nice-to-have | no | - | one `info` line per read of a changed vault |
| `ralphy-proc-util/src/shell.rs` | info | nice-to-have | no | - | Ctrl+C handling correct; manual check open |

## Fixes applied

One fix round, commit `04b05b97d` `fix(vault): reviewer findings of vault-1405` (Sonnet). Each new test was seen
red under one production mutation; the `red:` lines are in the commit body.

- F1 (`open.rs:76-82`): `vault/tests/changed.rs` `creating_over_a_deleted_vault_is_refused_and_keeps_the_kept_copy`.
- F2 (`vault_file.rs:178-185`): `vault/tests/changed.rs` `picking_the_disk_side_of_a_deleted_vault_forgets_it`.
- F3 (`for_main.rs:105-110`): `vault_checkouts` lists only each registered project's folder; the `worktrees`
  helper is removed. Test `a_vault_file_in_an_agent_worktree_is_neither_listed_nor_asked_about` in
  `vault/cloud/pending/only_here_tests.rs`; `for_main/tests.rs`
  `the_vault_list_names_each_vault_checkout_with_its_size_and_hash` now asserts one row.
- F4 (C3.4): asserts `Kind::VaultOnlyHere` and the `vault-only-here:` id.
- F5 (`wb-vault-profiles.ts:80`): `a variable in two different profiles gives no collision line`.
- F6 (`run.rs:145-152`): C4.15 sets `SITE_URL` in the CLI's environment and asserts the marker on that line only.

Gates after the fixes, at `04b05b97d`: the verify scripts of Stages 2, 3, 4 and 7 (proofs only) 18/18, 13/13,
21/21, 13/13; `gate --fast` ok; Windows suite 4886/4886; doctests ok; `changelog --check` ok.

While the fix round ran, another session committed `1f53bde89` (a console-time fix) into this checkout on
`feat/vault-1405` by mistake. Its patch-id equals `6ccf0b5aa` on `feat/console-row-background`. The parent
dropped it from this branch with `git rebase --onto f996aad0a 1f53bde89` before the gates above.

## Resolved by the parent

- **`vault/cloud/for_main.rs:105-110`: should the cloud list and the only-here request skip agent worktrees?**
  Yes. D2a makes the registered checkout's vault the vault of every agent worktree, so a `.ralphy.vault` file in a
  worktree is an ordinary file. Listing it raised a second `vault-only-here:<id>` request and offered the file to
  the cloud sender. No one depends on the worktree rows: the plan's Context says no release has shipped the
  vault. Fixed as F3 above.

## Pending

None.
