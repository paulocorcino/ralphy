# The secrets of the store are sealed to this account on this host

Status: proposed
Kind: structural
Protects: security, portability

Amends ADR-0072 D7 (a secret is sealed, not only owner-only); ADR-0092 D6
(the identity of an open vault is a sealed secret, replaced once per vault);
ADR-0007 D2 (the Telegram token is a sealed secret in its own file, and the
old plain copy is deleted); ADR-0019 (the events tokens are a sealed
secret); ADR-0032 §4 and its amendments of the session gate and of the
security audit (the token, the TOTP seed and the password hash are sealed);
ADR-0074 D1 (the device key is sealed); ADR-0103 D8 (the refresh token is
sealed, and the adapter gets a read and a write); ADR-0067 (the token of a peer on another machine is sealed); ADR-0052 §1 and §3 (a WSL daemon also reads one
path file from the Windows store and runs the Ralphy binary for Windows).

Amended by ADR-0110 (proposed): D2 and D8, the peer key is encrypted, and its passphrase is a sealed secret.

## Context

The daemon keeps its secrets as files in its store (`~/.ralphy`). ADR-0072
D7 makes each file owner-only: mode `0600`, or a protected DACL on Windows
(`crates/ralphy-daemon/src/owner_only.rs:21`). Owner-only stops another OS
account. It does not stop a copy. A backup of the profile, a copy of the
home folder, an old disk or a WSL disk file (`ext4.vhdx` is a file of the
Windows host) carries each secret in clear, and the copy works on any
machine:

- `vaults/<id>.identity` is the identity of an open vault, in clear
  (`crates/ralphy-daemon/src/vault/keystore.rs:294`). The store also keeps
  the last vault file it wrote (`<id>.last.ralphy.vault`). A copy of the
  store opens every vault with no password. ADR-0092 D1 says the vault
  protects "a backup, a lost disk"; this file breaks that promise.
- A password change does not help: it re-encrypts only the identity
  (ADR-0092 D7). A copied identity keeps opening the vault, and every later
  version of it.
- The daemon token (it also signs the session cookies,
  `crates/ralphy-daemon/src/auth/session.rs:12`), the TOTP seed and the
  pending seed, the device key, the password hash, the relay grants, the
  token of each peer on another machine, the Drive refresh token, the events tokens
  (one per repo, ADR-0019) and the Telegram bot token are in the same
  state. An old plain copy of the Telegram config stays outside the store,
  in `%APPDATA%\ralphy\config` on Windows (a roaming folder), on purpose,
  for a rollback (`crates/ralphy-daemon/src/telegram_state/legacy.rs:1-5`).

The secrets are read by more than the daemon. The CLI reads the daemon
token (`crates/ralphy-cli/src/vault/client.rs:98`); on the loopback address
the daemon accepts any token from it (`client.rs:94-97`). `ralphy run`
reads the events and Telegram tokens
(`crates/ralphy-cli/src/run/lifecycle.rs:173-198`). The leaf crate
`ralphy-telegram` reads its file itself
(`crates/ralphy-telegram/src/config.rs:43`). Two readers treat a file that
does not read as absent: `TokenFile::read` of `ralphy-storage-gdrive`
(`token.rs:77-83`) and the events store in `ralphy run` (`.ok()`). The code
that mints the daemon token mints again for an empty file
(`auth/token.rs:91`); the token, device-key and TOTP code mint with a read
and then a write, not an exclusive create.

Each platform has a way to encrypt bytes with a key that the operating
system ties to one account on one machine. Each one was measured on
2026-12-24 with a throwaway probe; the probes, the tables and the traps are
in [docs/research/sealed-secrets-spike-0109.md](../research/sealed-secrets-spike-0109.md):

- **Windows, DPAPI** (`CryptProtectData`, CurrentUser scope), Windows 11
  Pro, not elevated, daemon started from the HKCU `Run` key: the blob names
  a master key of the profile (`%APPDATA%\Microsoft\Protect\<SID>`); it
  opens in every process of the account and in a task with an interactive
  logon; it fails with another entropy value or one changed byte. Not
  measured: an S4U task (registering one needs elevation; ADR-0067 records
  that an S4U logon has no DPAPI), another Windows account, another
  machine.
- **WSL**: the same blob opens from WSL through interop, also inside the
  namespaces of the running WSL daemon, as its user and with only its
  environment (it has no `WSL_INTEROP`). The cgroup was not joined, so this
  case is an approximation.
- **macOS**, a MacBookPro12,1 with macOS 12.7.6, x86_64, no Secure Enclave
  (measured again on 2026-12-25). In the login keychain, from a LaunchAgent,
  an item with an access list for any application is open to the next
  unsigned build. An item that one ad hoc signed build made is refused to the
  next one (`-25293`), and so is an item between an unsigned and an ad hoc
  signed build, both ways. A locked keychain refuses, and the login keychain
  refuses a process of an SSH session. The data protection keychain refuses
  an unsigned binary (`-34018`). The hardware UUID that `gethostuuid` gives
  is the same over SSH and in a LaunchAgent. The same value read through
  IOKit is the same with an empty environment too, and takes about 0.2 ms.
- **Linux, systemd 256 and later**: `systemd-creds encrypt --user`, Ubuntu
  26.04 (systemd 259, no TPM), works for a user with no login session and
  inside a user service; another user, a changed byte, another `--name` and
  another host key all fail. With no TPM, the host key is a root-only file
  on the same disk. Ubuntu 22.04 (systemd 249) and 20.04 (systemd 245) have
  no `systemd-creds`; 24.04 (systemd 255) has no `--user` mode.
- **Linux, no root**: on two Ubuntu 20.04 hosts, a key derived from
  `/etc/machine-id`, the UUID of the root file system and the uid stops a
  copy of `~/.ralphy` on the second host. The copy opens when the attacker
  also has the machine-id and the UUID of the first host. The uid adds no
  secret.

