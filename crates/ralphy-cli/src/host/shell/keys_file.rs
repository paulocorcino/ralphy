//! The scripts on the authorized-keys file of a host.

use anyhow::{bail, Result};

use super::{quote_cmd, quote_posix, HostOs};

// The line comes on standard input; the body is checked as base64 before it
// is written into the script. The shared administrators' file is ignored by
// sshd unless only Administrators and SYSTEM can write it, so its ACL is set
// every time.
const WINDOWS_APPEND_KEY: &str = "powershell -NoProfile -NonInteractive -Command \
 \"$ErrorActionPreference = 'Stop'; $p = PATH; New-Item -ItemType Directory -Force -Path \
 (Split-Path $p) | Out-Null; $l = [Console]::In.ReadToEnd().Trim(); $t = ''; if (Test-Path \
 -LiteralPath $p) { $t = [IO.File]::ReadAllText($p) }; if (-not $t.Contains('BODY')) { if \
 ($t.Length -gt 0 -and -not $t.EndsWith([string][char]10)) { $t += [string][char]13 + [char]10 \
 }; [IO.File]::WriteAllText($p, $t + $l + [char]13 + [char]10) }ACL\"";

const WINDOWS_ADMIN_ACL: &str =
    "; icacls $p /inheritance:r /grant '*S-1-5-32-544:F' /grant '*S-1-5-18:F' | Out-Null";

// `tail -c 1` is empty after command substitution when the file ends with a
// line break, so one is added only when it is missing.
const UNIX_APPEND_KEY: &str = concat!(
    r#"umask 077 && mkdir -p .ssh && chmod 700 .ssh && touch .ssh/authorized_keys && chmod 600 "#,
    r#".ssh/authorized_keys && if grep -qF BODY .ssh/authorized_keys; then cat > /dev/null; else "#,
    r#"{ if [ -s .ssh/authorized_keys ] && [ -n "$(tail -c 1 .ssh/authorized_keys)" ]; then "#,
    r#"echo; fi; cat; } >> .ssh/authorized_keys; fi"#,
);

// The connection can end in the middle of the text, and the daemon runs this with
// no person present. So the text goes to a new file first, which only the owner
// reads, and its size is compared. The copy then writes into the keys file, which
// keeps its owner, its rights and a link; a signal does not stop the copy.
const UNIX_WRITE_KEYS: &str = concat!(
    r#"umask 077; t=$(mktemp .ssh/authorized_keys.XXXXXX) || exit 1; trap "rm -f $t" EXIT; "#,
    r#"trap "exit 1" HUP INT TERM; cat > "$t" || exit 1; if [ $(wc -c < "$t") -ne BYTES ]; then "#,
    r#"echo "the new text did not arrive whole, so the keys file did not change" >&2; exit 1; "#,
    r#"fi; trap "" HUP INT TERM; cat "$t" > .ssh/authorized_keys"#,
);

const WINDOWS_WRITE_KEYS: &str = "powershell -NoProfile -NonInteractive -Command \
 \"$ErrorActionPreference = 'Stop'; $p = PATH; $t = $p + '.' + [guid]::NewGuid().ToString('N'); \
 $me = '*' + [Security.Principal.WindowsIdentity]::GetCurrent().User.Value; try { \
 [IO.File]::Create($t).Close(); icacls $t /inheritance:r /grant ($me + ':F') | Out-Null; if \
 ($LASTEXITCODE -ne 0) { throw 'could not make a file that only the owner reads' }; $f = \
 [IO.File]::OpenWrite($t); [Console]::OpenStandardInput().CopyTo($f); $f.Close(); $b = \
 [IO.File]::ReadAllBytes($t); if ($b.Length -ne BYTES) { throw 'the new text did not arrive \
 whole, so the keys file did not change' }; [IO.File]::WriteAllBytes($p, $b) } finally { \
 Remove-Item -Force -ErrorAction SilentlyContinue -LiteralPath $t }\"";

/// Whether `body` is a key's base64 field, so it can go into a script as it is.
fn is_key_body(body: &str) -> bool {
    !body.is_empty()
        && body
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+/=".contains(c))
}

/// The authorized-keys file, relative to the SSH start folder (the home
/// folder). OpenSSH on Windows reads an administrator's keys from one shared
/// file instead.
pub(crate) fn keys_path(os: HostOs, admin: bool) -> &'static str {
    match (os, admin) {
        (HostOs::Windows, true) => r"C:\ProgramData\ssh\administrators_authorized_keys",
        (HostOs::Windows, false) => r".ssh\authorized_keys",
        _ => ".ssh/authorized_keys",
    }
}

/// A command on the keys file: `windows` or `unix` gets the path already
/// quoted for its shell.
pub(super) fn keys_file_script(
    os: HostOs,
    admin: bool,
    windows: impl Fn(&str) -> String,
    unix: impl Fn(&str) -> String,
) -> Result<String> {
    let path = keys_path(os, admin);
    if os == HostOs::Windows {
        Ok(windows(&quote_cmd(path)?))
    } else {
        Ok(unix(&quote_posix(path)))
    }
}

/// The script that adds the key line on standard input to the keys file,
/// unless a line already holds `body`.
pub(super) fn append_key_script(os: HostOs, admin: bool, body: &str) -> Result<String> {
    if !is_key_body(body) {
        bail!("{body:?} is not the base64 field of a key");
    }
    if os != HostOs::Windows {
        return Ok(UNIX_APPEND_KEY.replace("BODY", body));
    }
    let acl = if admin { WINDOWS_ADMIN_ACL } else { "" };
    Ok(WINDOWS_APPEND_KEY
        .replace("PATH", &windows_keys_path(admin))
        .replace("BODY", body)
        .replace("ACL", acl))
}

/// The keys file as a PowerShell expression.
fn windows_keys_path(admin: bool) -> String {
    if admin {
        format!("('{}')", keys_path(HostOs::Windows, true))
    } else {
        r"(Join-Path $env:USERPROFILE '.ssh\authorized_keys')".to_owned()
    }
}

/// The script that replaces the text of the keys file by the `bytes` bytes on
/// standard input.
pub(super) fn write_keys_script(os: HostOs, admin: bool, bytes: usize) -> String {
    let script = match os {
        HostOs::Windows => WINDOWS_WRITE_KEYS.replace("PATH", &windows_keys_path(admin)),
        HostOs::Linux | HostOs::MacOs => UNIX_WRITE_KEYS.to_owned(),
    };
    script.replace("BYTES", &bytes.to_string())
}
