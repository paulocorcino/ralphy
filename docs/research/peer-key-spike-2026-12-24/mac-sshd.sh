#!/bin/sh
# Throwaway: a user-level sshd on 127.0.0.1:2299 with its own host key and authorized_keys.
D=$HOME/.ralphy-ssh-spike
case "$1" in
  start)
    mkdir -p "$D"; chmod 700 "$D"
    [ -f "$D/host_ed25519" ] || ssh-keygen -q -t ed25519 -N '' -f "$D/host_ed25519"
    cat > "$D/sshd_config" <<CFG
Port 2299
ListenAddress 127.0.0.1
HostKey $D/host_ed25519
PidFile $D/sshd.pid
AuthorizedKeysFile $D/authorized_keys
PasswordAuthentication no
KbdInteractiveAuthentication no
ChallengeResponseAuthentication no
UsePAM no
StrictModes no
CFG
    /usr/sbin/sshd -f "$D/sshd_config" -E "$D/sshd.log"
    sleep 1; echo "sshd pid=$(cat "$D/sshd.pid" 2>/dev/null)"; tail -3 "$D/sshd.log"
    echo "host key: $(cat "$D/host_ed25519.pub")"
    ;;
  stop)
    [ -f "$D/sshd.pid" ] && kill "$(cat "$D/sshd.pid")"; sleep 1; rm -rf "$D"; echo "stopped, removed $D"
    ;;
esac
