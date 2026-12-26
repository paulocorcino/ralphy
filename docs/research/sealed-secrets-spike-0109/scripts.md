# Scripts of the sealed secrets spike

Throwaway shell and PowerShell scripts, kept as text so that no lint or
gate runs them. Copy one into a file to run it again. The results are in
[sealed-secrets-spike-0109.md](../sealed-secrets-spike-0109.md).

## bind-run.sh

```sh
#!/bin/sh
# Root driver for the machine-binding lab; every seal/open runs as the plain user.
# usage: SRC=<folder of bind.sh> X=<exchange folder shared by both distros> bind-run.sh m1|m2|again
X=${X:?set X to a folder both lab distros can read, such as one under /mnt/c}
SRC=${SRC:?set SRC to the folder that holds bind.sh}
B=/usr/local/bin/bind.sh
tr -d '\r' < "$SRC/bind.sh" > $B; chmod 755 $B
as() { u=$1; shift; runuser -u "$u" -- sh -c "cd ~; $*"; }
echo "[$(hostname)] systemd=$(systemctl --version | head -1 | cut -d' ' -f2)" \
  "machine-id=$(cut -c1-8 /etc/machine-id)... fs-uuid=$(findmnt -no UUID / | cut -c1-8)..."
case "$1" in
  m1)
    echo "## 1 r1 (no root) reads the inputs"
    as r1 "cat /etc/machine-id >/dev/null && findmnt -no UUID / >/dev/null && echo readable"
    echo "## 2 r1 seals and opens"; as r1 "$B seal; $B open"
    echo "## 3 secret in clear: $(grep -c secret-value /home/r1/.ralphy/secret.bound) (0 = no)"
    echo "## 4 r2 reads r1's sealed file"
    as r2 "cat /home/r1/.ralphy/secret.bound >/dev/null 2>&1; echo rc=\$?"
    echo "## 5 r2 holds a copy and uses its own uid / r1's uid"
    mkdir -p /home/r2/.ralphy; cp /home/r1/.ralphy/secret.bound /home/r2/.ralphy/
    chown -R r2 /home/r2/.ralphy
    as r2 "$B open"
    runuser -u r2 -- sh -c "cd ~; export HOME=/home/r2; \
      MID=\$(cat /etc/machine-id); FSU=\$(findmnt -no UUID /); \
      BIND_KEY=\"\$MID:\$FSU:1000\" openssl enc -d -aes-256-cbc -pbkdf2 -iter 200000 \
      -pass env:BIND_KEY -in .ralphy/secret.bound 2>/dev/null && echo ' <- opened with r1 uid' \
      || echo 'open FAILED with r1 uid'"
    mkdir -p "$X"; cp -a /home/r1/.ralphy "$X/home-copy"
    cp /etc/machine-id "$X/m1.machine-id"; findmnt -no UUID / > "$X/m1.fs-uuid"
    ;;
  m2)
    echo "## 6 copy of r1's ~/.ralphy on machine 2, same uid 1000"
    rm -rf /home/r1/.ralphy; cp -a "$X/home-copy" /home/r1/.ralphy; chown -R r1 /home/r1/.ralphy
    as r1 "$B open"
    echo "## 7 plus machine 1's machine-id only"; as r1 "$B open $(cat "$X/m1.machine-id")"
    echo "## 8 plus machine-id and fs UUID of machine 1 (the limit)"
    as r1 "$B open $(cat "$X/m1.machine-id") $(cat "$X/m1.fs-uuid")"
    ;;
  again)
    echo "## 9 machine 1 after restart"; as r1 "$B open"
    ;;
esac
```

## bind.sh

```sh
#!/bin/sh
# Throwaway: seal/open a secret with a key bound to this machine, no root.
# Key material = machine-id + root filesystem UUID + uid; KDF = openssl pbkdf2 with a salt.
# usage: bind.sh seal|open [machine-id-override] [fs-uuid-override]
MID=${2:-$(cat /etc/machine-id)}
FSU=${3:-$(findmnt -no UUID /)}
export BIND_KEY="$MID:$FSU:$(id -u)"
S=$HOME/.ralphy/secret.bound
case "$1" in
  seal)
    mkdir -p "$HOME/.ralphy"; chmod 700 "$HOME/.ralphy"
    printf secret-value | openssl enc -aes-256-cbc -pbkdf2 -iter 200000 -salt \
      -pass env:BIND_KEY -out "$S" && chmod 600 "$S" && echo "seal ok"
    ;;
  open)
    if V=$(openssl enc -d -aes-256-cbc -pbkdf2 -iter 200000 -pass env:BIND_KEY -in "$S" 2>/dev/null)
    then echo "open ok: $V"; else echo "open FAILED"; fi
    ;;
esac
```

