//! The remote shell adapter: one pure function renders each host operation as
//! the command line `ssh` sends for the host's OS. Linux and macOS run a login
//! shell, because SSH's non-login `PATH` on macOS lacks `/usr/local/bin`
//! (ADR-0067 "Spike results"); Windows runs a plain `cmd.exe` line. Every
//! `ralphy` command prefers the binary that `ralphy host install` writes, then
//! the one on `PATH` (ADR-0067 amendment D2).

use anyhow::{bail, Result};

mod keys_file;

use keys_file::{append_key_script, keys_file_script, write_keys_script};
pub(crate) use keys_file::{good_copy, keys_path, KEYS_CHANGED, KEYS_DAMAGED};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HostOs {
    Linux,
    MacOs,
    Windows,
}

impl HostOs {
    pub(crate) fn label(self) -> &'static str {
        match self {
            HostOs::Linux => "Linux",
            HostOs::MacOs => "macOS",
            HostOs::Windows => "Windows",
        }
    }
}

/// One thing Ralphy asks a host to do or to tell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HostOp {
    Uname,
    WindowsVer,
    Probe,
    Describe {
        with_token: bool,
    },
    /// `ralphy --version`: which release or build the host has.
    Version,
    /// `ralphy doctor --json`: the tools on the host.
    Doctor,
    SetName {
        name: String,
        avatar: usize,
    },
    InstallAutostart,
    EnableLinger,
    RequireTokenOn,
    Restart,
    RotateToken,
    /// `ralphy update --checklist` of the Ralphy that is there: what works on the host now.
    Checklist,
    /// `ralphy uninstall`, which keeps Ralphy's folder.
    Uninstall(UninstallOp),
    ReadKeys {
        admin: bool,
    },
    /// Replace the text of the keys file by standard input, once the host has all of its
    /// `bytes`, when the SHA-256 of the file is still `was`. Else the exit code is
    /// [`KEYS_CHANGED`].
    WriteKeys {
        admin: bool,
        bytes: usize,
        was: [u8; 32],
    },
    /// Add the key lines on standard input to the keys file, once the host has all of
    /// their `bytes`. It adds nothing when a line already holds `unless`, the base64
    /// field of a key.
    AppendKey {
        admin: bool,
        bytes: usize,
        unless: Option<String>,
    },
    /// Write standard input to the installed binary's `.part` file and print
    /// its SHA-256.
    WriteBinary,
    /// A command of the binary in the `.part` file.
    Part(PartOp),
    DiscardPart,
    /// Give the `.part` file the name of the installed binary, on a host that has none.
    PlacePart,
    /// A command of the installed binary itself, never the one on `PATH`.
    Installed(InstalledOp),
}

/// What the new binary is asked before and while it takes its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PartOp {
    Version,
    Checklist,
    /// Take the place of the installed binary, and start the daemon again.
    TakePlace,
    /// The record of the last update of the host.
    LastUpdate,
}

impl PartOp {
    fn args(self) -> &'static str {
        match self {
            PartOp::Version => "--version",
            PartOp::Checklist => "update --checklist",
            PartOp::TakePlace => "update --take-place",
            PartOp::LastUpdate => "update --last",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UninstallOp {
    /// No console starts by itself after a new install, and an autostart that stays is an
    /// error.
    ForRemove,
    /// For a Ralphy that does not know the first form.
    Plain,
}

/// What the installed binary is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InstalledOp {
    Describe,
    InstallAutostart,
}

/// No terminal answers a question there: each flow asks before it changes the host.
const RESTART: &str = "daemon restart --yes";

impl InstalledOp {
    fn args(self) -> &'static str {
        match self {
            InstalledOp::Describe => "daemon describe",
            InstalledOp::InstallAutostart => "daemon install",
        }
    }
}

const LINUX_PROBE: &str = concat!(
    r#"echo "--- host"; uname -n; echo "--- uid"; id -u; echo "--- user"; id -un; echo "--- "#,
    r#"arch"; uname -m; echo "--- linger"; loginctl show-user "$(id -un)" --property=Linger; "#,
    r#"echo "--- git"; git --version; echo "--- gh"; gh --version"#,
);

// macOS runs `git` only after `xcode-select -p` succeeds: without the Command
// Line Tools, `/usr/bin/git` is a shim that offers to install them, maybe in a
// window on the host's screen (not measured over SSH).
const MACOS_PROBE: &str = concat!(
    r#"echo "--- host"; uname -n; echo "--- uid"; id -u; echo "--- user"; id -un; echo "--- "#,
    r#"arch"; uname -m; echo "--- filevault"; fdesetup isactive; echo "--- autologin"; defaults "#,
    r#"read /Library/Preferences/com.apple.loginwindow autoLoginUser; echo "--- pmset"; pmset "#,
    r#"-g; echo "--- git"; xcode-select -p >/dev/null 2>&1 && git --version; echo "--- gh"; gh "#,
    r#"--version"#,
);

