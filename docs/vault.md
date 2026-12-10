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

## The password check

Every 14 days Ralphy adds an item to the attention list: **Check the vault
password**. Click it, type the password and click **Check**. A right answer
starts the 14 days again. The check does not close the vault.

## Change the password

If the answer is wrong, the vault modal offers **Change password**. The vault
is open, so the change needs no old password: type the new password twice,
with at least 15 characters, and click **Change**. The vault file is written
again with the new password.

Earlier commits stay readable with the password they were written with. A
copy of the vault file in git history, a clone or a backup still opens with
the old password, so a leaked old password is not made safe by the change.
