use super::*;

mod keys_file;

fn describe() -> HostOp {
    HostOp::Describe { with_token: true }
}

#[test]
fn render_describe_linux() {
    assert_eq!(
        render(Some(HostOs::Linux), &describe()).unwrap(),
        concat!(
            r#"sh -lc 'if [ -x "$HOME/.ralphy/bin/ralphy" ]; then "$HOME/.ralphy/bin/ralphy" "#,
            r#"daemon describe --with-token; else ralphy daemon describe --with-token; fi'"#,
        )
    );
}

#[test]
fn render_describe_macos() {
    assert_eq!(
        render(Some(HostOs::MacOs), &describe()).unwrap(),
        concat!(
            r#"zsh -lc 'if [ -x "$HOME/.ralphy/bin/ralphy" ]; then "$HOME/.ralphy/bin/ralphy" "#,
            r#"daemon describe --with-token; else ralphy daemon describe --with-token; fi'"#,
        )
    );
}

#[test]
fn render_describe_windows() {
    assert_eq!(
        render(Some(HostOs::Windows), &describe()).unwrap(),
        concat!(
            r#"if exist "%USERPROFILE%\.ralphy\bin\ralphy.exe" "#,
            r#"("%USERPROFILE%\.ralphy\bin\ralphy.exe" daemon describe --with-token) else "#,
            r#"(ralphy daemon describe --with-token)"#,
        )
    );
}

#[test]
fn render_read_keys_windows_admin() {
    assert_eq!(
        render(Some(HostOs::Windows), &HostOp::ReadKeys { admin: true }).unwrap(),
        concat!(
            r"if exist C:\ProgramData\ssh\administrators_authorized_keys type ",
            r"C:\ProgramData\ssh\administrators_authorized_keys",
        )
    );
}

#[test]
fn render_read_keys_windows_user() {
    assert_eq!(
        render(Some(HostOs::Windows), &HostOp::ReadKeys { admin: false }).unwrap(),
        r"if exist .ssh\authorized_keys type .ssh\authorized_keys"
    );
}

#[test]
fn render_keys_skip_the_login_shell_on_macos() {
    assert_eq!(
        render(Some(HostOs::MacOs), &HostOp::ReadKeys { admin: false }).unwrap(),
        r"sh -c 'if [ -e .ssh/authorized_keys ]; then cat .ssh/authorized_keys; fi'"
    );
}

#[test]
fn render_set_name_quotes_inside_the_login_shell() {
    let op = HostOp::SetName {
        name: "my box".to_owned(),
        avatar: 3,
    };
    assert_eq!(
        render(Some(HostOs::Linux), &op).unwrap(),
        concat!(
            r#"sh -lc 'if [ -x "$HOME/.ralphy/bin/ralphy" ]; then "$HOME/.ralphy/bin/ralphy" "#,
            r#"daemon setup --name '\''my box'\'' --avatar 3; else ralphy daemon setup --name "#,
            r#"'\''my box'\'' --avatar 3; fi'"#,
        )
    );
    assert_eq!(
        render(Some(HostOs::Windows), &op).unwrap(),
        concat!(
            r#"if exist "%USERPROFILE%\.ralphy\bin\ralphy.exe" "#,
            r#"("%USERPROFILE%\.ralphy\bin\ralphy.exe" daemon setup --name "my box" --avatar 3) "#,
            r#"else (ralphy daemon setup --name "my box" --avatar 3)"#,
        )
    );
}

#[test]
fn render_os_detection_needs_no_os() {
    assert_eq!(render(None, &HostOp::Uname).unwrap(), "uname -s");
    assert_eq!(render(None, &HostOp::WindowsVer).unwrap(), "cmd.exe /c ver");
    assert!(render(None, &HostOp::Probe).is_err());
}

#[test]
fn render_linger_is_linux_only() {
    assert_eq!(
        render(Some(HostOs::Linux), &HostOp::EnableLinger).unwrap(),
        "sh -lc 'loginctl enable-linger'"
    );
    assert!(render(Some(HostOs::Windows), &HostOp::EnableLinger).is_err());
}