const WINDOWS_PROBE: &str = concat!(
    r#"echo --- host & hostname & echo --- user & echo %USERNAME% & echo --- groups & whoami "#,
    r#"/groups & echo --- arch & echo %PROCESSOR_ARCHITECTURE% & echo --- autologon & reg query "#,
    r#""HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon" /v AutoAdminLogon & echo --- "#,
    r#"standby & powercfg /q SCHEME_CURRENT SUB_SLEEP STANDBYIDLE & echo --- git & git --version "#,
    r#"& echo --- gh & gh --version"#,
);

/// Where `ralphy host install` puts the binary, in each shell's own words. It
/// is under the home folder, so writing it needs no administrator.
const UNIX_INSTALLED: &str = r#""$HOME/.ralphy/bin/ralphy""#;
const WINDOWS_INSTALLED: &str = r#""%USERPROFILE%\.ralphy\bin\ralphy.exe""#;

const UNIX_PART: &str = r#""$HOME/.ralphy/bin/ralphy.part""#;
const WINDOWS_PART: &str = r#""%USERPROFILE%\.ralphy\bin\ralphy.exe.part""#;

/// The folder of the installed binary, as the operator types it.
pub(crate) fn installed_folder(os: HostOs) -> &'static str {
    match os {
        HostOs::Windows => r"%USERPROFILE%\.ralphy\bin",
        HostOs::Linux | HostOs::MacOs => "~/.ralphy/bin",
    }
}

/// `ralphy <args>` for the host: the installed binary when it exists, else the
/// one on `PATH`. `args` is fixed text or words already quoted for that shell.
fn ralphy(os: HostOs, args: &str) -> String {
    match os {
        HostOs::Windows => format!(
            "if exist {WINDOWS_INSTALLED} ({WINDOWS_INSTALLED} {args}) else (ralphy {args})"
        ),
        HostOs::Linux | HostOs::MacOs => format!(
            "if [ -x {UNIX_INSTALLED} ]; then {UNIX_INSTALLED} {args}; else ralphy {args}; fi"
        ),
    }
}

// The copy reads standard input to its end, so the file holds exactly the bytes
// sent; `findstr` would treat them as text lines. The script has no `"` or `%`,
// which cmd.exe cannot pass inside the quoted argument.
const WINDOWS_WRITE_BINARY: &str = "powershell -NoProfile -NonInteractive -Command \"$d = \
 Join-Path $env:USERPROFILE '.ralphy\\bin'; New-Item -ItemType Directory -Force -Path $d | \
 Out-Null; $p = Join-Path $d 'ralphy.exe.part'; $f = [IO.File]::Create($p); \
 [Console]::OpenStandardInput().CopyTo($f); $f.Close(); (Get-FileHash -Algorithm SHA256 \
 -LiteralPath $p).Hash\"";

const UNIX_WRITE_BINARY: &str = concat!(
    r#"mkdir -p "$HOME/.ralphy/bin" && cat > "$HOME/.ralphy/bin/ralphy.part" && chmod +x "#,
    r#""$HOME/.ralphy/bin/ralphy.part" && { sha256sum "#,
    r#""$HOME/.ralphy/bin/ralphy.part" 2>/dev/null || shasum -a 256 "#,
    r#""$HOME/.ralphy/bin/ralphy.part"; }"#,
);

/// One word for a POSIX shell: bare when every character is safe, else single
/// quotes with each `'` written as `'\''`.
pub(crate) fn quote_posix(word: &str) -> String {
    let safe = |c: char| c.is_ascii_alphanumeric() || "_./:=@%+,-".contains(c);
    if !word.is_empty() && word.chars().all(safe) {
        return word.to_owned();
    }
    format!("'{}'", word.replace('\'', r"'\''"))
}

/// One word for `cmd.exe`. cmd has no reliable escape for `"`, `%`, `^` or a
/// line break, so a word that holds one is refused; every word Ralphy sends is
/// a validated name or a fixed path.
pub(crate) fn quote_cmd(word: &str) -> Result<String> {
    if let Some(c) = word.chars().find(|c| "\"%^\r\n".contains(*c)) {
        bail!("cannot pass {word:?} to cmd.exe: it contains {c:?}");
    }
    if word.is_empty() || word.chars().any(|c| c == ' ' || "&|<>(),;=".contains(c)) {
        return Ok(format!("\"{word}\""));
    }
    Ok(word.to_owned())
}

