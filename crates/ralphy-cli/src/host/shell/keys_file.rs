//! The scripts on the authorized-keys file of a host.

use anyhow::{bail, Result};

use super::{quote_cmd, quote_posix, HostOs};

/// The exit code of [`super::HostOp::WriteKeys`] when the keys file is not the text
/// that Ralphy read. It did not change.
pub(crate) const KEYS_CHANGED: i32 = 3;

/// The exit code of [`super::HostOp::WriteKeys`] when the last write failed, so the keys
/// file can be damaged. [`good_copy`] finds the file that has the whole text.
pub(crate) const KEYS_DAMAGED: i32 = 4;

/// The path of the file with the whole text, in what a script says that ends with
/// [`KEYS_DAMAGED`].
pub(crate) fn good_copy(said: &str) -> Option<&str> {
    let (_, rest) = said.split_once("its whole new text is in ")?;
    rest.lines().next().map(str::trim)
}

// The new lines come on standard input, and the connection can end in the middle of
// them, so each script gets them whole and compares their size before it touches the
// keys file. It only appends, with one write. The body is checked as base64 before it
// is written into a script.

// No other process can write the file between the open and the close, so a write that
// fails is taken back: all the lines are there, or none. sshd ignores the shared
// administrators' file unless only Administrators and SYSTEM can write it, so its ACL
// is set every time.
const WINDOWS_APPEND_KEY: &str = "powershell -NoProfile -NonInteractive -Command \
 \"$ErrorActionPreference = 'Stop'; $p = PATH; $m = New-Object IO.MemoryStream; \
 [Console]::OpenStandardInput().CopyTo($m); if ($m.Length -ne BYTES) { throw 'the new lines \
 did not arrive whole, so the keys file did not change' }; New-Item -ItemType Directory -Force \
 -Path (Split-Path $p) | Out-Null; $f = New-Object IO.FileStream($p, 'OpenOrCreate', \
 'ReadWrite', 'Read', 1); try { $n = $f.Length; $l = [byte[]]@(); if ($n -gt 0) { $f.Position = \
 $n - 1; if ($f.ReadByte() -ne 10) { $l = [byte[]]@(10) } }; $b = [byte[]]($l + \
 $m.ToArray()); $f.Position = 0; $o = (New-Object IO.StreamReader($f)).ReadToEnd(); \
 if (-not (UNLESS)) { $f.Position = $n; \
 try { $f.Write($b, 0, $b.Length); $f.Flush($true) } catch { $f.SetLength($n); throw } } } \
 finally { $f.Close() }ACL\"";

const WINDOWS_ADMIN_ACL: &str =
    "; icacls $p /inheritance:r /grant '*S-1-5-32-544:F' /grant '*S-1-5-18:F' | Out-Null";

// `tail -c 1` is empty after command substitution when the file ends with a line
// break, so one is added only when it is missing. Another process can append here at the
// same time, so a part of a line that a full disk left cannot be taken back. It gets an
// end, once the end of the other file made room, so the next line does not join it. A
// power cut in the middle of the write can still leave a part with no end.
const UNIX_APPEND_KEY: &str = concat!(
    r#"umask 077; k=.ssh/authorized_keys; mkdir -p .ssh && chmod 700 .ssh || exit 1; "#,
    r#"t=$(mktemp $k.XXXXXX) || exit 1; trap "rm -f $t" EXIT; trap "exit 1" HUP INT TERM; "#,
    r#"cat > "$t" || exit 1; if ! [ $(wc -c < "$t") -eq BYTES ]; then "#,
    r#"echo "the new lines did not arrive whole, so the keys file did not change" >&2; exit 1; "#,
    r#"fi; touch $k && chmod 600 $k || exit 1; if UNLESS; then exit 0; fi; "#,
    r#"trap "" HUP INT TERM; if [ -s $k ] && [ -n "$(tail -c 1 $k)" ]; then "#,
    r#"echo >> $k || exit 1; fi; "#,
    r#"cat "$t" >> $k || { rm -f "$t"; echo >> $k; exit 1; }"#,
);

// The daemon runs the next two with no person present, so they replace the text only
// when the keys file is still the one that Ralphy read, by its SHA-256. The new text goes
// to a file beside it first, which only the owner reads. The copy then writes into the
// keys file, which keeps its owner, its rights and a link. When the copy fails, the other
// file has the whole text, so it stays and the error names it.