## creds-user.sh

```sh
#!/bin/sh
# Throwaway systemd-creds --user measurement. Runs as root inside the lab distro.
D=/tmp/creds-spike
rm -rf "$D"; mkdir -p "$D"; chmod 777 "$D"
id lab2 >/dev/null 2>&1 || useradd -m lab2
as_lab() { runuser -u lab -- sh -c "$1"; }

echo "## 1 lab encrypts (no login session), lab decrypts"
as_lab "printf secret-value | systemd-creds encrypt --user --name=ralphy-test - $D/x.cred; echo enc rc=\$?"
as_lab "systemd-creds decrypt --user --name=ralphy-test $D/x.cred -; echo; echo dec rc=\$?"
echo "host key now: $(ls -la /var/lib/systemd/credential.secret 2>&1)"
echo "blob head: $(head -c 60 $D/x.cred)"

echo "## 2 another user (lab2) decrypts lab's blob"
cp "$D/x.cred" "$D/y.cred"; chmod 644 "$D/y.cred"
runuser -u lab2 -- systemd-creds decrypt --user --name=ralphy-test "$D/y.cred" - 2>&1; echo "rc=$?"

echo "## 3 lab reads the blob as plain file (what a copy holds)"
grep -c secret-value "$D/x.cred"; echo "(0 = not in clear)"

echo "## 4 from a lab user service (as the daemon runs, with linger)"
U=$(id -u lab)
runuser -u lab -- env XDG_RUNTIME_DIR=/run/user/$U systemd-run --user --wait -P \
  systemd-creds decrypt --user --name=ralphy-test "$D/x.cred" - 2>&1 | tail -2

echo "## 5 tampered blob"
as_lab "cp $D/x.cred $D/t.cred; printf X | dd of=$D/t.cred bs=1 seek=100 conv=notrunc 2>/dev/null; systemd-creds decrypt --user --name=ralphy-test $D/t.cred - 2>&1; echo rc=\$?"

echo "## 6 other machine: replace the host key, decrypt the old blob"
mv /var/lib/systemd/credential.secret /var/lib/systemd/credential.secret.keep
systemd-creds setup >/dev/null 2>&1; echo "new key: $(ls /var/lib/systemd/credential.secret 2>&1)"
as_lab "systemd-creds decrypt --user --name=ralphy-test $D/x.cred - 2>&1; echo rc=\$?"
mv -f /var/lib/systemd/credential.secret.keep /var/lib/systemd/credential.secret
as_lab "systemd-creds decrypt --user --name=ralphy-test $D/x.cred - >/dev/null 2>&1; echo restored-key rc=\$?"

echo "## 7 wrong name"
as_lab "systemd-creds decrypt --user --name=other $D/x.cred - 2>&1; echo rc=\$?"
```

## dpapi.ps1

```powershell
# Throwaway DPAPI measurement for the at-rest secret spike. Not product code.
# usage: pwsh -File dpapi.ps1 protect|unprotect|unprotect-wrong-entropy|header <dir>
param([string]$Op, [string]$Dir)
$ErrorActionPreference = 'Stop'
$blobPath = Join-Path $Dir 'secret.dpapi'
$entropy = [Text.Encoding]::UTF8.GetBytes('ralphy/vault-identity')
$log = Join-Path $Dir 'log.txt'
function Write-Line([string]$text) {
    $line = "$(Get-Date -Format HH:mm:ss) [$env:USERNAME pid=$PID] $Op $text"
    Add-Content -Path $log -Value $line
    $line
}
try {
    switch ($Op) {
        'protect' {
            $plain = [Text.Encoding]::UTF8.GetBytes('secret-value')
            $blob = [Security.Cryptography.ProtectedData]::Protect($plain, $entropy, 'CurrentUser')
            [IO.File]::WriteAllBytes($blobPath, $blob)
            Write-Line "ok, $($blob.Length) bytes"
        }
        'unprotect' {
            $blob = [IO.File]::ReadAllBytes($blobPath)
            $plain = [Security.Cryptography.ProtectedData]::Unprotect($blob, $entropy, 'CurrentUser')
            Write-Line "ok: $([Text.Encoding]::UTF8.GetString($plain))"
        }
        'unprotect-wrong-entropy' {
            $blob = [IO.File]::ReadAllBytes($blobPath)
            $null = [Security.Cryptography.ProtectedData]::Unprotect($blob, [byte[]](1, 2), 'CurrentUser')
            Write-Line 'ok (unexpected)'
        }
        'header' {
            $blob = [IO.File]::ReadAllBytes($blobPath)
            $guid = [Guid]::new([byte[]]$blob[24..39])
            Write-Line "master key guid in blob: $guid"
        }
    }
} catch {
    Write-Line "FAILED: $($_.Exception.InnerException.Message ?? $_.Exception.Message)"
}
```