/// The command line for `op` on a host running `os`. `Uname` and `WindowsVer`
/// detect the OS, so they need none.
pub(crate) fn render(os: Option<HostOs>, op: &HostOp) -> Result<String> {
    match op {
        HostOp::Uname => return Ok("uname -s".to_owned()),
        // With `cmd` and no `.exe`, sshd 9.5.6.5 of Windows Server 2025 answers
        // "'ver"' is not recognized" (measured 2026-12-30).
        HostOp::WindowsVer => return Ok("cmd.exe /c ver".to_owned()),
        HostOp::Probe
        | HostOp::Describe { .. }
        | HostOp::Version
        | HostOp::Doctor
        | HostOp::SetName { .. }
        | HostOp::InstallAutostart
        | HostOp::EnableLinger
        | HostOp::RequireTokenOn
        | HostOp::Restart
        | HostOp::RotateToken
        | HostOp::Checklist
        | HostOp::Uninstall(_)
        | HostOp::ReadKeys { .. }
        | HostOp::WriteKeys { .. }
        | HostOp::AppendKey { .. }
        | HostOp::WriteBinary
        | HostOp::Part(_)
        | HostOp::DiscardPart
        | HostOp::PlacePart
        | HostOp::Installed(_) => {}
    }
    let Some(os) = os else {
        bail!("the host's operating system is not known yet");
    };
    let windows = os == HostOs::Windows;
    let script = match op {
        HostOp::Uname | HostOp::WindowsVer => unreachable!("answered above"),
        HostOp::Probe => probe_script(os).to_owned(),
        HostOp::Describe { with_token } => {
            let args = if *with_token {
                "daemon describe --with-token"
            } else {
                "daemon describe"
            };
            ralphy(os, args)
        }
        HostOp::Version => ralphy(os, "--version"),
        HostOp::Doctor => ralphy(os, "doctor --json"),
        HostOp::SetName { name, avatar } => set_name_script(os, name, *avatar)?,
        HostOp::InstallAutostart => ralphy(os, "daemon install"),
        HostOp::EnableLinger => {
            if os != HostOs::Linux {
                bail!("lingering exists only on Linux");
            }
            "loginctl enable-linger".to_owned()
        }
        HostOp::RequireTokenOn => ralphy(os, "daemon require-token on"),
        HostOp::Restart => ralphy(os, RESTART),
        HostOp::RotateToken => ralphy(os, "daemon rotate-token"),
        HostOp::Checklist => ralphy(os, PartOp::Checklist.args()),
        HostOp::Uninstall(UninstallOp::ForRemove) => ralphy(os, "uninstall --for-host-remove"),
        HostOp::Uninstall(UninstallOp::Plain) => ralphy(os, "uninstall"),
        HostOp::ReadKeys { admin } => keys_file_script(
            os,
            *admin,
            |path| format!("if exist {path} type {path}"),
            |path| format!("if [ -e {path} ]; then cat {path}; fi"),
        )?,
        HostOp::WriteKeys { admin, bytes, was } => write_keys_script(os, *admin, *bytes, was),
        HostOp::AppendKey {
            admin,
            bytes,
            unless,
        } => append_key_script(os, *admin, *bytes, unless.as_deref())?,
        HostOp::WriteBinary if windows => WINDOWS_WRITE_BINARY.to_owned(),
        HostOp::WriteBinary => UNIX_WRITE_BINARY.to_owned(),
        HostOp::Part(op) if windows => format!("{WINDOWS_PART} {}", op.args()),
        HostOp::Part(op) => format!("{UNIX_PART} {}", op.args()),
        HostOp::DiscardPart if windows => {
            format!("if exist {WINDOWS_PART} del /f /q {WINDOWS_PART}")
        }
        HostOp::DiscardPart => format!("rm -f {UNIX_PART}"),
        HostOp::PlacePart if windows => format!("move /y {WINDOWS_PART} {WINDOWS_INSTALLED}"),
        HostOp::PlacePart => format!("mv -f {UNIX_PART} {UNIX_INSTALLED}"),
        HostOp::Installed(op) if windows => format!("{WINDOWS_INSTALLED} {}", op.args()),
        HostOp::Installed(op) => format!("{UNIX_INSTALLED} {}", op.args()),
    };
    Ok(wrap(os, op, script))
}

/// The probe script of `os`.
fn probe_script(os: HostOs) -> &'static str {
    match os {
        HostOs::Linux => LINUX_PROBE,
        HostOs::MacOs => MACOS_PROBE,
        HostOs::Windows => WINDOWS_PROBE,
    }
}

/// `ralphy daemon setup` with the name quoted for the host's shell.
fn set_name_script(os: HostOs, name: &str, avatar: usize) -> Result<String> {
    let name = if os == HostOs::Windows {
        quote_cmd(name)?
    } else {
        quote_posix(name)
    };
    Ok(ralphy(
        os,
        &format!("daemon setup --name {name} --avatar {avatar}"),
    ))
}

/// `script` inside the shell that runs it on `os`.
fn wrap(os: HostOs, op: &HostOp, script: String) -> String {
    // The keys file and the binary need no PATH, and a login shell may print a
    // banner that would end up inside the keys file or before the hash.
    let keys = matches!(
        op,
        HostOp::ReadKeys { .. }
            | HostOp::WriteKeys { .. }
            | HostOp::AppendKey { .. }
            | HostOp::WriteBinary
            | HostOp::DiscardPart
            | HostOp::PlacePart
    );
    match os {
        HostOs::Linux | HostOs::MacOs if keys => format!("sh -c {}", quote_posix(&script)),
        HostOs::Linux => format!("sh -lc {}", quote_posix(&script)),
        HostOs::MacOs => format!("zsh -lc {}", quote_posix(&script)),
        HostOs::Windows => script,
    }
}

#[cfg(test)]
mod tests;
