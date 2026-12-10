# The vault

The vault keeps the files and secrets of a project that do not go into git,
protected by a password. Each checkout has one vault: the file
`.ralphy.vault` at the root of the checkout. You commit this file with the
rest of the project, so the vault travels with every clone, push and backup.

Ralphy writes the vault file in the working tree. It never commits or pushes
it: you do.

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

1. Open the project in the ADE. To use the vault of an agent worktree,
   choose that worktree with the checkout button of the FILES bar.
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

The vault file is binary. Git must not change it in a merge, or the vault
no longer opens. The line `.ralphy.vault binary` in the checkout's
`.gitattributes` tells git this. When the line is missing, the vault modal
says so and offers **Add the line**. Ralphy then writes the line in the
working tree; you commit it.

## The vault from the command line

`ralphy vault` uses the vault of the checkout that holds the current folder,
through the daemon on this computer. There is no option to name another
checkout. The command never asks for the password: when the vault is not
open on this computer, every `ralphy vault` command fails and says to open
the vault in the ADE first.

| Command | What it does |
| --- | --- |
| `ralphy vault list` | Lists the files and the secrets: names, kinds and variable names, never a value. |
| `ralphy vault show <secret>` | Shows the fields of a secret, with the values of its text fields only. |
| `ralphy vault run --secret <name>… -- <command> [args]` | Runs the command with the fields of the secrets in its environment. |
| `ralphy vault set <secret> <field> [--hidden]` | Sets the value of a field. The value is read from stdin. |
| `ralphy vault add <path>` | Adds a file to the vault. The path starts at the root of the checkout. |

`run` needs at least one `--secret`. Each field with a value is a variable
named `<SECRET>_<FIELD>` in upper case, where each character that is not a
letter or a digit becomes `_`; a field with its own variable name uses that
name. Two fields with one variable name stop the command before it starts.
When a variable is already set, the value from the vault replaces it, and a
warning on stderr names the variable. `run` exits with the exit code of the
command.

`set` reads the value from stdin only, for example
`printf %s "$TOKEN" | ralphy vault set github token --hidden`. A value given
as an argument is refused, because the shell history and the list of
processes keep it. One line end at the end of the value is removed.

Each `run` and each `set` is written to the record of uses in the daemon's
store, with the secret, the program, its arguments and the time, never a
value. The vault modal shows the record.

### What the masking does not stop

In the output of a `run` command, the value of each hidden field is replaced
by `***`, on stdout and on stderr. The masking stops an accident: a command
that prints its environment, or an error that quotes a token. It does not
stop a command that changes the value before it prints it (in base64, in
reverse, or one character at a time), that writes it to a file, or that
sends it over the network. Give a secret only to a command that you trust
with it.

When the output ends with the first characters of a hidden value, the
masking holds them back until the command writes more or ends, so that a
value split in two writes is still replaced.