## root-key-check.sh

```sh
#!/bin/sh
# Throwaway lab checks for the root-owned key handed to the service in /run.
S=/home/r1/.ralphy/secret.sealed
echo "## service: $(systemctl is-active fake-ralphy.service)"
echo "## log:"; cat /home/r1/.ralphy/log
echo "## key in /run: $(stat -c '%U %a' /run/ralphy/seal.key 2>&1); fs: $(stat -f -c %T /run/ralphy)"
echo "## secret in clear in the sealed file: $(grep -c secret-value $S) (0 = no)"
echo "## r1 reads /etc key:"; runuser -u r1 -- cat /etc/ralphy/r1.key >/dev/null 2>&1; echo "rc=$? (non-zero = denied)"
echo "## r2 reads /run key:"; runuser -u r2 -- cat /run/ralphy/seal.key >/dev/null 2>&1; echo "rc=$?"
echo "## r1 outside the service reads /run key (same user, expected limit):"
runuser -u r1 -- cat /run/ralphy/seal.key >/dev/null 2>&1; echo "rc=$?"
echo "## copy of ~/.ralphy opened with another machine's key:"
head -c 32 /dev/urandom | base64 > /tmp/other.key
openssl enc -d -aes-256-cbc -pbkdf2 -pass file:/tmp/other.key -in $S >/dev/null 2>&1; echo "rc=$? (non-zero = fails)"
echo "## stop the service:"; systemctl stop fake-ralphy.service
echo "key in /run after stop: $(ls /run/ralphy/seal.key 2>&1)"
systemctl start fake-ralphy.service; sleep 2; echo "restarted: $(systemctl is-active fake-ralphy.service)"
```

## root-key-reboot.sh

```sh
#!/bin/sh
sleep 6
echo "service after reboot: $(systemctl is-active fake-ralphy.service)"
cat /home/r1/.ralphy/log
echo "key in /run: $(stat -c '%U %a' /run/ralphy/seal.key 2>&1)"
```

## root-key-setup.sh

```sh
#!/bin/sh
# Throwaway lab: a root-owned key handed to a user service in /run (systemd 245 features only).
set -e
echo "## env: $(systemctl --version | head -1); $(openssl version)"
id r1 >/dev/null 2>&1 || useradd -m r1
id r2 >/dev/null 2>&1 || useradd -m r2
mkdir -p /etc/ralphy
[ -f /etc/ralphy/r1.key ] || head -c 32 /dev/urandom | base64 > /etc/ralphy/r1.key
chown root:root /etc/ralphy/r1.key; chmod 0400 /etc/ralphy/r1.key

cat > /usr/local/bin/fake-daemon.sh <<'EOF'
#!/bin/sh
# Stands in for the daemon: seals a secret on first run, opens it on every later run.
K=/run/ralphy/seal.key
S=$HOME/.ralphy/secret.sealed
mkdir -p "$HOME/.ralphy"
if [ ! -f "$S" ]; then
  printf secret-value | openssl enc -aes-256-cbc -pbkdf2 -salt -pass "file:$K" -out "$S"
  echo "$(date +%T) sealed" >> "$HOME/.ralphy/log"
fi
if V=$(openssl enc -d -aes-256-cbc -pbkdf2 -pass "file:$K" -in "$S" 2>/dev/null); then
  echo "$(date +%T) opened: $V" >> "$HOME/.ralphy/log"
else
  echo "$(date +%T) open FAILED" >> "$HOME/.ralphy/log"
fi
exec sleep infinity
EOF
chmod 0755 /usr/local/bin/fake-daemon.sh

cat > /etc/systemd/system/fake-ralphy.service <<'EOF'
[Unit]
Description=Lab stand-in for the Ralphy daemon
[Service]
User=r1
Environment=HOME=/home/r1
RuntimeDirectory=ralphy
RuntimeDirectoryMode=0700
ExecStartPre=+/usr/bin/install -m 0400 -o r1 -g r1 /etc/ralphy/r1.key /run/ralphy/seal.key
ExecStart=/usr/local/bin/fake-daemon.sh
[Install]
WantedBy=multi-user.target
EOF
systemctl daemon-reload
systemctl enable --now fake-ralphy.service
sleep 2
echo "## state: $(systemctl is-active fake-ralphy.service)"
```

## wsl-daemon-ns.sh