## Decision

**D1. A sealed secret opens only on this host, and with D4 items 1, 3 and
4 only for this OS account.** The store keeps one **store key**: 32 random
bytes. The operating system protects the store key (D4). Each sealed secret
is a file of the store encrypted with the store key: a header with a format
version, then XChaCha20-Poly1305 with a random nonce. The associated data
is the format version, the kind of secret and, where the kind has one, its
id (the **vault id**, the id of a **peer**); a file moved to another
secret does not open. The plain bytes are never written to disk; inside the
sealing module they live in `Zeroizing` buffers. An error never carries
bytes of a blob.

**D2. The sealed secrets are a closed list, and each one owns its path.**
Each secret is a variant of one Rust `enum` in the sealing module, and the
variant builds its own path in the store:

| Sealed secret | File |
| --- | --- |
| Vault identity, and the identity set aside by a conflict | `vaults/<id>.identity`, `vaults/<id>.old.identity` |
| Relay grants this daemon received | `vaults/peers.grants.json` |
| Daemon token | `daemon-token` |
| TOTP seed, and the pending seed | `daemon-totp`, `daemon-totp.pending` |
| Device key | `daemon-device-key` |
| Password hash | `daemon-password` |
| Token of a **peer** on another machine (ADR-0067) | its own sealed file next to `peers/<id>.toml` |
| Events tokens, one per repo (ADR-0019) | one sealed file with the map of every repo's token, next to `events.toml` |
| Telegram bot token | its own sealed file next to `telegram.toml` |
| Drive refresh token | `cloud-storage/google-drive.json` |

A secret that today shares a TOML file with settings moves to its own sealed
file; the TOML keeps the settings and stays readable. A new secret joins the
list in the change that adds it.

These files stay owner-only and are not sealed, each for its reason:

- the **peer key** (`ssh/peer_ed25519`): `ssh` reads the file itself. It has
  no passphrase and opens every peer on another machine, so a copy of the store reaches
  each of them. Encrypting it with a passphrase that is a sealed secret,
  given to `ssh` through `SSH_ASKPASS`, needs its own decision; the
  measures are in
  [docs/research/peer-key-spike-2026-12-24.md](../research/peer-key-spike-2026-12-24.md);
- the **peer descriptor** a WSL daemon writes into the Windows store, with
  its own token (ADR-0052 §3): a writer and a reader in two daemons would need a
  second sealed format and the same version on both sides. The token
  answers only on the loopback address of this machine; it stays owner-only
  until its own decision;
- the last vault file (`<id>.last.ralphy.vault`): it is already encrypted
  to the vault identity;
- the sign-in files of a vendor CLI in a home folder that Ralphy makes for
  it in the store (ADR-0086): the vendor CLI reads them;
- short-lived files that another program reads: the token in the MCP config
  of a squad console (ADR-0076), the redirect page that holds the setup
  link (ADR-0097), and the setup code file of ADR-0102 D3, deleted when the
  setup is done.

Files that are not secret are never sealed.

**D3. Sealing is a pair of functions next to `owner_only`, not a change to
it.** `seal_owner_only(secret, bytes)` writes through the atomic owner-only
write of ADR-0072 D7. `open_sealed(secret)` reads. `write_owner_only` keeps
writing plain bytes for every other file. The module lives in
`ralphy-daemon`, as `owner_only` does, and it is plain functions with a
`cfg` branch per platform, not a trait. The rules at the boundary:

- Only the daemon creates the store key and runs the first sealing of D6. The CLI
  and `ralphy run` open sealed secrets with the pair. The CLI opens the
  daemon token, and sends it on the loopback address, only when the daemon
  asks for it there (amendment below).
- No code outside the sealing module reads or writes a file of D2.
- A leaf crate never reads a secret file. `ralphy-telegram` parses text it
  is given, and the caller opens the sealed file; this changes the public
  API of `ralphy-telegram`.
- `ralphy-storage-gdrive` receives a read and a write bound to its variant,
  with no path, in place of `write_secret` and the token path it gets
  today. Its port (`ralphy-cloud-storage`) keeps its shape: a token that
  does not open is `StorageError::Refused`, never `NotConnected`.

**D4. The mechanism is chosen once, when the store key is made, and it is
kept.** The store key file starts with a header that names its mechanism.
To make a store key, the daemon takes the first mechanism of this order
that works, and creates the file exclusively:

1. **Windows:** DPAPI, CurrentUser scope, with
   `CRYPTPROTECT_UI_FORBIDDEN` and an entropy value that names Ralphy's
   store key.
2. **macOS:** a key derived with HKDF-SHA256 from the hardware UUID of the
   Mac and the uid, with a random salt kept in the store: the binding of
   item 5 with other values, and the same header word and file format. The
   word `macos` is the first value, so a binding of macOS and one of Linux
   never open each other. The UUID comes from the system call `gethostuuid`,
   with a time limit. An error of the call, and a UUID that is all zeros, are
   refused with their reason. The UUID belongs to the board, so no check of
   a value that can change is made. In a virtual machine it comes from the
   settings of the machine: a copy with a new identity does not open its
   store, and a full copy with the same identity opens it.
3. **WSL:** the DPAPI of the Windows account, reached through interop by
   the Ralphy binary for Windows. On each start, the Windows daemon writes
   the absolute path of its own executable to an owner-only file of its
   store, `peers/windows-binary`, next to the peer descriptors of ADR-0052
   §3. The WSL daemon finds that file in its first `--peer-store` folder, and
   keeps the path of the folder in the file `windows-binary-folder` of its own
   store. Each process that opens the store, the CLI too, finds the binary
   through these two files, with no `--peer-store`, and never looks it up on
   a `PATH`. The binary only seals and opens bytes. The two
   binaries speak a versioned protocol on stdin and stdout; the binary
   answers its own version and the one before, and the WSL daemon treats
   any other answer as the error of D5. A WSL peer with no Ralphy on
   Windows has no such file and uses item 5.
