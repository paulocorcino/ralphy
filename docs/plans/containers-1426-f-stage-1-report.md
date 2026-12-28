# Stage 1 — The images, volumes and networks of an engine — Post-stage report

**Backlog items:** #1439
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** containers-1426-f.md

## Files changed

`crates/ralphy-containers/`
- `src/objects.rs`, `src/objects/{built,detail,sizes}.rs`: `Engine::objects`, `object_detail`, `volume_sizes`, the images built on an image.
- `src/shown/objects.rs`, `src/shown/objects/detail.rs`: the rows and the details that a page gets.
- `src/raw.rs`: one raw GET with a size cap, also used by `origin/changes.rs`.
- `src/answer.rs`, `lib.rs`, `limits.rs`, `list.rs`, `origin.rs`, `shown.rs`, `shown/{detail,origin,wsl_label}.rs`: what the reads share with the containers, and the limits `objects`, `compared`, `volume_sizes`.
- `tests/engine/objects.rs`, `tests/engine/main.rs`, `tests/fixtures/objects/`: 7 tests and their fake engine.

`crates/ralphy-daemon/`
- `src/containers/objects.rs`: the reads and the sizes; `containers.rs`, `containers/{ids,one,followed,origin}.rs` give them what the containers reads use.
- `src/routes/api_containers.rs`, `api_containers/on_peer.rs`: `kind` on the list and the detail, here and through the relay.
- `src/dispatch/{engine,verb,argv}.rs`, `verb/all.rs`, `tests/engine.rs`, `routes/ws_command/engine_verbs.rs`: the verb `engine.volume.size`.
- `tests/containers/objects.rs`, `main.rs`: 6 tests. `ui-tests/fixtures/`: 7 goldens.

## Gate results

Before the commit: oversized, complexity, lint-added, fmt, typos, taplo, jscpd pass; clippy of the two crates with `--all-targets` passes.
After the commit: `containers-1426-f-verify-stage-1.py`. Its first run gave 20/22: the xtask suite and the daemon suite found the four consequences below. The stage commit was amended (not pushed) and the script run again; its result is in the hand-back.

## Acceptance criteria audit

- [x] C1.1 `an_image_names_what_uses_it`
- [x] C1.2 `a_volume_has_no_size_until_it_is_measured`
- [x] C1.3 `measuring_volume_sizes_is_audited_once`
- [x] C1.4 `object_labels_and_options_are_marked`
- [x] C1.5 `a_network_gives_each_containers_address`
- [x] C1.6 `each_kind_is_joined_with_the_peers`

## Deviations from plan

Consequences outside the file list:
- `crates/ralphy-daemon/src/dispatch.rs`: exports `EngineTask`; a verb without a container ID needs a target that says what it does.
- `crates/ralphy-daemon/src/dispatch/verb/class.rs`: the new verb needs its effect class.
- `crates/ralphy-daemon/src/dispatch/tests.rs`: the verb count is 96.
- `crates/xtask/tests/ui_contract/reply_fields.rs`: `engine.volume.size` has a flat reply, as the other Engine verbs.
- `crates/ralphy-daemon/ui-tests/wb-containers-objects.test.mjs`: the xtask needs a UI test that reads each golden; it checks what a page joins between them.
- `crates/ralphy-daemon/ui-tests/index.mjs`: imports that test.

No `changelog.d/1439.md` in this stage: the plan gives the file to Stage 4.

Choices inside the list:
- A volume shows its mount point only when it is its own `volumes/<name>/_data` folder. D17 does not name volume mount points; the plan and the mockup ask for it.
- Every label value and volume option value is a mark (ADR-0105 D17 wins over mockup 07). The compose project is a typed field.
- The image labels for source and revision ("Built from") are not shown.
- The audit line of `engine.volume.size` names the target `volumes`.

## Surprises / notes

Measured, against the engine API and through the new reads:
- Docker 28.1.1: the container list has no network aliases (inspect has them); a container that never started has no address; `/system/df?type=volume` answers `Volumes` with sizes; 18 image histories take 0.9 s in sequence.
- wslc 3.0.5 (engine 25.0.3): its image, volume and network lists agree with the API. `wslc list -a` does not show a container that was made through the API inside the VM. The API says driver `local` for all volumes; wslc says `guest` or `vhd` (a label). A vhd volume has no size in `/system/df`.
- Podman 3.4.4: the container list gives `Mounts: null` (inspect gives them), so the volumes read inspects each container. `/networks/{id}` gives wrong names. A rootless container on the default network has no networks. A container on a custom network does not start on this machine (CNI), so a Podman network address was not measured.

For later stages:
- Stage 2 adds four counts to the containers reply, and its file list has no file of `ralphy-daemon/src/containers*`.
- The neighbours of the Network tab (`shown/origin/network.rs`) take aliases from the container list, which Docker leaves empty. Not changed here.