// Between the comparison and the copy another process can still write: some
// milliseconds, and no lock closes them, because sshd and an editor ask for none.
const UNIX_WRITE_KEYS: &str = concat!(
    r#"umask 077; k=.ssh/authorized_keys; t=$(mktemp $k.XXXXXX) || exit 1; "#,
    r#"trap "rm -f $t" EXIT; trap "exit 1" HUP INT TERM; cat > "$t" || exit 1; "#,
    r#"if ! [ $(wc -c < "$t") -eq BYTES ]; then "#,
    r#"echo "the new text did not arrive whole, so the keys file did not change" >&2; exit 1; "#,
    r#"fi; h=$({ sha256sum < $k || shasum -a 256 < $k; } 2>/dev/null); "#,
    // The shell found neither program.
    r#"if [ $? -eq 127 ]; then echo "the host has no sha256sum and no shasum, and Ralphy needs "#,
    r#"one of them, so the keys file did not change" >&2; exit 1; fi; if [ -z "$h" ]; then "#,
    r#"echo "the host could not read the keys file again, so it did not change" >&2; exit 1; "#,
    r#"fi; if [ "${h%% *}" != WAS ]; then exit CHANGED; fi; trap "" HUP INT TERM; "#,
    r#"cat "$t" > $k || { trap - EXIT; "#,
    r#"echo "the keys file can be damaged: its whole new text is in $PWD/$t" >&2; "#,
    r#"exit DAMAGED; }"#,
);

// Here nothing can write between the two: the file stays open, and shared for reading only.
const WINDOWS_WRITE_KEYS: &str = "powershell -NoProfile -NonInteractive -Command \
 \"$ErrorActionPreference = 'Stop'; $p = PATH; $t = $p + '.' + [guid]::NewGuid().ToString('N'); \
 $me = '*' + [Security.Principal.WindowsIdentity]::GetCurrent().User.Value; $c = 0; $keep = \
 $false; try { [IO.File]::Create($t).Close(); icacls $t /inheritance:r /grant ($me + ':F') | \
 Out-Null; if ($LASTEXITCODE -ne 0) { throw 'could not make a file that only the owner reads' }; \
 $f = [IO.File]::OpenWrite($t); [Console]::OpenStandardInput().CopyTo($f); $f.Close(); $b = \
 [IO.File]::ReadAllBytes($t); if ($b.Length -ne BYTES) { throw 'the new text did not arrive \
 whole, so the keys file did not change' }; $f = New-Object IO.FileStream($p, 'Open', \
 'ReadWrite', 'Read', 1); try { $h = [Security.Cryptography.SHA256]::Create().ComputeHash($f); \
 if ([BitConverter]::ToString($h).Replace('-', '') -ne 'WAS') { $c = CHANGED } else { $keep = \
 $true; $f.Position = 0; $f.Write($b, 0, $b.Length); $f.SetLength($b.Length); $f.Flush($true); \
 $keep = $false } } finally { $f.Close() } } catch { if (-not $keep) { \
 throw }; $c = DAMAGED; [Console]::Error.WriteLine('the keys file can be damaged: its whole new \
 text is in ' + $t) } finally { if (-not $keep) { Remove-Item \
 -Force -ErrorAction SilentlyContinue -LiteralPath $t } }; exit $c\"";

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

/// The script that adds the `bytes` bytes of key lines on standard input to the keys
/// file, unless a line already holds the key `unless`.
pub(super) fn append_key_script(
    os: HostOs,
    admin: bool,
    bytes: usize,
    unless: Option<&str>,
) -> Result<String> {
    if let Some(body) = unless.filter(|body| !is_key_body(body)) {
        bail!("{body:?} is not the base64 field of a key");
    }
    let script = if os == HostOs::Windows {
        let has = unless.map(|body| format!("$o.Contains('{body}')"));
        let acl = if admin { WINDOWS_ADMIN_ACL } else { "" };
        WINDOWS_APPEND_KEY
            .replace("PATH", &windows_keys_path(admin))
            .replace("UNLESS", has.as_deref().unwrap_or("$false"))
            .replace("ACL", acl)
    } else {
        // In a UTF-8 locale, the grep of macOS finds nothing in a line with another encoding.
        let has = unless.map(|body| format!("LC_ALL=C grep -qF {body} $k"));
        UNIX_APPEND_KEY.replace("UNLESS", has.as_deref().unwrap_or("false"))
    };
    Ok(script.replace("BYTES", &bytes.to_string()))
}

/// The keys file as a PowerShell expression.
fn windows_keys_path(admin: bool) -> String {
    if admin {
        format!("('{}')", keys_path(HostOs::Windows, true))
    } else {
        r"(Join-Path $env:USERPROFILE '.ssh\authorized_keys')".to_owned()
    }
}

/// The script that replaces the text of the keys file by the `bytes` bytes on standard
/// input, when the SHA-256 of the file is `was`. Else it ends with [`KEYS_CHANGED`].
pub(super) fn write_keys_script(os: HostOs, admin: bool, bytes: usize, was: &[u8; 32]) -> String {
    let script = match os {
        HostOs::Windows => WINDOWS_WRITE_KEYS.replace("PATH", &windows_keys_path(admin)),
        HostOs::Linux | HostOs::MacOs => UNIX_WRITE_KEYS.to_owned(),
    };
    script
        .replace("BYTES", &bytes.to_string())
        .replace("WAS", &data_encoding::HEXLOWER.encode(was))
        .replace("CHANGED", &KEYS_CHANGED.to_string())
        .replace("DAMAGED", &KEYS_DAMAGED.to_string())
}