4. **Linux, systemd 256 and later:** `systemd-creds encrypt --user` and
   `decrypt --user`, with the name of the store key. The first 16 bytes of
   the credential name the keys that it needs: the key of the host alone, or
   that key and a TPM. The header keeps which one, and D7 takes the level
   from it. `systemd-creds has-tpm2` is not asked: it says that the computer
   has a TPM, not that this credential needs it. To **make** a store key, a
   credential is refused, and item 5 is used, when a later state of the
   computer can close it: its TPM policy names a PCR, it needs a signed
   policy, its policy cannot be read, or its first bytes are not known. A TPM
   that is cleared closes the store, and some firmware updates clear it.
   systemd 256 and 257 tie each credential with a TPM to PCR 7, the Secure
   Boot state, which a firmware update changes; the service makes the
   credential, so no argument changes that. systemd 258 ties it to no PCR. A
   store key that exists opens with no such check. The machine id is a part
   of the key of the credential, so the check of item 5 on a machine id that
   can change counts here too. The bytes and their places come from the source of systemd
   256 to 259; no host with a TPM was measured.

   A store in a folder for temporary files (`/tmp`, or the one that `TMPDIR`
   names) uses item 5, with one quiet log line. Such a store does not last,
   as the one of most tests, and each call of `systemd-creds` starts a service of
   the system. The rule must not lower the protection of a store in the
   home folder of a person, so links are followed, and a folder does not
   count when it is `/` or when it holds the home folder of the account. A
   store outside of the home folder, in the folder that `TMPDIR` names, does
   count; a start with another `TMPDIR` moves it up.
5. **Linux and WSL, no OS mechanism:** a key derived with HKDF-SHA256 from
   `/etc/machine-id`, the UUID of the root file system and the uid, with a
   random salt kept in the store. This item works only when the machine-id
   is 32 hex digits and the root file system has a UUID. To **make** a
   binding, the values must also be the same at the next start. It is
   refused when a mount covers `/etc/machine-id` (systemd does this with a
   new id at each start when `/etc` cannot be written, and a container
   engine can do it), when that file is on a `tmpfs`, `ramfs` or `overlay`
   file system, and on a live system that `rd.live.image` on the kernel
   line starts. A binding that exists opens with no such check. `findmnt`,
   which gives the UUID, is run from fixed system folders, never from the
   `PATH`.

   These cases stay: an empty `/etc/machine-id` on a disk that can be
   written gets one id, which systemd then keeps, and until it is kept a
   mount covers the file, so a later start makes the binding. With
   `systemd.machine_id=` on the kernel line the id is the one of that line:
   a boot loader that changes it closes the store. A file that an
   administrator mounts there from a disk is refused too, although it does
   not change. A root that is new at each start, with the same UUID and no
   `rd.live.image`, is not seen.

When none works, the store key is kept owner-only in clear, as every secret
is today, and D7 says so. The daemon opens the store key once at start and
keeps it in memory; every process opens it with the mechanism its header
names and never tries another to open it. A secret that goes to a child
process (`systemd-creds`, the Windows binary) goes only on stdin and
stdout, never in an argument, the environment or a temporary file; each
child has a time limit and a cap on its output (ADR-0072 D9).

