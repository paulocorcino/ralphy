# Sealed secrets spike, 2026-12-24

The measures behind
[ADR-0109](../adr/0109-the-secrets-of-the-store-are-sealed-to-this-account-on-this-host.md):
how each platform can protect the **store key** for one OS account on one
host. Every probe is throwaway code, not product code. The scripts are in
[sealed-secrets-spike-0109/](./sealed-secrets-spike-0109/). Each lab was
removed after its run.

Read this file before you build the sealing module: it holds the calls that
worked, the error codes, the traps of each platform, and what was not
measured.

## macOS keychain

Host: a Mac with macOS 12.7.6, x86_64. The `ralphy` release binary is not
signed. Probe: [keychain-probe.c](./sealed-secrets-spike-0109/keychain-probe.c)
(Security framework), built unsigned with clang, as two builds (v1, v2) at
one path to model an update in place. The rows marked "agent" ran as a
temporary LaunchAgent in `gui/<uid>`, as the daemon runs. Errors were read
with interaction off (`SecKeychainSetUserInteractionAllowed(false)`,
`kSecUseAuthenticationUIFail`).

Build and run, on the Mac:

```sh
clang -DPROBE_VERSION='"v1"' -framework Security -framework CoreFoundation \
  -o probe keychain-probe.c
./probe ~/Library/Keychains/login.keychain-db add-any spike-account
```

| # | Case | Result |
| --- | --- | --- |
| 1 | v1 adds an item with the default access list, v1 reads (login keychain, agent) | 0, ok |
| 2 | The same item, v2 at the same path reads | -25293, denied: a person would get a prompt on every update |
| 3 | An item added by `security -A` (partition `apple-tool:`), v2 reads | -25293, denied |
| 4 | v1 creates the item with an access list for any application (`SecACLSetContents(NULL)`), v2 reads; both builds unsigned | 0, ok, no prompt. **Not with an ad hoc signature: rows 10 to 13** |
| 5 | The `security` CLI reads the item of row 4 | blocks on a prompt (the partition list leaves out Apple tools) |
| 6 | Data protection keychain from an unsigned binary | -34018, missing entitlement |
| 7 | Locked keychain | -25293, denied |
| 8 | Keychain file copied; wrong password, then right password | fails, then opens: it is bound to the keychain password, not to the host |
| 9 | Login keychain from an SSH session | "User interaction is not allowed" |

Row 4 was the mechanism of ADR-0109 D4 item 2 until the measures below, which
took it out. `SecAccessCreate`, `SecAccessCopyMatchingACLList` and
`SecACLSetContents` are not bound by `security-framework-sys` 2.15.0; the probe
shows the three calls in order.

### Signed builds, 2026-12-25

