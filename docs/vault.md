# The vault

The vault keeps the files and secrets of a project that do not go into git,
protected by a password. Each repo has one vault: the file `.ralphy.vault` at
the root of the registered checkout. Every agent worktree of the repo uses
this same vault. A change made from a worktree is a change for every
worktree.

The vault stays out of git. When Ralphy creates or opens a vault that git
does not ignore, it adds the line `/.ralphy.vault` to the repo's
`.git/info/exclude`. Git reads this file in every worktree of the repo and
never commits it, so no file of the project changes. Ralphy never commits or
pushes the vault. A clone on another computer does not get the vault: restore
it from its cloud copy.

## What the password protects

The password protects every copy of the vault that leaves your computer: the
copy on the forge, a clone, a backup, or a lost disk. Without the password,
nobody can read what is in the vault.

The password does not protect the vault from programs that run under your own
account on the computer where Ralphy runs. Such a program can already read
your project files and Ralphy's own store, so the vault does not try to stop
it. Another account on the same computer cannot read the vault.

## The password

- A password has at least 15 characters. There is no other rule: a long
  sentence that you can remember is a good password.
- Anyone who has a copy of the vault file can try passwords on it, as many
  times as they want, and nothing stops or slows them except the length of
  the password. Use a long password that you use nowhere else.
- **A lost password loses the content.** There is no recovery key and no way
  to reset the password. If you forget it, nobody can open the vault again,
  and Ralphy cannot help.

## Create a vault

1. Open the project in the ADE.
2. Click the vault button in the FILES bar.
3. Type the password twice, then click **Create**.

The new vault is open at once. The ADE keeps the vault's key in Ralphy's
store on this computer, never the password, so the vault stays open after
Ralphy restarts.

## Open a vault

A vault that you cloned, or that another computer created, is closed on this
computer. Click the vault button, type the password and click **Open**. A
wrong password changes nothing: the vault stays closed.

## The `.gitattributes` line

This line matters only for a vault that git still tracks. The vault file is
binary. Git must not change it in a merge, or the vault no longer opens. The
line `.ralphy.vault binary` in the checkout's `.gitattributes` tells git
this.

## A vault file that changed outside Ralphy

Ralphy keeps a copy of the vault file each time it writes it, in its store
on this computer, readable only by your account. Before each write, Ralphy
compares the vault file with this copy. When another program changed the
file, for example `git switch` to a branch that has an older vault, or a
restore by another tool, Ralphy writes nothing to the vault. The vault modal
then shows the file on the disk and the copy Ralphy saved, with the time of
each and, when the vault's password opens it, how many files and secrets it
holds. Pick the one to keep:

- **The file on the disk** stays, and Ralphy keeps it as its copy from now
  on.
- **The saved copy** is written back at the root of the checkout.

When the vault file was deleted, the vault modal offers to restore it from
the saved copy.

## A vault that git still tracks

A vault that was committed before Ralphy kept it out of git is still tracked.
The vault modal of such a vault offers **Remove from git**. It removes the
file from the index, as `git rm --cached` does, and adds the exclude line.
The file stays on the disk. You commit the change.

Ralphy does not rewrite history. Every earlier commit still holds the vault,
and opens with the password it had then. If someone else can read the repo,
change the password after you remove the vault from git: the commits keep
the old password, not the new one.

## The password check

Every 14 days Ralphy adds an item to the attention list: **Check the vault
password**. Click it, type the password and click **Check**. A right answer
starts the 14 days again. The check does not close the vault.

## A new key inside the vault

The first time you type the password after an update, Ralphy gives the
vault a new key and writes the file again. This happens once, with the
password you typed: when you open the vault, answer the password check or
change the password. An older Ralphy cannot open a vault with a new key.
Update Ralphy on every host that uses the vault first.

## Change the password

If the answer is wrong, the vault modal offers **Change password**. The vault
is open, so the change needs no old password: type the new password twice,
with at least 15 characters, and click **Change**. The vault file is written
again with the new password.

Earlier commits stay readable with the password they were written with. A
copy of the vault file in git history, a clone or a backup still opens with
the old password, so a leaked old password is not made safe by the change.

## A vault file that does not open

When the vault file is damaged, Ralphy cannot repair it. The vault modal
shows an error. Restore the vault from its cloud copy. For a vault that git
still tracks, get the last version that opens back from git, for example
with `git log -- .ralphy.vault` and
`git checkout <commit> -- .ralphy.vault`.

## The vault from the command line

`ralphy vault` uses the vault of the checkout that holds the current folder,
through the daemon on this computer. Every worktree of a repo uses the
vault of its registered checkout. The command never asks for the password:
when the vault is not open on this computer, every `ralphy vault` command
fails and says to open the vault in the ADE first.

| Command | What it does |
| --- | --- |
| `ralphy vault list` | Lists the files and the secrets: names, kinds and variable names, never a value. |
| `ralphy vault show <secret>` | Shows the fields of a secret, with the values of its text fields only. |
| `ralphy vault run [--profile <name>] [--secret <name>…] -- <command> [args]` | Runs the command with the fields of the secrets in its environment. |
| `ralphy vault run --dry-run [--profile <name>] [--secret <name>…]` | Prints the variables the command would get and where each comes from. It runs nothing. |
| `ralphy vault shell [--profile <name>] [--secret <name>…]` | Starts your shell with the fields of the secrets in its environment. |
| `ralphy vault set <secret> <field> [--hidden \| --text]` | Sets the value of a field. The value is read from stdin. |
| `ralphy vault add <path>` | Adds a file to the vault. The path starts at the root of the checkout. |

