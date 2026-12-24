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