The same Mac (MacBookPro12,1, macOS 12.7.6, x86_64). Two unsigned builds (uv1,
uv2) and a copy of each with an ad hoc signature and an identifier of its own
(av1, av2). Each item has the access list of row 4. Login keychain, from a
LaunchAgent. Scripts:
[keychain-signed.sh](./sealed-secrets-spike-0109/scripts.md#keychain-signedsh),
which starts
[keychain-agent.sh](./sealed-secrets-spike-0109/scripts.md#keychain-agentsh).

| # | Case | Result |
| --- | --- | --- |
| 10 | uv1 adds, uv1 and uv2 read | 0, ok |
| 11 | av1 adds, av1 reads | 0, ok |
| 12 | av1 adds, av2 reads: an update of an ad hoc signed program | **-25293, denied** |
| 13 | uv1 adds, av1 reads; av1 adds, uv1 reads | **-25293, denied**, both ways |
| 14 | `security add-generic-password -A` adds, uv1 and av1 read | -25293, denied, as in row 3 |
| 15 | Rows 10 to 13 in a keychain file in another folder, over SSH | 0, ok, in every case |

Row 15 is a trap: a keychain file outside `~/Library/Keychains` does not show
the refusal, so a test there proves nothing. The reason of rows 12 and 13 is in
the source of `securityd` (`partitionIdForProcess`): an item also has a list of
the signatures that may read it. An ad hoc signature, and one of a self-signed
certificate, count as the hash of that one build.

Traps:

- Do not test row 4 with `security find-generic-password`: it blocks on a
  dialog on the Mac screen, and a script that waits on it never ends. Read
  with the probe, with interaction off and a timer (the probe exits after
  15 s).
- A test item left behind is removed with
  `security delete-generic-password -s dev.ralphy.spike`.

## macOS hardware UUID

Measured on 2026-12-25 on the same Mac, which has no Secure Enclave. Probe:
[hwid.c](./sealed-secrets-spike-0109/hwid.c). It prints a hash of each value,
never the value.

```sh
clang -w -framework Security -framework CoreFoundation -framework IOKit \
  -o hwid hwid.c
./hwid; env -i ./hwid
```

| # | Case | Result |
| --- | --- | --- |
| 1 | `IOPlatformUUID` over SSH, over SSH with an empty environment (`env -i`), and in a LaunchAgent | the same value |
| 2 | `gethostuuid` over SSH and in a LaunchAgent | 0, ok, and the value of row 1 |
| 3 | Time of one read of row 1, through IOKit | 150 to 190 microseconds |
| 4 | Files in `~/Library/Preferences/ByHost` with the UUID in their name | 24 of 24 |
| 5 | Names in `~/Library` with the UUID, down to 4 levels | 34 |
| 6 | Files in `~/Library/Preferences` that hold the UUID; the serial number | 2; 0 |
| 7 | A key in the Secure Enclave | refused, -25300: this Mac has none |
| 8 | A folder in `~/Library/Keychains` with the UUID as its name | 1 |
| 9 | Files up to 5 MB in `~/Library` that hold the serial number: `Keychains`; `Application Support`; `Caches` (stopped after 49,278 files); `Logs` | 2; 45; 5; 0 |

Rows 4 to 6 and 8 are the limit of ADR-0109 D4 item 2: a copy of the whole home
folder holds the UUID. Apple documents the folder of row 8
([Keybags for Data Protection](https://support.apple.com/guide/security/keybags-for-data-protection-sec6483d5760/web)).
Row 9 shows that the serial number is in a copy of the home folder too.

Not measured: another board, another Mac, another account of the same Mac, an
update of macOS, a Mac with Apple silicon, and the time of `gethostuuid` itself.
The source of the kernel says that the UUID comes from the chip (Apple silicon)
or from the firmware of the board (Intel), and that `gethostuuid` asks for no
permission.

## Linux, systemd-creds --user

On Ubuntu 22.04 (WSL): systemd 249, no `systemd-creds`, no `/dev/tpm*`.

Lab: a separate WSL distro with Ubuntu 26.04.1 LTS, systemd 259, no TPM
(host key only), user `lab` with linger and no login session. Script:
[creds-user.sh](./sealed-secrets-spike-0109/scripts.md#creds-usersh), run as root in
the lab.

| # | Case | Result |
| --- | --- | --- |
| 1 | `lab` encrypts and decrypts, no session | ok; the host key is made on first use (root only, 0400) |
| 2 | Another user (`lab2`) decrypts the blob of `lab` | fails ("Bad credential format") |
| 3 | The secret in clear in the blob file | no |
| 4 | Encrypt and decrypt inside a user service of `lab` (as the daemon runs) | ok |
| 5 | A changed blob | fails |
| 6 | Host key replaced (models another machine) | fails; ok again with the old key |
| 7 | Wrong `--name` | fails ("Name in credential doesn't match") |

Trap: `systemd-run --user` from a `wsl` shell fails with "Transport endpoint
is not connected", because that shell is in other namespaces than the user
manager. Run as root with `runuser` and `XDG_RUNTIME_DIR`, as the script
does, or enter the namespaces of the daemon (see the DPAPI section).

## Linux, a root-owned key handed to the service in /run

This option is deferred to its own decision (ADR-0109, Considered options).

Lab: a separate WSL distro from the official Ubuntu 20.04 cloud root tarball
(`ubuntu-20.04-server-cloudimg-amd64-root.tar.xz`, SHA-256 checked; the
WSL image of 20.04 returned 404), systemd 245.4, OpenSSL 1.1.1f. Only
systemd 245 features: `User=`, `RuntimeDirectory=` (0700),
`ExecStartPre=+install -m 0400 -o r1 ...`. Scripts:
[root-key-setup.sh](./sealed-secrets-spike-0109/scripts.md#root-key-setupsh),
[root-key-check.sh](./sealed-secrets-spike-0109/scripts.md#root-key-checksh),
[root-key-reboot.sh](./sealed-secrets-spike-0109/scripts.md#root-key-rebootsh).

| # | Case | Result |
| --- | --- | --- |
| 1 | The service seals and opens a secret with the key from /run | ok |
| 2 | The key in /run | owner r1, 0400, on tmpfs |
| 3 | The secret in clear in the sealed file | no |
| 4 | r1 reads the root key in /etc | denied |
| 5 | Another user reads the key in /run | denied |
| 6 | r1, outside the service, reads the key in /run while it runs | allowed (the same-account limit) |
| 7 | A copy of `~/.ralphy` opened with the key of another machine | fails |
| 8 | Service stopped | the key is gone from /run |
| 9 | Distro restarted | the service starts, the key is handed again, the secret opens |

## Windows DPAPI

Host: a Windows 11 Pro machine, a standard user, not elevated; the daemon
starts from the HKCU `Run` key (user session). Script:
[dpapi.ps1](./sealed-secrets-spike-0109/scripts.md#dpapips1) (`ProtectedData`, which is
`CryptProtectData`, CurrentUser scope, a fixed entropy value).

```powershell
pwsh -File dpapi.ps1 protect $env:TEMP\dpapi-spike
pwsh -File dpapi.ps1 unprotect $env:TEMP\dpapi-spike
```

| # | Case | Result |
| --- | --- | --- |
| 1 | Protect and unprotect, same user, two processes | ok (230-byte blob) |
| 2 | The secret in clear in the blob | no |
| 3 | The blob names a master key GUID; the file is in `%APPDATA%\Microsoft\Protect\<SID>` | yes: bound to this profile |
| 4 | Wrong entropy | fails ("data invalid") |
| 5 | A changed blob | fails (`0xd000000d`) |
| 6 | Another process of the same user | ok (the same-account limit) |
| 7 | Scheduled task, interactive logon (as the `Run` key starts the daemon) | ok |
| 8 | Scheduled task, S4U | not measured: registering one needs elevation ("access denied") |
| 9 | From a WSL shell, through interop (`pwsh.exe`) | ok |
| 10 | Inside the namespaces of the WSL daemon, as its user, with its environment (no `WSL_INTEROP`) | ok (the cgroup was not joined, so this is an approximation) |
| - | Another Windows account; another machine | not measured (no second account, no second Windows host) |

The start of a Windows program from WSL, measured on 2026-12-25 with
`cmd.exe /c "echo ok"` (Ubuntu 22.04, systemd 249, WSL 2). `WSL_INTEROP` names
the socket that WSL uses to start Windows programs:

| # | Case | Result |
| --- | --- | --- |
| 11 | From a shell | ok |
| 12 | With no `WSL_INTEROP` | ok |
| 13 | With a `WSL_INTEROP` that names a socket that is dead | ok |
| 14 | In a systemd service that runs as the user (`systemd-run --uid`) | ok |
| - | In a service of the user manager; over SSH into the distribution | not measured: the user manager could not be reached from that shell. Both are in the check by hand of [BUILDING.md](../BUILDING.md) |

Each start took 0.06 to 0.15 s. So Ralphy does not remove `WSL_INTEROP` from the
environment of the program that it starts.

Row 9: [wsl-interop.sh](./sealed-secrets-spike-0109/scripts.md#wsl-interopsh). Row 10:
[wsl-daemon-ns.sh](./sealed-secrets-spike-0109/scripts.md#wsl-daemon-nssh), as root in
the distro; it finds the WSL daemon by its command line and runs the row 9
script inside its namespaces with `nsenter` and `setpriv`. This is the way
to test any call the WSL daemon makes through interop, since a `wsl` shell
has an environment the daemon does not have.

## Linux without root: machine binding

Lab: two separate WSL distros from the Ubuntu 20.04 cloud root tarball
(systemd 245), each with its own machine-id and root file system UUID
("machine 1", "machine 2"). The key derivation in the lab is
`openssl enc -pbkdf2` (200 000 iterations, random salt) over the three
values; ADR-0109 D4 item 5 uses HKDF-SHA256. Every seal and open ran as the
plain user r1 (uid 1000). Scripts:
[bind.sh](./sealed-secrets-spike-0109/scripts.md#bindsh),
[bind-run.sh](./sealed-secrets-spike-0109/scripts.md#bind-runsh) (as root:
`m1` on machine 1, `m2` on machine 2, `again` on machine 1 after a restart).

| # | Case | Result |
| --- | --- | --- |
| 1 | r1 reads the machine-id and the file system UUID without root | yes |
| 2 | r1 seals and opens on machine 1 | ok |
| 3 | The secret in clear in the file | no |
| 4 | Another user reads the file of r1 (0600) | denied |
| 5 | Another user with a copy, with its own uid, then with the uid of r1 | fails, then opens: the uid adds no secret |
| 6 | A copy of `~/.ralphy` on machine 2, same uid | fails |
| 7 | The same, plus the machine-id of machine 1 | fails |
| 8 | The same, plus the machine-id and the file system UUID of machine 1 | opens: the limit of this option |
| 9 | Machine 1 after a restart | opens |

Not measured: a distribution with no systemd as PID 1, where
`/etc/machine-id` can be empty or `uninitialized`, and a root file system
with no UUID (overlay, 9p). ADR-0109 D4 item 5 refuses both.