**D4a. The protection only goes up, with a new store key.** After the daemon
opens the store key, it checks whether a mechanism earlier in the order of
D4 now works on this host, but only when the header names a binding to the
machine (item 2 or 5), the owner-only fallback, or, in WSL, item 4 with no
TPM (amendment of 2026-12-25 below): an upgrade of the
distribution that brings systemd 256, or a Ralphy for Windows that a WSL
peer did not have before. If one works, the daemon makes a new store key
under the new mechanism, opens it to check it, seals each secret of D2 again
with it, and then replaces the old files with atomic renames. A check that
fails changes nothing. It also changes nothing when secrets are there and
none opens with the store key: the key can be damaged, and a backup of it
repairs that. A mechanism whose program did not answer is not asked again in
the same start. The daemon never moves to a later mechanism of the order. A
copy made before the change still holds the old values; the daemon replaces
the daemon token again as D6 does, with no action. An upgrade in place keeps
`/etc/machine-id` and the UUID of the root file system, so item 5 still
opens; a clean reinstall makes a new machine-id, and the secrets fail with
the error of D5. On a Mac, an update and a reinstall of macOS keep the UUID;
a new board or another Mac has another one (read in the source of the
kernel, not measured), and the secrets fail with the error of D5. No
mechanism comes before item 2 today: a key in the Secure Enclave can become
one ([#1533](https://github.com/paulocorcino/ralphy/issues/1533)), and a
store moves up to it by this rule.

**D5. A secret that does not open is an error with a name, never an absent
file.** When the store key or a sealed secret does not open (a copy on
another host, a Windows password reset by an administrator, an S4U or SSH
session on Windows, a missing Windows binary), the process names
the secret and the reason. Only a file that does not exist counts as
absent; every other failure is this error. Nothing deletes the file, and
nothing mints a new secret in its place. A secret minted on first use (the
daemon token, the device key, the TOTP seed) is minted by one "open or
mint" function of the sealing module, in place of the three that exist
today: it mints only when the file does not exist, creates the file
exclusively, and reads the winner's file when another process creates it
first. A vault reads as closed and asks for its password, as ADR-0092 D6
and D7 allow. For each other secret, the attention list of the ADE and
`ralphy doctor` name the secret, the reason and the one action that
replaces it. No such action deletes a store key that is there or writes over
it with no copy: after a move of D4a, a backup of `store-key` holds the old
key. This is the only case where sealing shows itself to the
operator: something stopped working.

**D6. The first sealing keeps every value, then Ralphy replaces what it can
with no action from the operator.** A plain file on disk, and every backup
made before, holds the old value in clear, and that value would stay valid.
The daemon runs the **first sealing** at the first start of a version with
this decision. It is resumable: the store records the state of each
secret, each step can run again, and a crash in the middle leaves each
secret either plain or sealed, never lost. No step asks the operator for
anything, and no step adds a screen or an attention item.

At the first start:

- each secret of D2 is sealed with its current value, so the operator stays
  signed in, the authenticator keeps working, and every peer keeps its
  token;
- the plain copies Ralphy left outside the store are deleted. Today there
  is one: the old Telegram config, kept so that an older binary could read
  it after a rollback. Sealing already ends that rollback;
- the grants this daemon issued to its peers for each vault are ended
  (`relay::end_checkout`), because the issuer is where a grant is checked;
  deleting the received copy alone would revoke nothing. Each peer asks
  for a new grant on its next vault verb.

Then each secret that Ralphy makes is replaced when it can be, with no
action:

| Secret | Replacement |
| --- | --- |
| Daemon token | On the first request of a signed-in browser after the first sealing, the daemon replaces the token and sets the new session cookie in that same reply, as the rotation of the security dialog does. Every other browser signs in again, once. A main daemon that is not updated, and a script with a copied token, are refused after the replacement until they get the new token. For 60 seconds the old cookie of that one login still works (amendment below). A WSL peer writes its new token into its **peer descriptor** at once. A daemon that has this one as a **peer** on another machine gets its token refused, reads the new token over `ssh` with the **peer key**, as adding the host does (the describe step of ADR-0067 §4), and seals it. |
| Vault identity | The next time the operator types the vault password for another reason (opening the vault on another host, the password check, changing the password), the daemon writes a new identity into the vault header and rewrites the body. The header records that the identity was replaced, so a second host that opens the vault takes the new identity with the password and does not replace it again. Old commits and old cloud copies of the vault stay readable with the old identity, so the values inside the vault are worth replacing too. |
| TOTP seed | Not replaced: a new seed needs the operator to scan a new code into the authenticator. The operator can enroll again in the security dialog that exists. |
| Device key | Not replaced: a new key would only give each device a new ID in the audit log (ADR-0074). |
| Password hash, token of a peer, Drive, events and Telegram tokens | Not replaced: they come from the operator or from another service. The release notes of the first version with this change say how to replace each one: a new password; add the peer again; disconnect Drive and connect it again (only the disconnect revokes the old token); a new token from the events service; `/revoke` in BotFather, then the new token. |

After every secret is sealed, the store records that the first sealing is
done. From then on a plain file of D2 is refused with the error of D5; it
is never accepted and sealed.

**D7. The protection level of each daemon is a fact, shown only when it is
weak.** The **protection level** belongs to the store of one daemon, not
to a machine: a Windows daemon and the WSL daemon on the same machine can
differ. The daemon owns this fact. The sealing module reads it from the
header of the store key; the daemon reads it at start and keeps it, and it
never tries the mechanisms again to learn it. It is one value of a closed
set:

| Level | Mechanisms | Words, in plain English with no tool jargon (ADR-0065 §10) |
| --- | --- | --- |
| **System** | D4 items 1 and 3, and item 4 with a credential that needs a TPM | "Protected by the system" |
| **This machine** | item 2, item 4 with a credential that needs only the key of the host, item 5, and every level of a WSL peer that is not item 3 | "Tied to this computer" |
| **Owner-only** | none worked | "Not protected: a copy opens anywhere" |

`ralphy doctor` always shows the level of its daemon, with a detail that
says what it means: for System, a copy of these files does not open for
another account or on another computer; for This machine, a copy does not
open on another computer unless other files of this one go with it;
for Owner-only, the files are only closed to other accounts. The ADE shows
the level only when it is Owner-only, as one line in the Daemon section of
Settings, in the words of the table; the exact text follows
docs/DESIGN-SYSTEM.md.

When the mechanism of the header stops working, the error of D5 says so,
never a lower level.

**D8. What sealing does not stop.** A process of the same OS account opens
every sealed secret, as it can already read the store (ADR-0092 D1,
ADR-0072 D6); on WSL every Linux user of the distribution is the same
Windows account, and `wsl -u root` reads the host key of item 4. So can an
administrator or root of the host, and the provider of a virtual machine.
These copies defeat a level:

- an image of the whole disk defeats item 5 (the machine-id and the UUID
  are on it) and item 4 with no TPM (the host key is on it); a backup of
  `/etc` with the home folder defeats item 5, and so does a clone of a
  machine that kept its machine-id;
- with item 5, another local account that gets a copy of the files opens
  them;
- a copy of `ext4.vhdx` holds the `/etc` of the distribution, so on WSL
  only item 3 stops a copy of the disk file;
- a copy of the Windows profile with the Windows password opens a DPAPI
  blob; with a local account that has no password, the profile alone opens
  it; on a domain account, the domain backup key opens it; a roaming
  profile carries the master keys to other machines;
- on a Mac, a copy of the whole home folder defeats item 2, for example a
  backup: `~/Library/Keychains` has a folder with the hardware UUID as its
  name, and so have files of `~/Library/Preferences/ByHost`. The UUID and
  the uid are identifiers, not secrets. Item 2 stops a copy of `~/.ralphy`
  alone;
- with item 2, another account of the same Mac that gets a copy of the
  files opens them, as with item 5;
- a page file, a hibernation file or a swap area can hold a plain value,
  and the tokens live outside the sealing module as plain strings while in
  use;
- the files that D2 leaves owner-only open from any copy: the peer key reaches every peer on another
  machine, the peer descriptor of a WSL daemon holds its token, and the homes Ralphy makes for a vendor CLI hold its sign-in;
- deleting the old Telegram config does not reach copies already made of a
  roaming profile, and does not revoke the token;
- a backup made before the first sealing keeps its values: the TOTP seed
  and the secrets that come from the operator or another service stay
  valid until they are replaced by hand (D6), and the old vault identity
  opens the vault until the operator next types its password.

The docs and the ADE promise no more than D7 says.

**D9. What this decision may be used for later, and what it may not.** A new
secret of the store (the token of another storage provider, a console token
that is kept on disk) is one more variant of D2, with no new module. A new
way to protect the store key (a root-owned key handed by the service
manager, a key from the main daemon, a key in the Secure Enclave, a TPM) is
one more step of D4, under D4a. The protection level of D7 is a fact that
other features read from its owner. These uses need their own decision:
encrypting data that is not a secret of D2 with the store key (a log that
grows at its end cannot be one sealed blob), asking the Ralphy binary for
Windows, from WSL, for anything other than sealing and opening bytes, and a
second process that opens the store key beyond the daemon, the CLI and
`ralphy run`.

## Consequences

- ADR-0072 D7 changes: the secrets of D2 are stored owner-only and sealed.
  Its other rules stay.
- ADR-0092 D1 holds for a backup or a lost disk made after the operator has
  replaced the identity (D6). ADR-0092 D6 changes: the identity is a sealed
  secret, replaced once per vault.
- ADR-0007 D2 changes: the bot token leaves `telegram.toml` for its own
  sealed file, and the old plain copy is deleted. Its reason against an OS
  keyring still holds: this decision needs no keyring service and
  keeps the owner-only file as the last step.
- ADR-0052 §1 said the peer descriptor is the only thing that crosses the
  file system boundary between a WSL daemon and the Windows one. With D4
  item 3, a WSL daemon also reads the path file and runs the Ralphy binary
  for Windows. docs/ARCHITECTURE.md §9 lists this boundary.
- On WSL, D4a moves a peer to item 3 when a Ralphy for Windows appears.
  From then on, a WSL daemon that starts while interop is off, `/mnt/c` is
  down, or Ralphy for Windows is gone cannot open its secrets until that is
  fixed. The daemon asks again by itself (amendment of 2026-12-31 below); any
  other process asks once, and keeps the failure. The WSL daemon already depends on `/mnt/c` for its descriptor, and
  a running daemon keeps its store key in memory, so only a start during
  such a failure is hit.
- Some changes on Windows close a store of item 3 for good: a new installation
  of Windows, a Windows password that an administrator resets, and a move of
  the distribution to another computer. Removing Ralphy for Windows closes it
  until Ralphy is there again and its daemon started once.
- The time limits of item 3 are for each call of the binary: 10 s to make a
  key and 30 s to open one. A move up calls it five times (one to make, four
  to open), so a binary that answers just inside each limit holds the start
  of the daemon for about 130 s, with the store lock held. The measured times
  give about 2 s for the first start of a new binary and 0.3 s after that. A
  binary that hangs costs 10 s at each start of a store that did not move
  yet. A store that moved waits 30 s at most for each key file: the daemon at
  its start, and each command of the CLI that opens a secret. There are two key
  files only after a move that stopped.
- The Windows drives are looked for in `/mnt` only. With another `root` in
  the `[automount]` part of `/etc/wsl.conf`, a new store uses item 4 or 5. A
  change of that value after the move up closes the store until it is undone.
- There is no command that writes the secrets back in clear. An older
  Ralphy binary cannot read a sealed file. Going back to an older version,
  or to another computer, means signing in, pairing and adding peers again,
  and opening each vault with its password. The release notes of the first
  version with this change say so.
- A daemon in an S4U session, or a WSL daemon whose Windows binary is gone,
  starts, reports the error of D5, and keeps every function that does not
  need the secret.
- On macOS, a store opens after an update of Ralphy, over SSH and with no
  login on the desktop, so a Mac can be added as a host and can give its new
  token (D6). The system keeps nothing of the store key: a purge deletes
  files only, and the purge of a copy of a store closes no other store.
- New outside calls, each with an owner and a limit under ADR-0072 D9:
  DPAPI, `gethostuuid` on macOS, the `systemd-creds` child and the Windows
  binary called from WSL. docs/ARCHITECTURE.md §6 lists them, §7 lists the
  protection level of a host, and §5 the rule that a leaf crate reads no
  secret file.
- Tests: a round trip per platform runs in the suite of that platform; the
  failure paths use a changed blob and a wrong kind, which fail the same way
  everywhere. `systemd-creds` and the Windows binary are faked by a Rust
  helper binary (docs/TESTING.md). The Linux runner of CI (`ubuntu-latest`)
  is Ubuntu 26.04 with systemd 259 (read on 2026-12-25), so one test runs the
  real `systemd-creds` there and says if it works. The macOS suite makes and
  opens a real binding. Item 4 with a TPM and the WSL path are checked by hand
  before a release, and so is an update of Ralphy on a Mac.

## Considered options

- **Seal inside `write_owner_only`.** About 40 callers write files that are
  not secret (the desk layout on every drag, the audit log, the
  dismissals); `append_owner_only` appends to files a sealed blob cannot
  extend; every reader would need a matching change.
- **Pick the first working mechanism on every start.** A short failure (a
  program that does not answer, an S4U session, a missing Windows binary) would move the
  store to a weaker step, or to a new store key that strands every sealed
  secret. D4 keeps the mechanism of the header instead.
- **Wrap the same store key again on an upgrade (D4a).** A copy made at the
  lower level would open every secret sealed after the upgrade.
- **Seal each secret with the OS mechanism directly, with no store key.**
  `systemd-creds` and the Windows binary would run once per secret.
- **Seal without replacing the secrets (D6).** A backup made before the
  first sealing would keep opening the vault and the daemon for good.
- **Replace the token at daemon start, or the TOTP seed with no action.**
  A token replaced at start would sign out every browser, also the one of
  an operator who updated from a remote browser; replacing it on the first
  request keeps that browser signed in. A new TOTP seed needs a new code
  scanned into the authenticator, which cannot happen with no action.
- **An attention item per secret to replace, which the operator takes.**
  It closes the gaps that D8 states sooner, but it adds work and a screen
  to every update; the operator chose replacements that need no action.
- **A command that writes the secrets back in clear.** It would give a way
  back to an older version, and also a way to undo the protection. The
  operator decided against it.
- **Offer, not run, the step of a WSL peer up to item 3.** A WSL peer would
  stay at item 5 by default, where a copy of `ext4.vhdx` opens its secrets.
- **Seal the token of the WSL descriptor now.** See D2: deferred.
- **A root-owned key handed to a system unit** (`LoadCredential=` on
  systemd 247 and later, `ExecStartPre=+` into `RuntimeDirectory=` on 245;
  measured on Ubuntu 20.04). It needs sudo and a system unit next to the
  user unit, it works only inside the unit, and an image of the disk
  defeats it as it defeats item 5. Deferred to its own decision, as an
  opt-in.
- **The data protection keychain on macOS.** It needs a signed binary with
  an entitlement; the release has none.
- **An item in the login keychain on macOS.** This was D4 item 2 until the
  amendment of 2026-12-25 on macOS, which says why it is out.
- **`/usr/bin/security` as the only program that uses the login keychain.**
  An update of Ralphy would not change the program that owns the item. But the
  login keychain refuses an SSH session, and the program opens a dialog and
  waits when the keychain is locked.
- **A self-signed certificate for the builds.** The keychain then knows a
  build by its hash, as with an ad hoc signature (read in the source of
  `securityd`), so the next build is refused.
- **A Developer ID signature.** It gives each release the same owner. It
  costs a paid membership and a secret in the release job, a local build and
  `cargo install` stay refused, and an SSH session is refused too.
- **The serial number of the Mac with the UUID.** It adds little: it is an
  identifier too, printed on the Mac and read by tools that manage computers.
  On the measured Mac, 52 files of `~/Library` hold it, so a copy of the home
  folder has it as well as the UUID. One more value is one more way to close
  the store.
- **A TPM-bound key on Windows.** It adds protection only against a copy of
  the profile together with the Windows password, and fails on hosts with
  no TPM or after a change of the board.
- **The store key from the main daemon, through the peer tunnel.** The
  tunnel signs in with the daemon token, a sealed secret, so the peer would
  need the key to get the key; and the vault of a peer would open only
  while the main daemon is reachable.

## Amendment 2026-12-24: when the CLI sends the token (D3)

D3 said that the CLI sends no token on the loopback address. The daemon asks
for the token there when the store has `daemon-require-token` (ADR-0067 §5)
or when the login is on (ADR-0032), so a CLI with no token was refused. The
CLI now opens and sends the token in those two cases, and when the daemon
listens on a network address: that policy covers each address, loopback too.
In every other case the token stays closed, and one that does not open stops
no command.

A policy in the store counts from the next start of the daemon. So a daemon
that runs can still ask for a token that the store asks for no more. When it
answers 401 to a request with no token, the CLI opens the token and sends the
request once more. It does so only while the daemon of the store runs: another
program can hold the port and answer 401.

A vault verb always carries a bearer, because the daemon reads a request with
none as one of the operator (ADR-0092 D10). When the daemon asks for no token,
the CLI sends a fixed word that is not a secret, and creates no token.

## Amendment 2026-12-25: the old cookie works for 60 seconds (D6)

D6 gives the new session cookie to the request that replaced the daemon token.
A page sends several requests at once, and the others still carry the old
cookie: they would end at the login screen. So, for 60 seconds after the
replacement, the daemon also accepts a cookie of the old token, only from the
login that made the replacement, and answers it with the new cookie. The old
token stays in memory for that time, and never on disk. A logout or a revoke of
that login ends its old cookie at once.

- The new cookie keeps the issue time and the kind of the old one, so the
  absolute limit of the session does not move.
- Only a plain request with a valid session cookie starts the replacement. The
  upgrade to a socket does not, and a bearer token does not.
- A socket that is open stays open, also one of another login: it was allowed
  when it started.
- When the new token cannot be saved, the old one stays in use, and the next
  start tries again.
- A token that the operator gives in `RALPHY_DAEMON_TOKEN` is never replaced. A
  daemon where nobody signs in with a browser keeps its token until the
  operator changes it.
- `sealing.json` holds the state: `daemon-token` in `pending` waits for its
  replacement, and in `done` was replaced. A sealed token with neither waits
  too: an older version sealed it and wrote no mark. A new token from the
  security dialog, or of `ralphy daemon rotate-token`, counts as the
  replacement.

## Amendment 2026-12-25: when a refused peer token is read again (D6)

D6 says that a daemon reads the new token of a **peer** on another machine over
`ssh`. This starts with no person present, so it has limits.

- Only a 401 to the handshake, through the tunnel, starts it. The daemon runs
  the host flow `ralphy host refresh-token`, which the page cannot start, one at
  a time for each host, with a limit of 2 minutes.
- The flow signs in as the tunnel does, runs the describe step, and saves the
  token itself. It never prints it. The daemon id must be the known one, and
  nothing else of the descriptor changes. When the host was removed or its
  descriptor changed while the flow ran, it saves nothing.
- A failure that can end by itself (the host does not answer, or its Ralphy is
  another version) waits as a closed tunnel does, up to 10 minutes. A refused
  sign-in, a host key that changed, a host key that is not known, and a host that
  gives the token that is saved here start at the longest wait, 10 minutes, and
  do not end the readings.
- The readings stop when another one cannot help: the host refuses the new
  token too, any error of its describe step (for example, its store does not
  open in an `ssh` session, D5), or another daemon answers. They start again when
  the host accepts its token, or when the daemon starts again. Until then the
  operator adds the host again.
- While the readings run or wait, the host list says that the host has a new
  access token and that Ralphy is reading it. When they stopped, it asks the
  operator to add the host again.
- A token from a host has at most 512 bytes, all visible ASCII. The detail view
  of a peer and the preview of a peer file read the token from the store before
  each dial.

## Amendment 2026-12-25: a binding to the Mac replaces the login keychain (D4, D4a, D7, D8)

D4 item 2 kept the store key as an item of the login keychain, with an
access list for any application. The spike had tested this with unsigned
builds only. macOS also keeps a list of the program signatures that may read
an item, and an ad hoc signature gives each build another entry. The linker
signs a binary for Apple silicon in this way (known, not measured here), so
the first update of Ralphy would have closed every secret on such a Mac. No
release had the keychain, so no store needs it, and no code reads its header
word.

Measured on a MacBookPro12,1 with macOS 12.7.6, x86_64 (the tables and the
probes are in the research document):

- **Login keychain, from a LaunchAgent, access list for any application.** An
  item that one ad hoc signed build made is refused to the next one
  (`-25293`). It is refused between an unsigned and an ad hoc signed build,
  both ways. Two unsigned builds read each other's item.
- **A keychain file outside the Keychains folder** shows none of this: every
  build reads every item. A test there proves nothing.
- **The hardware UUID** is the same over SSH, in a LaunchAgent and with an
  empty environment. A read, timed through IOKit, takes about 0.2 ms.

So D4 item 2 is now a binding to the Mac, and its level is "This machine"
(D7), not "System". What it does and does not do:

- It stops a copy of `~/.ralphy` alone.
- It does not stop a person who has a copy of the whole home folder: the UUID
  is the name of a folder in `~/Library/Keychains`, and part of file names in
  `ByHost`.
- Another account of the same Mac that has a copy opens it, as on Linux.
- A new board or another Mac closes the store. The secrets then fail with the
  error of D5, and the operator signs in, pairs and adds the hosts again.

A later step is a key in the Secure Enclave
([#1533](https://github.com/paulocorcino/ralphy/issues/1533)). It never leaves
the chip, so a copy of the files would open nowhere else. D4a can move a store
to it. It waits for measures on a Mac that has a Secure Enclave: the Mac of
these measures has none.

## Amendment 2026-12-25: item 4 with no TPM moves up in WSL (D4a)

D4a moved up only a binding to the machine and the owner-only fallback. A
store in WSL whose key `systemd-creds` protects with the key of the host alone
stayed there for good: for example, when the WSL daemon started once before
the Windows daemon wrote where its binary is. But that key is in the
distribution, so a copy of `ext4.vhdx` opens the store (D8). Only item 3 stops
that copy.

So, when item 3 is offered, such a store now moves to it, with the same steps.

- It is still only up: from "Tied to this computer" to "Protected by the
  system" (D7). When the Windows account does not work, the store stays as it
  is.
- A store with a credential that needs a TPM never moves: it has the level of
  the system already.
- Nothing changes outside of WSL: there, item 4 with no TPM has no mechanism
  to move to. A move that stopped is still finished at a later start.

The owner-only mode of the path file is not checked by the reader in WSL:
`/mnt/c` shows no owner that says something. What keeps other accounts away is
the access list of the Windows profile that holds the store. So the first
`--peer-store` must be the store of the operator's own Windows account: an
account that can write there chooses the program that gets the store key. A
path with a part `.` or `..` is refused, so it cannot leave the Windows drives.

## Amendment 2026-12-29: the first sealing waits until an update is confirmed (D6)

D6 runs the first sealing at the first start of a version that has it. An older
Ralphy cannot read a sealed secret, so an update that failed right after that
start had no way back except signing in and pairing again.

The first start after an update now finds an **update record** (ADR-0056 §13).
While that record has no result, the daemon starts with the secrets as they are
and does not run the first sealing. It runs it in the same process when the
record says that the new version is healthy, or when the process that wrote the
record ended with no result. The next start tries again when it did not happen.
A start with no update record does not change.

The daemon already serves at that moment. That is possible because the first
sealing keeps every value: the token and the login in memory stay correct. The
replacements of D6 start only after the sealing, as before. The secrets stay in
clear for the time of the confirmation, 60 seconds at most, as they were before
the update.

The same delay holds for the encryption of the **peer key** (ADR-0110), which is
a step of the first sealing.

**Limits.** An update from rc.51 or older, started by `ralphy update` or by the
ADE, writes no update record, so its new daemon seals at its first start. After
the confirmation there is no way back, as before.

**Compliance.** `the_first_sealing_waits_for_the_result_of_an_update`
(`crates/ralphy-daemon/tests/first_sealing.rs`) starts a daemon with an update
record and no result, finds each secret as it was, and asks the daemon again and
again while the late sealing runs. The replacement of the peer key waits for the
next time a tunnel comes up.

## Amendment 2026-12-31: a WSL daemon asks Windows again (D4 item 3, D5)

**Measured** on 2026-12-31 (WSL 3.0.5.0, kernel 6.18.58.1, Ubuntu 22.04,
issue #1639). WSL starts a Windows program through an interop socket in
`/run/WSL`. A session of a terminal has its own, named in `WSL_INTEROP`. A
systemd service has no such variable, so its programs use the socket of
init. That socket stopped to answer: each call failed after about 10 s with
`accept4 failed 110`, while three sockets of older sessions worked each
time. The daemon started twice with every secret closed, and kept the
failure. With `WSL_INTEROP` set to a socket that worked, the next start
opened them. Why the socket of init stopped is not known.

**Another socket.** When the question to **open** a store key gets no answer,
the same question goes through at most three other sockets, the one of the
oldest process first. The store key passes through that socket, so one counts
only when all of this is true: `/run/WSL` is a folder of root that no other
account writes, the entry is a socket and not a link, root owns it, its name
is `<pid>_interop`, and that process runs. All the attempts share the 30 s of
one question. Making a key asks once: that start has another mechanism. The
other Windows programs that Ralphy starts from WSL keep the socket they have.

**Asked again.** When the store key did not open because Ralphy on Windows
did not start or gave no answer, the daemon asks again after 30 s, then with
longer waits, at most 10 minutes. When the key opens, it runs the first
sealing again, computes the login policy, and announces its token, with no
restart. A refusal of the Windows account, a damaged key and a missing key
are answers: they are not asked again. A command of the CLI asks once.

**A daemon that needs a login secret.** D5 ends the start of a daemon whose
login policy needs a secret that does not open: read as absent, it would open
the login. For a failure that can pass, that start now goes on with a
**closed** policy: no cookie, no token and no login gives access, also not
from 127.0.0.1, and every request gets `503` with one fixed page. A `401` would
tell another daemon that its token was refused. The consoles come back, and
the normal policy takes its place when the key opens. Before, `systemd`
started the daemon again, and stopped after five fast failures. A start whose
first failure is another one still ends. When the key opens and the policy
cannot be computed for another reason, it stays closed, the log says why, and
it is computed again after the same waits, so a repair needs no restart.

**Limits.** While the policy is closed, the events that the agents of the
consoles send to the daemon are refused too, so their state is not known
until the key opens. After an update, a closed daemon does not count as a
good start, so the update goes back when the key does not open in time.

**Compliance.** `a_key_opens_through_another_socket_of_wsl`,
`a_key_that_got_no_answer_is_asked_again`
(`crates/ralphy-daemon/src/sealed/mechanism/windows_binary/tests.rs`),
`only_a_live_socket_of_the_owner_is_another_way` (`interop.rs` next to it),
`a_required_login_is_closed_until_windows_answers`,
`a_refused_key_still_ends_the_start`
(`crates/ralphy-daemon/src/serve/open_again/tests.rs`) and
`a_closed_policy_serves_nothing` (`crates/ralphy-daemon/src/routes/guard.rs`).
A real service in WSL is checked by hand.

## Compliance

- D1: `a_sealed_secret_opens_again`, `a_file_of_another_secret_does_not_open`
  and `a_changed_byte_does_not_open`
  (`crates/ralphy-daemon/src/sealed/tests.rs`).
- D2: `only_sealed_names_the_sealed_files`
  (`crates/ralphy-daemon/src/tests/sealed_files.rs`) fails when a file name
  of the D2 list appears as a literal outside the sealing module, with a
  named list of exceptions (the uninstall list).
- D3: the same test covers the leaf crates. When the CLI sends the token:
  `loopback_asks_for_the_token_in_two_cases`
  (`crates/ralphy-daemon/src/auth/token/tests.rs`).
- D4: each mechanism needs its platform; unit tests of the selection, with
  fake mechanisms, pin the order and that an existing header is never
  replaced. The order of each system:
  `a_store_in_a_temporary_folder_asks_no_service_of_the_system`
  (`crates/ralphy-daemon/src/sealed/mechanism/tests.rs`). The machine binding:
  `a_machine_id_that_can_change_is_refused` and, on Linux,
  `no_binding_is_made_on_a_machine_that_changes`. The one of a Mac:
  `a_mac_has_a_binding_of_its_own`. On Linux and macOS, with the real values:
  `a_real_store_key_is_tied_to_the_machine`
  (`crates/ralphy-daemon/src/sealed/mechanism/bound/tests.rs`). A temporary
  folder that holds the home folder: `the_store_of_a_person_is_never_temporary`
  (`crates/ralphy-daemon/src/sealed/mechanism/temporary/tests.rs`).
  `systemd-creds`:
  `a_credential_says_if_it_needs_a_tpm`,
  `a_credential_that_a_firmware_update_closes_is_refused` and, on Linux with
  the real program, `the_real_program_keeps_a_store_key_or_says_why_not`
  (`crates/ralphy-daemon/src/sealed/mechanism/systemd/tests.rs`).
  The Windows account, asked from WSL: `no_path_file_keeps_the_machine_binding`,
  `each_process_finds_the_binary_by_itself` and
  `a_missing_windows_binary_is_named`
  (`crates/ralphy-daemon/src/sealed/mechanism/windows_binary/tests.rs`). The
  real path through WSL is checked by hand (docs/BUILDING.md).
- D4a: the tests of `crates/ralphy-daemon/src/sealed/first/tests/move_up.rs`.
  In WSL, from each weaker mechanism, and after a stop at each step:
  `a_wsl_store_moves_up_to_the_windows_account`
  (`crates/ralphy-daemon/src/sealed/mechanism/windows_binary/tests.rs`).
  Not checked by code: the order of the folder syncs, which only a power
  failure shows.
- D5: `a_file_that_does_not_open_is_not_minted_again` and
  `two_mints_end_with_one_secret` (`crates/ralphy-daemon/src/sealed/tests.rs`).
  A secret is deleted under the store lock:
  `a_factor_is_deleted_under_the_store_lock`
  (`crates/ralphy-daemon/src/tests/security_store.rs`).
- D6: `every_secret_is_sealed_with_its_value`,
  `a_stop_after_any_step_is_resumed`, `the_issued_grants_end_once`,
  `the_old_telegram_config_is_deleted` and
  `a_plain_file_is_refused_after_sealing`
  (`crates/ralphy-daemon/src/sealed/first/tests.rs`). The first request of a
  session after the first sealing gets a new token and keeps its session:
  `the_first_request_keeps_its_session`
  (`crates/ralphy-daemon/tests/token_replacement.rs`); the 60 seconds:
  `the_old_cookie_works_for_60_seconds`
  (`crates/ralphy-daemon/src/routes/guard/replace_token/tests.rs`). The token of
  a peer that is read again: `a_refused_token_is_read_again_over_ssh`
  (`crates/ralphy-cli/src/host/pair/refresh/tests.rs`) and
  `a_refusing_peer_is_asked_with_a_backoff`
  (`crates/ralphy-daemon/src/peer/renew/tests.rs`).
- D7: not checked by code: reviewed in the PR.
- D8: not checked by code: a limit stated for the docs and the UI text.
- D9: not checked by code: reviewed in the PR.