### Vault profiles

A vault profile is a named list of secrets, such as `dev` or `prod`. A
secret is in zero or more profiles. The profile `dev` always exists; any
other profile exists while at least one secret is in it. Only the operator
puts a secret in a profile, in the ADE. A profile name has only the
characters `a`–`z`, `0`–`9`, `-` and `_`, starts with a letter or a digit,
and has at most 32 characters.

`run` and `shell` pick the secrets this way:

- With no `--profile` and no `--secret`, the command gets the secrets of
  the profile `dev`.
- With `--profile <name>`, it gets the secrets of that profile. When the
  profile does not exist, the command does not start, and the error names
  the profiles that do.
- With `--secret <name>` and no `--profile`, it gets only the named
  secrets. Repeat `--secret` for more secrets.
- With both, it gets the secrets of the profile and the named secrets, each
  once.

A secret in no profile reaches a command only when `--secret` names it.

Each field with a value is a variable
named `<SECRET>_<FIELD>` in upper case, where each character that is not a
letter or a digit becomes `_`; a field with its own variable name uses that
name. Two fields with one variable name stop the command before it starts.
When a variable is already set, the value from the vault replaces it, and a
warning on stderr names the variable. When the secrets give no variable,
a warning on stderr says so, and the command runs. `run` exits with the
exit code of the command. After the command exits, `run` stops reading its
output when no output came for half a second. A process that the command
started and that still runs can write more later; `run` does not show that
output.

`--dry-run` prints one line for each variable: its name, the secret it
comes from, and `(replaces the environment)` when the variable is already
set. It never prints a value, and it is not written to the record of uses.

### A shell with a profile: `vault shell`

`ralphy vault shell` starts the shell that a new console of the ADE
starts: `pwsh` on Windows, else Windows PowerShell, else `cmd.exe`; on
Linux and macOS the shell in `SHELL`, else `/bin/sh`. The shell gets the
variables that `run` would give, chosen by the same flags, and
`RALPHY_VAULT=<repo>/<profile>`, which you can show in your prompt. With
only `--secret`, `RALPHY_VAULT` is the repo alone.

Before the shell starts, one line names the repo, the profile and the
variables, never a value, for example
`Vault owner/app · profile dev · API_TOKEN, DB_URL`.

- The output of the shell is not masked: `echo $env:API_TOKEN` (or
  `echo $API_TOKEN`) prints the value.
- A program that you start in the shell gets every variable too. An agent
  that you start in it can read each value.
- The shell keeps the values it started with. A change in the vault reaches
  only a new shell, and `cd` to another project does not change the
  variables.
- Standard input must be a terminal. When it is not, as in a pipe or the
  shell tool of an agent, the command fails and says to use
  `ralphy vault run -- <command>` instead. Measured on Windows: the shell
  tool of Claude Code, Codex, Copilot, OpenCode, Gemini and agy gives a
  command no terminal, even when the agent runs in a terminal. So an agent
  uses `vault run`, and `vault shell` is for your own terminal or a console
  of the ADE.
- `vault shell` exits with the exit code of the shell. Each start is
  written to the record of uses, with its profile.

### Another project: `--in`

`run`, `shell`, `show`, `set`, `add` and `list` take `--in <folder>`. The command
then uses the vault of the registered project that holds that folder, as if
it ran there. A folder in no registered project fails as the current folder
does. In an agent worktree, `--in` is refused, so an agent uses the vault of
its own repo. This stops an accident, not a program of your account, which
can change its folder. The record of uses keeps both folders.

`set` reads the value from stdin only, for example
`printf %s "$TOKEN" | ralphy vault set github token`. A value given as an
argument is refused, because the shell history and the list of processes
keep it. One line end at the end of the value is removed.

A new field that `set` makes is hidden: `show` does not print its value,
and `run` masks it. Give `--text` to make a new field a text field instead.
A field that exists keeps its kind; `--hidden` makes it hidden.

Each `run`, `shell` and `set` is written to a record in the daemon's store,
with the secret, the profile, the program, its arguments and the time,
never a value.
The History tab of the vault modal shows the record. A long program name or
a long list of arguments is cut in the record. When the record grows past
1 MiB, Ralphy keeps only its newest half.

### What the masking does not stop

In the output of a `run` command, the value of each hidden field is replaced
by `***`, on stdout and on stderr. The masking stops an accident: a command
that prints its environment, or an error that quotes a token. It does not
stop a command that changes the value before it prints it (in base64, in
reverse, or one character at a time), that writes it to a file, or that
sends it over the network. The masking also does not stop these:

- A value split between stdout and stderr: each stream is masked alone, so
  a part on stdout and the rest on stderr are not replaced.
- A command that writes to the terminal directly, and not to its stdout or
  stderr.
- Another program of your account that reads the environment of the
  command while it runs.
- A part of a value in the exit code of the command: `run` returns the exit
  code as it is.

Give a secret only to a command that you trust with it.

When the output ends with the first characters of a hidden value, the
masking holds them back until the command writes more or ends, so that a
value split in two writes is still replaced.