```sh
#!/bin/sh
# Runs as root in WSL: replays the interop test inside the WSL daemon's namespaces,
# as its user, with only the daemon's own environment (no WSL_INTEROP).
# usage: wsl-daemon-ns.sh <pwsh path as /mnt/c/...> <windows temp dir as C:\...> <dpapi.ps1 as C:\...>
HERE=$(dirname "$0")
D=$(ps -eo pid,args | awk '/ralphy daemon --port 7357/ && !/awk/ {print $1; exit}')
echo "daemon pid=$D"
[ -n "$D" ] || { ps -eo pid,user,args | grep -i 'ralphy daemon' | head -3; exit 1; }
U=$(stat -c %u "/proc/$D")
H=$(getent passwd "$U" | cut -d: -f6)
echo "daemon env has WSL_INTEROP: $(tr '\0' '\n' < "/proc/$D/environ" | grep -c '^WSL_INTEROP=')"
ENVV=$(tr '\0' '\n' < "/proc/$D/environ" | grep -E '^(PATH|HOME|USER|LANG|XDG_RUNTIME_DIR)=' | tr '\n' ' ')
tr -d '\r' < "$HERE/wsl-interop.sh" > "$H/.wsl-interop-ns.sh"
chmod 644 "$H/.wsl-interop-ns.sh"
# shellcheck disable=SC2086
nsenter -t "$D" -m -u -i -p -- setpriv --reuid="$U" --regid="$U" --init-groups \
  env -i $ENVV sh "$H/.wsl-interop-ns.sh" "$1" "$2" "$3" 2>&1
rm -f "$H/.wsl-interop-ns.sh"
```

## wsl-interop.sh

```sh
#!/bin/sh
# Runs inside WSL: asks Windows DPAPI (through interop) to open the blob made on the Windows side.
# usage: wsl-interop.sh <pwsh path as /mnt/c/...> <windows temp dir as C:\...> <dpapi.ps1 as C:\...>
PWSH="$1"
WINDIR="$2"
SCRIPT="$3"
echo "context: user=$(id -un) cgroup=$(head -1 /proc/self/cgroup) WSL_INTEROP=${WSL_INTEROP:-unset}"
"$PWSH" -NoProfile -File "$SCRIPT" unprotect "$WINDIR" 2>&1
echo "rc=$?"
```

## keychain-signed.sh

Run it over SSH on a Mac with a desktop session, in an empty folder with
`keychain-probe.c` and `keychain-agent.sh`. It makes items named
`dev.ralphy.spike` in the login keychain and deletes them.

```sh
cd "$(dirname "$0")"; D=$PWD; L=dev.ralphy.spike.kc
F="-framework Security -framework CoreFoundation"
for v in v1 v2; do clang -w -DPROBE_VERSION="\"$v\"" $F -o u$v keychain-probe.c || exit 1; cp u$v a$v; codesign -f -s - -i "probe-$v" a$v 2>/dev/null; done
cat > a.plist <<P
<?xml version="1.0" encoding="UTF-8"?><!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict><key>Label</key><string>$L</string><key>ProgramArguments</key><array><string>/bin/bash</string><string>$D/keychain-agent.sh</string></array>
<key>RunAtLoad</key><true/><key>StandardOutPath</key><string>$D/out.txt</string><key>StandardErrorPath</key><string>$D/out.txt</string></dict></plist>
P
launchctl bootstrap gui/$(id -u) "$D/a.plist"
for i in $(seq 1 60); do grep -q ^END out.txt 2>/dev/null && break; sleep 1; done
cat out.txt; launchctl bootout gui/$(id -u)/$L 2>/dev/null; echo "agent removed"
```

## keychain-agent.sh

```sh
#!/bin/bash
cd "$(dirname "$0")"; KC=$HOME/Library/Keychains/login.keychain-db
r() { echo "-- $1 adds, $2 reads"; ./$1 "$KC" add-any "$1$2" | tail -1; ./$2 "$KC" read "$1$2"; ./$1 "$KC" delete "$1$2"; }
r uv1 uv1; r uv1 uv2; r av1 av1; r av1 av2; r uv1 av1; r av1 uv1
echo "-- control: security adds with -A, uv1 reads (must be denied)"
security add-generic-password -A -s dev.ralphy.spike -a tool -w not-a-secret "$KC"; echo "add rc=$?"
./uv1 "$KC" read tool; ./av1 "$KC" read tool
echo "-- security reads its own item"; security find-generic-password -s dev.ralphy.spike -a tool -w "$KC" | wc -c
security delete-generic-password -s dev.ralphy.spike -a tool "$KC" >/dev/null 2>&1; echo "delete rc=$?"
echo "left: $(security dump-keychain "$KC" 2>/dev/null | grep -c dev.ralphy.spike)"
echo END
```