#[test]
fn quote_posix_escapes_a_single_quote() {
    assert_eq!(quote_posix("a b'c"), r"'a b'\''c'");
    assert_eq!(quote_posix("anvil-2"), "anvil-2");
    assert_eq!(quote_posix(""), "''");
}

#[test]
fn quote_cmd_refuses_a_quote_and_a_percent() {
    assert!(quote_cmd("a\"b").is_err());
    assert!(quote_cmd("%PATH%").is_err());
    assert!(quote_cmd("a^b").is_err());
    assert!(quote_cmd("a\r\nb").is_err());
    assert_eq!(
        quote_cmd(r"C:\Program Files\x").unwrap(),
        r#""C:\Program Files\x""#
    );
    assert_eq!(quote_cmd("a&b").unwrap(), r#""a&b""#);
    assert_eq!(quote_cmd("anvil").unwrap(), "anvil");
}

#[test]
fn render_the_binary_write_skips_the_login_shell_and_prints_the_hash() {
    let linux = render(Some(HostOs::Linux), &HostOp::WriteBinary).unwrap();
    assert!(linux.starts_with("sh -c '"), "{linux}");
    assert!(
        linux.contains(r#"cat > "$HOME/.ralphy/bin/ralphy.part""#),
        "{linux}"
    );
    assert!(
        linux.contains("chmod +x")
            && linux.contains("sha256sum")
            && linux.contains("shasum -a 256"),
        "{linux}"
    );

    let windows = render(Some(HostOs::Windows), &HostOp::WriteBinary).unwrap();
    assert!(windows.starts_with("powershell -NoProfile"), "{windows}");
    assert!(windows.contains("OpenStandardInput().CopyTo"), "{windows}");
    assert!(
        windows.contains("Get-FileHash -Algorithm SHA256"),
        "{windows}"
    );
    assert!(
        !windows.contains("findstr"),
        "findstr is for text: {windows}"
    );
    // cmd.exe passes the quoted script only when it holds no other `"` or `%`.
    let script = windows
        .split_once('"')
        .map(|(_, rest)| rest.trim_end_matches('"'))
        .expect("a quoted script");
    assert!(!script.contains('"') && !script.contains('%'), "{script}");
}

/// No terminal answers the question about open consoles there.
#[test]
fn render_the_restart_asks_nothing() {
    let restart = render(Some(HostOs::Windows), &HostOp::Restart).unwrap();
    assert_eq!(
        restart.matches("daemon restart --yes").count(),
        2,
        "{restart}"
    );
}

#[test]
fn render_the_part_file_runs_and_goes_by_its_own_name() {
    let of = |os, op| render(Some(os), &op).unwrap();
    assert_eq!(
        of(HostOs::Linux, HostOp::Part(PartOp::Checklist)),
        r#"sh -lc '"$HOME/.ralphy/bin/ralphy.part" update --checklist'"#
    );
    assert_eq!(
        of(HostOs::Windows, HostOp::Part(PartOp::TakePlace)),
        r#""%USERPROFILE%\.ralphy\bin\ralphy.exe.part" update --take-place"#
    );
    assert_eq!(
        of(HostOs::Linux, HostOp::PlacePart),
        r#"sh -c 'mv -f "$HOME/.ralphy/bin/ralphy.part" "$HOME/.ralphy/bin/ralphy"'"#
    );
    assert_eq!(
        of(HostOs::Windows, HostOp::PlacePart),
        concat!(
            r#"move /y "%USERPROFILE%\.ralphy\bin\ralphy.exe.part" "#,
            r#""%USERPROFILE%\.ralphy\bin\ralphy.exe""#,
        )
    );
    assert_eq!(
        of(HostOs::MacOs, HostOp::DiscardPart),
        r#"sh -c 'rm -f "$HOME/.ralphy/bin/ralphy.part"'"#
    );
    assert_eq!(
        of(HostOs::Windows, HostOp::DiscardPart),
        concat!(
            r#"if exist "%USERPROFILE%\.ralphy\bin\ralphy.exe.part" del /f /q "#,
            r#""%USERPROFILE%\.ralphy\bin\ralphy.exe.part""#,
        )
    );
}

#[test]
fn render_the_installed_binary_never_falls_back_to_path() {
    assert_eq!(
        render(
            Some(HostOs::Linux),
            &HostOp::Installed(InstalledOp::Describe)
        )
        .unwrap(),
        r#"sh -lc '"$HOME/.ralphy/bin/ralphy" daemon describe'"#
    );
    assert_eq!(
        render(
            Some(HostOs::Windows),
            &HostOp::Installed(InstalledOp::InstallAutostart)
        )
        .unwrap(),
        r#""%USERPROFILE%\.ralphy\bin\ralphy.exe" daemon install"#
    );
}

fn append(admin: bool) -> HostOp {
    HostOp::AppendKey {
        admin,
        bytes: 7,
        unless: Some("AAAAC3Nza+/=".to_owned()),
    }
}

#[test]
fn render_append_key_linux_adds_only_a_missing_line() {
    let cmd = render(Some(HostOs::Linux), &append(false)).unwrap();
    assert!(cmd.starts_with("sh -c '"), "no login shell: {cmd}");
    for needle in [
        "umask 077",
        "chmod 700 .ssh",
        "k=.ssh/authorized_keys",
        "chmod 600 $k",
        "grep -qF AAAAC3Nza+/= $k",
    ] {
        assert!(cmd.contains(needle), "{needle} not in {cmd}");
    }
}

#[test]
fn render_append_key_windows_user_and_administrator() {
    let user = render(Some(HostOs::Windows), &append(false)).unwrap();
    assert!(
        user.contains(r"Join-Path $env:USERPROFILE '.ssh\authorized_keys'"),
        "{user}"
    );
    assert!(user.contains("$o.Contains('AAAAC3Nza+/=')"), "{user}");
    assert!(!user.contains("icacls"), "{user}");
    let admin = render(Some(HostOs::Windows), &append(true)).unwrap();
    assert!(
        admin.contains(r"'C:\ProgramData\ssh\administrators_authorized_keys'"),
        "{admin}"
    );
    assert!(admin.contains("/inheritance:r"), "{admin}");
    // cmd.exe cannot pass either inside the quoted script.
    let script = admin
        .split_once('"')
        .and_then(|(_, rest)| rest.strip_suffix('"'))
        .expect("the script is quoted");
    assert!(!script.contains('"') && !script.contains('%'), "{script}");
}

#[test]
fn render_append_key_refuses_a_body_that_is_not_base64() {
    for body in ["", "AAAA' ; rm -rf ~", "AAAA$(id)"] {
        let op = HostOp::AppendKey {
            admin: false,
            bytes: 7,
            unless: Some(body.to_owned()),
        };
        assert!(render(Some(HostOs::Linux), &op).is_err(), "{body:?}");
    }
}

#[test]
fn render_probe_runs_the_script_of_each_os() {
    assert_eq!(
        render(Some(HostOs::Linux), &HostOp::Probe).unwrap(),
        format!("sh -lc {}", quote_posix(LINUX_PROBE))
    );
    assert_eq!(
        render(Some(HostOs::MacOs), &HostOp::Probe).unwrap(),
        format!("zsh -lc {}", quote_posix(MACOS_PROBE))
    );
    assert_eq!(
        render(Some(HostOs::Windows), &HostOp::Probe).unwrap(),
        WINDOWS_PROBE
    );
}

#[test]
fn render_read_keys_on_linux_ignores_the_administrator_flag() {
    for admin in [false, true] {
        assert_eq!(
            render(Some(HostOs::Linux), &HostOp::ReadKeys { admin }).unwrap(),
            r"sh -c 'if [ -e .ssh/authorized_keys ]; then cat .ssh/authorized_keys; fi'",
            "admin: {admin}"
        );
    }
}

#[test]
fn render_append_key_on_windows_refuses_a_body_that_is_not_base64() {
    for admin in [false, true] {
        for body in ["", "AAAA' ; rm -rf ~", "AAAA$(id)"] {
            let op = HostOp::AppendKey {
                admin,
                bytes: 7,
                unless: Some(body.to_owned()),
            };
            assert!(
                render(Some(HostOs::Windows), &op).is_err(),
                "admin: {admin}, body: {body:?}"
            );
        }
    }
}
