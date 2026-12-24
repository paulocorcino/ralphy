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
